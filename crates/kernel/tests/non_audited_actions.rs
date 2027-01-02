#[cfg(feature = "async-handle")]
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule, DispatchOutcome, Revision,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelMountError,
    replay_action_log_ndjson,
};
use serde_json::{Value, json};

struct ProgressApp {
    progress: u64,
    label: String,
    non_audited_destructive: bool,
}

impl ProgressApp {
    fn new() -> Self {
        Self {
            progress: 0,
            label: "idle".into(),
            non_audited_destructive: false,
        }
    }
}

impl KernelApp for ProgressApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("progress.demo", "Progress Demo", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        let mut actions = vec![
            ActionDescriptor::new(
                "task.set_label",
                "Set Label",
                "Audited label update",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "label": { "type": "string" } },
                    "required": ["label"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "task.push_progress",
                "Push Progress",
                "High-frequency non-audited progress update",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "progress": { "type": "integer", "minimum": 0 } },
                    "required": ["progress"],
                    "additionalProperties": false
                }),
            )
            .with_audit(false),
        ];
        if self.non_audited_destructive {
            actions.push(
                ActionDescriptor::new(
                    "task.purge",
                    "Purge",
                    "Invalid non-audited approval-gated action",
                    ActionRisk::Destructive,
                    json!({ "type": "object", "additionalProperties": false }),
                )
                .with_audit(false),
            );
        }
        actions
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "task.set_label" => {
                let label = request
                    .params
                    .get("label")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing label".into(),
                    })?;
                self.label = label.to_string();
                Ok(json!({ "label": self.label }))
            }
            "task.push_progress" => {
                let progress = request
                    .params
                    .get("progress")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing progress".into(),
                    })?;
                self.progress = progress;
                Ok(json!({ "progress": self.progress }))
            }
            "task.purge" => {
                self.progress = 0;
                Ok(json!({ "purged": true }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("task")?, SemanticRole::Document)
                .with_label(self.label.clone()),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("task/progress")?, SemanticRole::Progress)
                .with_value(self.progress.to_string()),
        )?;
        b.build()
    }
}

fn progress_config() -> KernelConfig {
    let policy = CapabilityPolicy::human_and_system_default().with_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("task.*")
        .with_max_risk(ActionRisk::Write),
    );
    KernelConfig::default().with_policy(policy)
}

#[test]
fn non_audited_action_runs_1000_times_advancing_revision_without_growing_action_log() {
    let mut kernel =
        AgentKernel::mount_with_config(ProgressApp::new(), progress_config()).expect("mount");

    kernel
        .dispatch(ActionRequest::new(
            Actor::human("alice"),
            "task.set_label",
            json!({ "label": "downloading" }),
        ))
        .expect("audited label set");
    assert_eq!(kernel.revision(), Revision::new(1));
    assert_eq!(kernel.action_log().unwrap().len(), 1);

    for tick in 1..=1000u64 {
        let outcome = kernel
            .dispatch(ActionRequest::new(
                Actor::system("daemon"),
                "task.push_progress",
                json!({ "progress": tick }),
            ))
            .expect("non-audited progress succeeds");
        assert!(matches!(outcome, DispatchOutcome::Applied(_)));
    }

    assert_eq!(kernel.revision(), Revision::new(1001));
    assert_eq!(kernel.action_log().unwrap().len(), 1);
    assert_eq!(
        kernel
            .semantic_tree()
            .get_by_key(&SemanticKey::new("task/progress").unwrap())
            .and_then(|n| n.value.as_deref()),
        Some("1000")
    );

    // An audited action after non-audited actions still logs and replays cleanly across the gap.
    kernel
        .dispatch(ActionRequest::new(
            Actor::human("alice"),
            "task.set_label",
            json!({ "label": "completed" }),
        ))
        .expect("audited label after non-audited actions");
    assert_eq!(kernel.revision(), Revision::new(1002));
    assert_eq!(kernel.action_log().unwrap().len(), 2);

    // Replay only replays audited entries (2 audited actions, progress stays 0).
    let ndjson = kernel.export_action_log_ndjson().expect("export ndjson");
    let replayed = replay_action_log_ndjson(ProgressApp::new(), progress_config(), &ndjson)
        .expect("replay ndjson");
    assert_eq!(replayed.revision(), Revision::new(2));
    assert_eq!(
        replayed
            .semantic_tree()
            .get_by_key(&SemanticKey::new("task").unwrap())
            .and_then(|n| n.label.as_deref()),
        Some("completed")
    );
    assert_eq!(
        replayed
            .semantic_tree()
            .get_by_key(&SemanticKey::new("task/progress").unwrap())
            .and_then(|n| n.value.as_deref()),
        Some("0")
    );
}

#[test]
fn non_audited_action_still_enforces_capability_deny_without_writing_action_log() {
    let mut kernel =
        AgentKernel::mount_with_config(ProgressApp::new(), progress_config()).expect("mount");

    let err = kernel
        .dispatch(ActionRequest::new(
            Actor::plugin("untrusted"),
            "task.push_progress",
            json!({ "progress": 50 }),
        ))
        .unwrap_err();
    assert!(matches!(err, ActionError::PermissionDenied { .. }));
    assert_eq!(kernel.revision(), Revision::initial());
    assert!(kernel.action_log().unwrap().is_empty());
}

#[test]
fn mount_rejects_non_audited_action_that_requires_approval() {
    let mut app = ProgressApp::new();
    app.non_audited_destructive = true;
    let policy = CapabilityPolicy::human_and_system_default().with_rule(
        CapabilityRule::require_approval(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("task.*")
        .with_min_risk(ActionRisk::Destructive),
    );
    let err = AgentKernel::mount_with_config(app, KernelConfig::default().with_policy(policy))
        .err()
        .expect("mount must reject non-audited approval-requiring action");
    assert!(matches!(
        err,
        KernelMountError::InvalidActionDescriptor { ref action, .. } if action == "task.purge"
    ));
}

#[cfg(feature = "async-handle")]
#[test]
fn non_audited_action_notifies_handle_subscribers_with_new_revision_and_patch() {
    use ironside_kernel::KernelHandle;

    let kernel =
        AgentKernel::mount_with_config(ProgressApp::new(), progress_config()).expect("mount");
    let handle = KernelHandle::local(kernel);

    let notifications = Arc::new(AtomicUsize::new(0));
    let notifications_ref = Arc::clone(&notifications);
    let _sub = handle.subscribe(move |event| {
        assert!(event.patch.is_some());
        notifications_ref.fetch_add(1, Ordering::SeqCst);
    });

    for tick in 1..=5u64 {
        handle
            .dispatch(ActionRequest::new(
                Actor::system("daemon"),
                "task.push_progress",
                json!({ "progress": tick }),
            ))
            .wait()
            .expect("push progress");
    }

    assert_eq!(notifications.load(Ordering::SeqCst), 5);
    assert_eq!(handle.snapshot().wait().revision, Revision::new(5));
    assert!(handle.action_log().wait().unwrap().is_empty());
}
