use std::time::Duration;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalDecision, CapabilityPolicy, CapabilityRule, DispatchOutcome,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::os_capabilities::{OsCapabilityHost, OsPermission, PermissionStatus};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_core::style::{Color, Style};
use ironside_core::text::TextEditor;
use ironside_kernel::{KernelApp, KernelAppMetadata, KernelConfig};
use ironside_reactivity::signal;
use ironside_testing::{HarnessConfig, Locator, TestHarness, UiInteractionTrace};
use ironside_widget::{Button, TextInput, col};
use serde_json::{Value, json};

struct CounterApp {
    count: i64,
}

impl CounterApp {
    fn new() -> Self {
        Self { count: 0 }
    }
}

impl KernelApp for CounterApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("testing.counter", "Counter Test App", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "counter.increment",
                "Increment",
                "Increment counter",
                ActionRisk::Write,
                json!({ "type": "object" }),
            ),
            ActionDescriptor::new(
                "counter.reset",
                "Reset",
                "Reset counter to zero",
                ActionRisk::Destructive,
                json!({ "type": "object" }),
            ),
        ]
    }

    fn validate_params(&self, _request: &ActionRequest) -> Result<(), ActionError> {
        Ok(())
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "counter.increment" => {
                self.count += 1;
                Ok(json!({ "count": self.count }))
            }
            "counter.reset" => {
                self.count = 0;
                Ok(json!({ "count": 0 }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("counter")?, SemanticRole::Document)
                .with_label("Counter"),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("counter/value")?, SemanticRole::Status)
                .with_label("Count")
                .with_value(self.count.to_string()),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("counter/inc_btn")?, SemanticRole::Button)
                .with_label("Increment")
                .with_action(ActionBinding::new("counter.increment")),
        )?;
        b.build()
    }
}

struct InteractiveForm {
    clicks: ironside_reactivity::Signal<usize>,
    editor: ironside_reactivity::Signal<TextEditor>,
}

impl Component for InteractiveForm {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let clicks = self.clicks;
        let n = self.clicks.get();
        let btn = WidgetNode::component(
            Button::new(format!("Clicks: {n}"))
                .semantic_key(SemanticKey::new("form/inc_btn").unwrap())
                .on_click(move || clicks.update(|v| *v += 1)),
        );
        let input = WidgetNode::component(
            TextInput::new(self.editor)
                .placeholder("Type note")
                .semantic_key(SemanticKey::new("form/note_input").unwrap()),
        );
        col([btn, input]).with_style(
            Style::empty()
                .bg(Color::rgb(20, 24, 34))
                .padding_all(12.0)
                .gap(8.0),
        )
    }
}

#[test]
fn harness_drives_semantic_click_ime_virtual_clock_pixels_and_trace_replay() {
    let clicks = signal(0usize);
    let editor = signal(TextEditor::new());
    let mut h = TestHarness::mount_with_config(
        InteractiveForm { clicks, editor },
        HarnessConfig::desktop(420.0, 260.0).with_record_trace(true),
    );

    h.os_capabilities()
        .set_permission_status(OsPermission::Camera, PermissionStatus::Granted);
    assert_eq!(
        h.os_capabilities()
            .permission_query(OsPermission::Camera)
            .unwrap(),
        PermissionStatus::Granted
    );

    h.click(Locator::key("form/inc_btn")).unwrap();
    h.advance(Duration::from_millis(20));
    assert_eq!(clicks.get(), 1);

    h.focus(Locator::key("form/note_input")).unwrap();
    h.ime_compose("nihao", "你好").unwrap();
    h.run_until_idle(32);
    assert_eq!(editor.get().text, "你好");

    h.assert_rendered_non_empty();
    let sw = h.render_software_rgba().expect("software render succeeds");
    assert_eq!(sw.width, 420);
    assert_eq!(sw.height, 260);
    assert!(sw.pixels.iter().any(|&b| b != 0));
    h.assert_terminal_contains("Clicks: 1");

    let json = h.trace().to_json().expect("trace serializes to JSON");
    let parsed = UiInteractionTrace::from_json(&json).expect("trace deserializes cleanly");
    assert!(!parsed.actions.is_empty());

    let clicks2 = signal(0usize);
    let editor2 = signal(TextEditor::new());
    let mut h2 = TestHarness::mount_with_config(
        InteractiveForm {
            clicks: clicks2,
            editor: editor2,
        },
        HarnessConfig::desktop(420.0, 260.0),
    );
    h2.replay_trace(&parsed).expect("trace replay succeeds");
    h2.run_until_idle(32);
    assert_eq!(clicks2.get(), clicks.get());
    assert_eq!(editor2.get().text, editor.get().text);
    assert_eq!(
        h2.render_software_rgba().unwrap().pixels,
        sw.pixels,
        "replayed software framebuffer must match live execution byte-for-byte"
    );
}

#[test]
fn harness_jointly_asserts_agent_kernel_revision_approval_and_action_log() {
    let mut policy = CapabilityPolicy::default_deny();
    policy.add_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("counter.increment"),
    );
    policy.add_rule(
        CapabilityRule::require_approval(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("counter.reset"),
    );
    let config = KernelConfig {
        policy,
        ..KernelConfig::default()
    };
    let mut h = TestHarness::mount_kernel_app(
        CounterApp::new(),
        config,
        HarnessConfig::desktop(480.0, 320.0),
    )
    .expect("mount kernel app");

    let agent = Actor::agent("qa-agent");
    let r1 = h
        .dispatch_kernel_action(ActionRequest::new(
            agent.clone(),
            "counter.increment",
            json!({}),
        ))
        .unwrap();
    assert!(matches!(r1, DispatchOutcome::Applied(_)));
    h.sync_kernel().unwrap();

    let pending = h
        .dispatch_kernel_action(ActionRequest::new(agent, "counter.reset", json!({})))
        .unwrap();
    let approval_id = match pending {
        DispatchOutcome::PendingApproval(record) => record.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    h.sync_kernel().unwrap();
    h.assert_pending_approvals(1);

    h.decide_approval(
        approval_id,
        Actor::human("reviewer"),
        ApprovalDecision::Approve { reason: None },
    )
    .unwrap();
    h.sync_kernel().unwrap();
    h.assert_pending_approvals(0);
    assert!(h.action_log().unwrap().len() >= 2);
}
