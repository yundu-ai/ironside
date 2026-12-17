#![cfg(feature = "async-handle")]

use std::future::Future;
use std::pin::Pin;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::task::{Context, Poll, Waker};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalDecision, CapabilityEffect, CapabilityPolicy, CapabilityRule, DispatchOutcome,
    Revision,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticState, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelChangeEvent, KernelConfig, KernelHandle,
};
use serde_json::{Value, json};

struct CounterDocApp {
    items: Vec<(u64, String)>,
    next_id: u64,
}

impl CounterDocApp {
    fn new() -> Self {
        Self {
            items: vec![(1, "Seed".to_string())],
            next_id: 2,
        }
    }
}

impl KernelApp for CounterDocApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("local.demo", "Local Demo", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "doc.add",
                "Add Item",
                "Add an item",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "name": { "type": "string", "minLength": 1 } },
                    "required": ["name"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "doc.remove",
                "Remove Item",
                "Remove an item",
                ActionRisk::Destructive,
                json!({
                    "type": "object",
                    "properties": { "id": { "type": "integer", "minimum": 1 } },
                    "required": ["id"],
                    "additionalProperties": false
                }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "doc.add" => {
                let name = request
                    .params
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing name".into(),
                    })?;
                let id = self.next_id;
                self.next_id += 1;
                self.items.push((id, name.to_string()));
                Ok(json!({ "id": id, "name": name }))
            }
            "doc.remove" => {
                let id = request
                    .params
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing id".into(),
                    })?;
                let before = self.items.len();
                self.items.retain(|(item_id, _)| *item_id != id);
                if self.items.len() == before {
                    return Err(ActionError::ExecutionFailed {
                        reason: format!("item {id} not found"),
                    });
                }
                Ok(json!({ "removed": id }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("doc")?, SemanticRole::Document)
                .with_label("Local Demo"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("doc/list")?, SemanticRole::List),
        )?;
        for (id, name) in &self.items {
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("doc/list/item:{id}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(name.clone())
                .with_state(SemanticState::default()),
            )?;
        }
        b.build()
    }
}

fn demo_config() -> KernelConfig {
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("doc.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("doc.*")
            .with_min_risk(ActionRisk::Destructive),
        );
    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
}

fn poll_once_ready<T>(mut future: impl Future<Output = T> + Unpin) -> T {
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    match Pin::new(&mut future).poll(&mut cx) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("KernelHandle::local future must resolve immediately"),
    }
}

fn run_action_script(handle: &KernelHandle) -> Vec<KernelChangeEvent> {
    let events = Arc::new(Mutex::new(Vec::<KernelChangeEvent>::new()));
    let events_sink = Arc::clone(&events);
    let _sub = handle.subscribe(move |event| {
        events_sink.lock().unwrap().push(event.clone());
    });

    handle
        .dispatch(ActionRequest::new(
            Actor::agent("bot-1"),
            "doc.add",
            json!({ "name": "Alpha" }),
        ))
        .wait()
        .expect("add alpha");

    let DispatchOutcome::PendingApproval(pending) = handle
        .dispatch(ActionRequest::new(
            Actor::agent("bot-1"),
            "doc.remove",
            json!({ "id": 1 }),
        ))
        .wait()
        .expect("pending remove")
    else {
        panic!("expected pending approval");
    };

    handle
        .decide_approval(
            pending.id,
            Actor::human("alice"),
            ApprovalDecision::Approve {
                reason: Some("ok".into()),
            },
        )
        .wait()
        .expect("approve remove");

    handle
        .dispatch(ActionRequest::new(
            Actor::human("alice"),
            "doc.add",
            json!({ "name": "Beta" }),
        ))
        .wait()
        .expect("add beta");

    handle.advance_clock(5).wait();

    events.lock().unwrap().clone()
}

