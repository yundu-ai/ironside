use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalDecision, CapabilityPolicy, CapabilityRule, CatchUpResponse, DispatchOutcome, Revision,
    SubtreeQuery, TraceContext,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticState, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, apply_rfc6902_patch,
    replay_action_log_ndjson,
};
use serde_json::{Value, json};

struct InventoryApp {
    items: Vec<(u64, String)>,
    focused_id: Option<u64>,
    next_id: u64,
}

impl InventoryApp {
    fn with_items(count: u64) -> Self {
        let items = (1..=count)
            .map(|id| (id, format!("Item {id}")))
            .collect::<Vec<_>>();
        Self {
            items,
            focused_id: Some(count.min(3)),
            next_id: count + 1,
        }
    }
}

impl KernelApp for InventoryApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("inventory.demo", "Inventory", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "inv.add",
                "Add Item",
                "Add a new inventory item",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "name": { "type": "string", "minLength": 1 } },
                    "required": ["name"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "inv.remove",
                "Remove Item",
                "Remove an inventory item",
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
            "inv.add" => {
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
                self.focused_id = Some(id);
                Ok(json!({ "id": id, "name": name }))
            }
            "inv.remove" => {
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
                if self.focused_id == Some(id) {
                    self.focused_id = None;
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
            SemanticNodeDraft::new(SemanticKey::new("inv")?, SemanticRole::Document)
                .with_label("Inventory"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("inv/list")?, SemanticRole::List)
                .with_label("Items"),
        )?;
        for (id, name) in &self.items {
            let state = SemanticState {
                focused: self.focused_id == Some(*id),
                ..SemanticState::default()
            };
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("inv/list/item:{id}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(name.clone())
                .with_state(state),
            )?;
        }
        b.build()
    }
}

fn inv_config(window_cap: usize) -> KernelConfig {
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("inv.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("inv.*")
            .with_min_risk(ActionRisk::Destructive),
        );
    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
        .with_summary_collapse_threshold(3)
        .with_action_log_capacity(window_cap)
}

#[test]
fn summary_collapses_large_collections_while_preserving_focused_path_and_paginates_subtree() {
    let kernel = AgentKernel::mount_with_config(InventoryApp::with_items(8), inv_config(64))
        .expect("mount succeeds");

    let summary = kernel.observe_summary();
    assert_eq!(summary.revision, Revision::initial());
    let list_summary = &summary.root.children[0];
    assert!(list_summary.collapsed);
    assert_eq!(list_summary.total_children, 8);
    let cursor = list_summary.pagination.as_ref().expect("pagination cursor");
    assert_eq!(cursor.parent_key, SemanticKey::new("inv/list").unwrap());
    assert_eq!(cursor.total, 8);
    // Focused item (item:3) remains visible inside collapsed summary
    assert_eq!(list_summary.children.len(), 1);
    assert_eq!(
        list_summary.children[0].key,
        SemanticKey::new("inv/list/item:3").unwrap()
    );

    // Paginated subtree query filtered by ListItem role
    let page1 = kernel
        .query_subtree(&SubtreeQuery {
            root_key: Some(SemanticKey::new("inv/list").unwrap()),
            roles: Some(vec![SemanticRole::ListItem]),
            offset: 0,
            limit: Some(3),
        })
        .expect("page 1");
    assert_eq!(page1.total_matched, 8);
    assert_eq!(page1.nodes.len(), 3);
    assert_eq!(page1.next_offset, Some(3));

    let page2 = kernel
        .query_subtree(&SubtreeQuery {
            root_key: Some(SemanticKey::new("inv/list").unwrap()),
            roles: Some(vec![SemanticRole::ListItem]),
            offset: 6,
            limit: Some(3),
        })
        .expect("page 3");
    assert_eq!(page2.nodes.len(), 2);
    assert_eq!(page2.next_offset, None);
}

