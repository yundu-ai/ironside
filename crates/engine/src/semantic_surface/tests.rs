use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalDecision, ApprovalStatus, CapabilityPolicy, CapabilityRule, DispatchOutcome, Revision,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle};
use serde_json::{Value, json};

use super::{KernelSurface, SemanticRenderMetrics, ViewOverrideRegistry};

struct MiniDocApp {
    deleted: bool,
}

impl KernelApp for MiniDocApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("test.doc", "Mini Doc", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![ActionDescriptor::new(
            "doc.delete",
            "Delete Document",
            "Destructively clear the document",
            ActionRisk::Destructive,
            json!({ "type": "object", "additionalProperties": false }),
        )]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        if request.action == "doc.delete" {
            self.deleted = true;
            return Ok(json!({ "deleted": true }));
        }
        Err(ActionError::UnknownAction {
            action: request.action.clone(),
        })
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(SemanticNodeDraft::new(
            SemanticKey::new("doc")?,
            SemanticRole::Document,
        ))?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("doc/title")?, SemanticRole::TextInput)
                .with_value(if self.deleted { "deleted" } else { "draft" }),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("doc/body")?, SemanticRole::TextInput),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("doc/notes")?, SemanticRole::TextInput),
        )?;
        b.build()
    }
}

fn spawn_mini_kernel() -> KernelHandle {
    let agent = ActorSelector::Kind {
        kind: ActorKind::Agent,
    };
    let policy = CapabilityPolicy::human_and_system_default().with_rule(
        CapabilityRule::require_approval(agent)
            .with_action_pattern("doc.*")
            .with_min_risk(ActionRisk::Destructive),
    );
    let kernel = AgentKernel::mount_with_config(
        MiniDocApp { deleted: false },
        KernelConfig::default().with_policy(policy),
    )
    .expect("mount MiniDocApp");
    KernelHandle::local(kernel)
}

#[test]
fn mobile_metrics_satisfy_touch_target_invariants_without_mutating_existing_presets() {
    let mobile = SemanticRenderMetrics::mobile();
    assert!(mobile.row_height >= 44.0);
    assert!(mobile.input_height >= 48.0);
    assert!(mobile.button_min_width >= 88.0);
    assert_eq!(mobile.padding, 12.0);
    assert_eq!(mobile.gap, 10.0);
    assert_eq!(mobile.font_size, 16.0);
    assert_eq!(mobile.title_font_size, 22.0);
    assert_eq!(mobile.corner_radius, 8.0);

    let desktop = SemanticRenderMetrics::desktop();
    assert_eq!(desktop.row_height, 30.0);
    assert_eq!(desktop.input_height, 42.0);
    assert_eq!(desktop.corner_radius, 6.0);

    let terminal = SemanticRenderMetrics::terminal();
    assert_eq!(terminal.row_height, 1.0);
    assert_eq!(terminal.corner_radius, 0.0);
}

#[test]
fn release_active_leases_clears_only_attached_actors_leases_and_focus() {
    let kernel = spawn_mini_kernel();
    let mobile_actor = Actor::human("mobile-user").with_session("mobile-1");
    let desktop_actor = Actor::human("desktop-user").with_session("desktop-1");

    let (_surface, sync) = KernelSurface::attach(
        kernel.clone(),
        mobile_actor.clone(),
        SemanticRenderMetrics::mobile(),
        ViewOverrideRegistry::new(),
    );

    let title_key = SemanticKey::new("doc/title").unwrap();
    let body_key = SemanticKey::new("doc/body").unwrap();
    let other_key = SemanticKey::new("doc/notes").unwrap();

    // Acquire two leases for mobile_actor and one lease for desktop_actor.
    sync.view_context().acquire_or_renew_lease(&title_key);
    kernel
        .acquire_edit_lease(body_key.clone(), mobile_actor.clone(), 60)
        .wait()
        .expect("second mobile lease");
    kernel
        .acquire_edit_lease(other_key.clone(), desktop_actor.clone(), 60)
        .wait()
        .expect("other actor lease");

    assert_eq!(sync.focused_key(), Some(title_key));
    assert_eq!(sync.actor(), &mobile_actor);
    assert_eq!(kernel.snapshot().wait().active_leases.len(), 3);

    let released = sync.release_active_leases();
    assert_eq!(released, 2);
    assert_eq!(sync.focused_key(), None);

    let remaining = kernel.snapshot().wait().active_leases;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].holder, desktop_actor);
    assert_eq!(remaining[0].target, other_key);

    // Second release is idempotent and releases zero leases.
    assert_eq!(sync.release_active_leases(), 0);
}

#[test]
fn sync_pending_approvals_and_decide_approval_drive_kernel_revision() {
    let kernel = spawn_mini_kernel();
    let mobile_actor = Actor::human("mobile-user").with_session("mobile-1");
    let (_surface, sync) = KernelSurface::attach(
        kernel.clone(),
        mobile_actor,
        SemanticRenderMetrics::mobile(),
        ViewOverrideRegistry::new(),
    );
    assert!(sync.pending_approvals().is_empty());
    assert_eq!(sync.revision(), Revision::initial());

    let agent = Actor::agent("assistant").with_session("agent-1");
    let outcome = kernel
        .dispatch(ActionRequest::new(agent, "doc.delete", json!({})))
        .wait()
        .expect("destructive action queued for approval");
    let approval_id = match outcome {
        DispatchOutcome::PendingApproval(record) => record.id,
        other => panic!("expected pending approval, got {other:?}"),
    };

    assert!(sync.sync_now());
    let pending = sync.pending_approvals();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, approval_id);

    let resolution = sync
        .decide_approval(
            approval_id,
            ApprovalDecision::Approve {
                reason: Some("approved from mobile".into()),
            },
        )
        .expect("approve succeeds");
    assert_eq!(resolution.approval.status, ApprovalStatus::Approved);
    assert_eq!(sync.revision(), Revision::new(1));
    assert!(sync.pending_approvals().is_empty());
    assert_eq!(sync.kernel().snapshot().wait().revision, Revision::new(1));
}