#[test]
fn local_handle_resolves_futures_immediately_and_supports_reentrant_subscriber_reads() {
    let kernel =
        AgentKernel::mount_with_config(CounterDocApp::new(), demo_config()).expect("mount");
    let handle = KernelHandle::local(kernel);

    let initial = poll_once_ready(handle.snapshot());
    assert_eq!(initial.revision, Revision::initial());

    assert_eq!(
        poll_once_ready(handle.evaluate_capability(
            Actor::agent("bot-1"),
            "doc.remove".into(),
            ActionRisk::Destructive,
            None,
        )),
        CapabilityEffect::RequireApproval
    );

    let reentrant_seen = Arc::new(AtomicUsize::new(0));
    let reentrant_ref = Arc::clone(&reentrant_seen);
    let reader = handle.clone();
    let _sub = handle.subscribe(move |event| {
        let snap = reader.snapshot().wait();
        assert_eq!(snap.revision, event.revision);
        reentrant_ref.fetch_add(1, Ordering::SeqCst);
    });

    let outcome = poll_once_ready(handle.dispatch(ActionRequest::new(
        Actor::agent("bot-1"),
        "doc.add",
        json!({ "name": "Immediate" }),
    )))
    .expect("dispatch succeeds");
    assert!(matches!(outcome, DispatchOutcome::Applied(_)));
    assert_eq!(reentrant_seen.load(Ordering::SeqCst), 1);

    let summary = poll_once_ready(handle.observe_summary(None));
    assert_eq!(summary.revision, Revision::new(1));
}

#[test]
fn local_handle_subscriber_can_reentrantly_dispatch_without_deadlock() {
    let kernel =
        AgentKernel::mount_with_config(CounterDocApp::new(), demo_config()).expect("mount");
    let handle = KernelHandle::local(kernel);

    let triggered = Arc::new(AtomicUsize::new(0));
    let triggered_ref = Arc::clone(&triggered);
    let dispatcher = handle.clone();
    let _sub = handle.subscribe(move |event| {
        let count = triggered_ref.fetch_add(1, Ordering::SeqCst);
        if count == 0 && event.revision == Revision::new(1) {
            dispatcher
                .dispatch(ActionRequest::new(
                    Actor::agent("bot-1"),
                    "doc.add",
                    json!({ "name": "Followup" }),
                ))
                .wait()
                .expect("reentrant dispatch succeeds");
        }
    });

    handle
        .dispatch(ActionRequest::new(
            Actor::agent("bot-1"),
            "doc.add",
            json!({ "name": "Initial" }),
        ))
        .wait()
        .expect("initial dispatch succeeds");

    assert_eq!(handle.snapshot().wait().revision, Revision::new(2));
    assert_eq!(triggered.load(Ordering::SeqCst), 2);
}

#[test]
fn local_handle_runs_full_action_approval_and_clock_script() {
    let kernel =
        AgentKernel::mount_with_config(CounterDocApp::new(), demo_config()).expect("mount");
    let handle = KernelHandle::local(kernel);

    let events = run_action_script(&handle);
    let snap = handle.snapshot().wait();

    assert_eq!(snap.revision, Revision::new(3));
    assert!(snap.pending_approvals.is_empty());
    assert_eq!(handle.approvals().wait().len(), 1);
    assert_eq!(handle.action_log().wait().expect("log").len(), 4);
    assert_eq!(events.len(), 4);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn local_and_spawn_produce_identical_revision_semantic_tree_log_and_events() {
    let local_kernel =
        AgentKernel::mount_with_config(CounterDocApp::new(), demo_config()).expect("mount local");
    let spawn_kernel =
        AgentKernel::mount_with_config(CounterDocApp::new(), demo_config()).expect("mount spawn");

    let local_handle = KernelHandle::local(local_kernel);
    let spawn_handle = KernelHandle::spawn(spawn_kernel);

    let local_events = run_action_script(&local_handle);
    let spawn_events = run_action_script(&spawn_handle);

    let local_snap = local_handle.snapshot().wait();
    let spawn_snap = spawn_handle.snapshot().wait();

    assert_eq!(local_snap.revision, Revision::new(3));
    assert_eq!(local_snap.revision, spawn_snap.revision);
    assert_eq!(local_snap.semantic_tree, spawn_snap.semantic_tree);
    assert_eq!(local_snap.pending_approvals, spawn_snap.pending_approvals);
    assert_eq!(
        local_handle.approvals().wait(),
        spawn_handle.approvals().wait()
    );
    assert_eq!(
        local_handle.action_log().wait().expect("local log"),
        spawn_handle.action_log().wait().expect("spawn log")
    );
    assert_eq!(local_events, spawn_events);
}
