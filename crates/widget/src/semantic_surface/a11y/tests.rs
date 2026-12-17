use ironside_core::a11y::{
    A11yActionKind, A11yActionRequestDto, APPROVALS_ROOT_KEY, approval_action_key,
    approval_item_key,
};
use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalStatus, CapabilityPolicy, CapabilityRule, DispatchOutcome, Revision,
};
use ironside_core::component::WidgetNode;
use ironside_core::geometry::Size;
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticState, SemanticTree,
    SemanticTreeBuilder, SemanticTreeError,
};
use ironside_core::style::{Color, Style};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle};
use serde_json::{Value, json};

use crate::semantic_surface::{
    KernelSurface, KernelSurfaceSync, SemanticRenderMetrics, ViewOverrideRegistry,
};
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;

use super::{A11yDispatchError, A11yDispatchResult, SemanticA11yDispatcher, SemanticA11yProjector};

struct A11yTestApp {
    items: Vec<(u64, String, bool)>,
    next_id: u64,
    volume: f64,
    expanded: bool,
}

impl A11yTestApp {
    fn new() -> Self {
        Self {
            items: vec![(1, "首条任务".into(), false)],
            next_id: 2,
            volume: 50.0,
            expanded: false,
        }
    }
}

fn desc(name: &str, risk: ActionRisk) -> ActionDescriptor {
    ActionDescriptor::new(name, name, name, risk, json!({ "type": "object" }))
}

impl KernelApp for A11yTestApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("test.a11y", "A11y Test", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            desc("item.add", ActionRisk::Write),
            desc("item.toggle", ActionRisk::Write),
            desc("item.delete", ActionRisk::Destructive),
            desc("audio.set_volume", ActionRisk::Write),
            desc("panel.set_expanded", ActionRisk::Write),
        ]
    }

    fn affected_targets(&self, request: &ActionRequest) -> Vec<SemanticKey> {
        let mut keys: Vec<SemanticKey> = request.target.iter().cloned().collect();
        if request.action == "item.add"
            && let Ok(key) = SemanticKey::new("app/input")
        {
            keys.push(key);
        }
        keys
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "item.add" => {
                let title = request
                    .params
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let id = self.next_id;
                self.next_id += 1;
                self.items.push((id, title, false));
                Ok(json!({ "id": id }))
            }
            "item.toggle" => {
                let id = request
                    .params
                    .get("id")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let item = self
                    .items
                    .iter_mut()
                    .find(|(i, _, _)| *i == id)
                    .ok_or_else(|| ActionError::ExecutionFailed {
                        reason: "item not found".into(),
                    })?;
                item.2 = !item.2;
                Ok(json!({ "id": id, "checked": item.2 }))
            }
            "item.delete" => {
                let id = request
                    .params
                    .get("id")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                self.items.retain(|(i, _, _)| *i != id);
                Ok(json!({ "deleted": id }))
            }
            "audio.set_volume" => {
                self.volume = request
                    .params
                    .get("value")
                    .and_then(Value::as_f64)
                    .unwrap_or(self.volume);
                Ok(json!({ "volume": self.volume }))
            }
            "panel.set_expanded" => {
                self.expanded = request
                    .params
                    .get("expanded")
                    .and_then(Value::as_bool)
                    .unwrap_or(!self.expanded);
                Ok(json!({ "expanded": self.expanded }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("app")?, SemanticRole::Document)
                .with_label("Test App"),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("app/title")?, SemanticRole::Heading)
                .with_label("标题"),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("app/input")?, SemanticRole::TextInput)
                .with_label("新任务")
                .with_action(
                    ActionBinding::new("item.add")
                        .with_trigger("submit")
                        .with_default_params(json!({ "title": "" })),
                ),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("app/volume")?, SemanticRole::Slider)
                .with_label("音量")
                .with_value(format!("{}", self.volume))
                .with_action(
                    ActionBinding::new("audio.set_volume")
                        .with_trigger("change")
                        .with_default_params(json!({ "value": self.volume })),
                ),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("app/details")?, SemanticRole::Disclosure)
                .with_label("详情")
                .with_state(SemanticState {
                    expanded: Some(self.expanded),
                    ..SemanticState::default()
                })
                .with_action(
                    ActionBinding::new("panel.set_expanded")
                        .with_trigger("toggle")
                        .with_default_params(json!({ "expanded": !self.expanded })),
                ),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("app/list")?, SemanticRole::List),
        )?;
        for (id, title, checked) in &self.items {
            let row = b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("app/list/item:{id}"))?,
                    SemanticRole::ListItem,
                ),
            )?;
            b.add_child(
                row,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("app/list/item:{id}/toggle"))?,
                    SemanticRole::Checkbox,
                )
                .with_label(title.clone())
                .with_state(SemanticState {
                    checked: Some(*checked),
                    ..SemanticState::default()
                })
                .with_action(
                    ActionBinding::new("item.toggle")
                        .with_trigger("press")
                        .with_default_params(json!({ "id": id })),
                ),
            )?;
        }
        b.build()
    }
}