#[test]
fn rfc6902_patches_catch_up_ndjson_replay_and_window_overflow_resync() {
    let mut kernel = AgentKernel::mount_with_config(InventoryApp::with_items(2), inv_config(64))
        .expect("mount succeeds");
    let initial_tree = kernel.semantic_tree().clone();

    let trace = TraceContext {
        traceparent: Some("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01".into()),
        tracestate: None,
    };

    // 1. Agent adds item
    kernel
        .dispatch(
            ActionRequest::new(
                Actor::agent("bot-1"),
                "inv.add",
                json!({ "name": "Sensor" }),
            )
            .with_trace(trace.clone()),
        )
        .unwrap();

    // 2. Agent requests destructive remove -> approval -> human approves
    kernel.advance_clock(4);
    let DispatchOutcome::PendingApproval(pending) = kernel
        .dispatch(
            ActionRequest::new(Actor::agent("bot-1"), "inv.remove", json!({ "id": 1 }))
                .with_trace(trace.clone()),
        )
        .unwrap()
    else {
        panic!("expected approval");
    };
    kernel
        .decide_approval(
            pending.id,
            Actor::human("alice"),
            ApprovalDecision::Approve {
                reason: Some("confirmed".into()),
            },
        )
        .unwrap();

    // 3. Catch up from Revision(0) -> apply RFC 6902 patches -> exact tree equality
    let catch_up = kernel.catch_up_since(Revision::initial());
    let CatchUpResponse::Patches { from, to, patches } = catch_up else {
        panic!("expected patches, got {catch_up:?}");
    };
    assert_eq!(from, Revision::initial());
    assert_eq!(to, Revision::new(2));
    assert_eq!(patches.len(), 2);

    let mut reconstructed = initial_tree;
    for patch in &patches {
        reconstructed = apply_rfc6902_patch(&reconstructed, patch).expect("apply RFC 6902 patch");
    }
    assert_eq!(&reconstructed, kernel.semantic_tree());

    // Verify traceparent preserved in ActionLog
    let log = kernel.action_log();
    assert_eq!(log.len(), 3);
    assert_eq!(
        log[0].trace.as_ref().and_then(|t| t.traceparent.as_deref()),
        trace.traceparent.as_deref()
    );

    // 4. Export NDJSON & deterministically replay into a brand-new kernel instance
    let ndjson = kernel.export_action_log_ndjson().expect("export ndjson");
    let replayed = replay_action_log_ndjson(InventoryApp::with_items(2), inv_config(64), &ndjson)
        .expect("replay ndjson");
    assert_eq!(replayed.revision(), kernel.revision());
    assert_eq!(replayed.semantic_tree(), kernel.semantic_tree());

    // 5. Small bounded log window overflows -> triggers ResyncRequired
    let mut small = AgentKernel::mount_with_config(InventoryApp::with_items(1), inv_config(2))
        .expect("mount small");
    for idx in 1..=4 {
        small
            .dispatch(ActionRequest::new(
                Actor::human("alice"),
                "inv.add",
                json!({ "name": format!("Extra {idx}") }),
            ))
            .unwrap();
    }
    let resync = small.catch_up_since(Revision::initial());
    assert!(matches!(
        resync,
        CatchUpResponse::ResyncRequired {
            current_revision,
            ..
        } if current_revision == Revision::new(4)
    ));
}

#[cfg(feature = "async-handle")]
#[test]
fn async_kernel_handle_supports_multithreaded_dispatch_subscriptions_and_std_future_polling() {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use std::task::{Context, Poll, Waker};
    use std::thread;

    use ironside_kernel::KernelHandle;

    let kernel =
        AgentKernel::mount_with_config(InventoryApp::with_items(1), inv_config(64)).expect("mount");
    let handle = KernelHandle::spawn(kernel);

    let notified = Arc::new(AtomicUsize::new(0));
    let notified_ref = Arc::clone(&notified);
    let _sub = handle.subscribe(move |_event| {
        notified_ref.fetch_add(1, Ordering::SeqCst);
    });

    // Multi-threaded concurrent submissions
    let mut workers = Vec::new();
    for worker_idx in 0..4 {
        let h = handle.clone();
        workers.push(thread::spawn(move || {
            h.dispatch(ActionRequest::new(
                Actor::agent(format!("worker-{worker_idx}")),
                "inv.add",
                json!({ "name": format!("Concurrent-{worker_idx}") }),
            ))
            .wait()
            .expect("concurrent dispatch succeeds");
        }));
    }
    for worker in workers {
        worker.join().expect("worker joined");
    }

    // Poll standard library Future directly without any third-party async runtime
    let mut snap_fut = handle.snapshot();
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    let snap = loop {
        match Pin::new(&mut snap_fut).poll(&mut cx) {
            Poll::Ready(s) => break s,
            Poll::Pending => thread::yield_now(),
        }
    };

    assert_eq!(snap.revision, Revision::new(4));
    assert_eq!(notified.load(Ordering::SeqCst), 4);
}