fn spawn_test_surface() -> (KernelHandle, Runtime, LayoutTree, KernelSurfaceSync) {
    let agent = ActorSelector::Kind {
        kind: ActorKind::Agent,
    };
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(agent.clone())
                .with_action_pattern("item.*")
                .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(agent)
                .with_action_pattern("item.*")
                .with_min_risk(ActionRisk::Destructive),
        );
    let kernel = AgentKernel::mount_with_config(
        A11yTestApp::new(),
        KernelConfig::default().with_policy(policy),
    )
    .expect("mount test app");
    let handle = KernelHandle::local(kernel);

    let mut overrides = ViewOverrideRegistry::new();
    overrides.register(SemanticKey::new("app/title").unwrap(), |node, ctx| {
        let m = ctx.metrics();
        WidgetNode::text(format!("Override: {}", node.label.as_deref().unwrap_or(""))).with_style(
            Style {
                color: Some(Color::white()),
                font_size: Some(m.title_font_size),
                height: Some(m.row_height),
                ..Style::empty()
            },
        )
    });

    let (surface, sync) = KernelSurface::attach(
        handle.clone(),
        Actor::human("local-user").with_session("desktop"),
        SemanticRenderMetrics::desktop(),
        overrides,
    );
    let mut runtime = Runtime::new();
    runtime.mount(surface);
    let mut layout = LayoutTree::new();
    relayout(&mut runtime, &mut layout);
    (handle, runtime, layout, sync)
}

fn relayout(runtime: &mut Runtime, layout: &mut LayoutTree) {
    runtime.update();
    let measurer = MonospaceTextMeasurer::new();
    if let Some(tree) = runtime.widget_tree() {
        layout.sync_widget_tree(tree);
        layout.compute(Size::new(640.0, 480.0), &measurer);
    }
}

#[test]
fn projector_binds_nonzero_geometry_for_default_override_and_approval_nodes() {
    let (handle, mut runtime, mut layout, sync) = spawn_test_surface();
    let mut projector = SemanticA11yProjector::new();

    let outcome = handle
        .dispatch(ActionRequest::new(
            Actor::agent("assistant"),
            "item.delete",
            json!({ "id": 1 }),
        ))
        .wait()
        .expect("destructive delete queues approval");
    let approval_id = match outcome {
        DispatchOutcome::PendingApproval(rec) => rec.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    assert!(sync.sync_now());
    relayout(&mut runtime, &mut layout);

    let update = projector
        .project_update(&sync, &runtime, &layout, 1.0, false)
        .expect("initial full update");
    assert!(update.is_full_tree);

    let tree = projector.current_tree().expect("projected tree");
    for key in [
        SemanticKey::new("app").unwrap(),
        SemanticKey::new("app/title").unwrap(),
        SemanticKey::new("app/input").unwrap(),
        SemanticKey::new("app/list/item:1/toggle").unwrap(),
        SemanticKey::new(APPROVALS_ROOT_KEY).unwrap(),
        approval_item_key(approval_id),
        approval_action_key(approval_id, "approve"),
        approval_action_key(approval_id, "reject"),
    ] {
        let node = tree
            .get_by_semantic_key(&key)
            .unwrap_or_else(|| panic!("missing projected node `{key}`"));
        assert!(
            node.bounds.width > 0.0 && node.bounds.height > 0.0,
            "node `{key}` should have non-zero ComputedGeometry, got {:?}",
            node.bounds
        );
    }

    assert!(
        projector
            .project_update(&sync, &runtime, &layout, 1.0, false)
            .is_none()
    );
}

#[test]
fn dispatcher_focus_edit_lease_set_value_click_approval_and_errors() {
    let (handle, mut runtime, mut layout, sync) = spawn_test_surface();
    let mut projector = SemanticA11yProjector::new();
    let mut dispatcher = SemanticA11yDispatcher::new();
    assert!(
        projector
            .project_update(&sync, &runtime, &layout, 1.0, false)
            .is_some()
    );

    let input_key = SemanticKey::new("app/input").unwrap();
    let focus_res = dispatcher
        .dispatch(
            A11yActionRequestDto::by_key(input_key.clone(), A11yActionKind::Focus),
            &sync,
            &mut runtime,
            &projector,
        )
        .expect("focus input");
    assert_eq!(
        focus_res,
        A11yDispatchResult::FocusChanged {
            focused_key: Some(input_key.clone()),
            lease_acquired: true,
        }
    );

    let agent = Actor::agent("bot");
    let conflict = handle
        .dispatch(ActionRequest::new(
            agent.clone(),
            "item.add",
            json!({ "title": "conflict" }),
        ))
        .wait();
    assert!(matches!(conflict, Err(ActionError::LeaseConflict { .. })));

    let set_res = dispatcher
        .dispatch(
            A11yActionRequestDto::by_key(input_key.clone(), A11yActionKind::SetValue)
                .with_text("读屏任务"),
            &sync,
            &mut runtime,
            &projector,
        )
        .expect("set value writes draft");
    assert!(matches!(
        set_res,
        A11yDispatchResult::DraftUpdated {
            dispatched: None,
            ..
        }
    ));
    assert_eq!(sync.revision(), Revision::initial());

    let click_submit = dispatcher
        .dispatch(
            A11yActionRequestDto::by_key(input_key.clone(), A11yActionKind::Click),
            &sync,
            &mut runtime,
            &projector,
        )
        .expect("click submits input draft");
    assert!(matches!(
        click_submit,
        A11yDispatchResult::ActionDispatched {
            ref action,
            outcome: DispatchOutcome::Applied(_),
            ..
        } if action == "item.add"
    ));
    assert_eq!(sync.revision(), Revision::new(1));

    dispatcher
        .dispatch(
            A11yActionRequestDto::by_key(input_key, A11yActionKind::Blur),
            &sync,
            &mut runtime,
            &projector,
        )
        .expect("blur releases lease");
    assert!(handle.snapshot().wait().active_leases.is_empty());

    for (req, expected_rev) in [
        (
            A11yActionRequestDto::by_key(
                SemanticKey::new("app/list/item:1/toggle").unwrap(),
                A11yActionKind::Click,
            ),
            Revision::new(2),
        ),
        (
            A11yActionRequestDto::by_key(
                SemanticKey::new("app/volume").unwrap(),
                A11yActionKind::Increment,
            )
            .with_numeric(5.0),
            Revision::new(3),
        ),
        (
            A11yActionRequestDto::by_key(
                SemanticKey::new("app/details").unwrap(),
                A11yActionKind::Expand,
            ),
            Revision::new(4),
        ),
    ] {
        dispatcher
            .dispatch(req, &sync, &mut runtime, &projector)
            .expect("dispatch succeeds");
        assert_eq!(sync.revision(), expected_rev);
    }

    let approval_id = match handle
        .dispatch(ActionRequest::new(agent, "item.delete", json!({ "id": 1 })))
        .wait()
        .expect("pending approval")
    {
        DispatchOutcome::PendingApproval(rec) => rec.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    assert!(sync.sync_now());
    relayout(&mut runtime, &mut layout);
    let _ = projector.project_update(&sync, &runtime, &layout, 1.0, false);

    let approval_res = dispatcher
        .dispatch(
            A11yActionRequestDto::by_key(
                approval_action_key(approval_id, "approve"),
                A11yActionKind::Click,
            ),
            &sync,
            &mut runtime,
            &projector,
        )
        .expect("approve via a11y click");
    assert_eq!(
        approval_res,
        A11yDispatchResult::ApprovalDecided {
            approval_id,
            approved: true,
            status: ApprovalStatus::Approved,
        }
    );
    assert_eq!(sync.revision(), Revision::new(5));

    let err = dispatcher
        .dispatch(
            A11yActionRequestDto::by_key(
                SemanticKey::new("app/title").unwrap(),
                A11yActionKind::Click,
            ),
            &sync,
            &mut runtime,
            &projector,
        )
        .expect_err("heading has no click action");
    assert!(matches!(err, A11yDispatchError::UnsupportedAction { .. }));

    let log = handle.action_log().wait().expect("action log");
    let a11y_entries = log
        .iter()
        .filter(|e| e.actor.session_id.as_deref() == Some("a11y"))
        .count();
    assert!(
        a11y_entries >= 4,
        "expected >= 4 a11y log entries, got {a11y_entries}"
    );
}
