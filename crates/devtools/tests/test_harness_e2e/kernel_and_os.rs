use std::sync::Arc;

use ironside_core::agent::{
    ActionError, ActionRequest, Actor, ActorSelector, ApprovalDecision, CapabilityPolicy,
    CapabilityRule, DispatchOutcome, Revision,
};
use ironside_core::component::{
    BuildContext, Component, Key, Modifiers, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::os_capabilities::{
    FilePickerRequest, MemoryOsCapabilities, OsCapabilityHost, OsNotificationRequest, OsPermission,
    PermissionRequest, PermissionStatus, PickedItem, SecureStorageEntry, SecureStorageKey,
    ShareRequest, ShareResult,
};
use ironside_core::scene::DrawCall;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_devtools::{HarnessConfig, TestHarness};
use ironside_kernel::KernelConfig;
use ironside_reactivity::{Signal, signal};
use ironside_widget::{ACTION_PRESS, ACTION_SET_VALUE, Button};
use serde_json::{Value, json};

use crate::fixtures::{TaskKernelApp, kernel_config_with_destructive_approval};

// ===========================================================================
// Fixture 3: MemoryOsCapabilities shared double driving real component logic
// ===========================================================================

struct OsActionApp {
    os: Arc<MemoryOsCapabilities>,
    status: Signal<String>,
}

impl Component for OsActionApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let status_text = self.status.get();
        let os_notify = Arc::clone(&self.os);
        let status_notify = self.status;
        let notify_btn = Button::new("Send Alert")
            .semantic_key(SemanticKey::new("os/notify_btn").expect("valid key"))
            .on_click(move || {
                let perm = os_notify
                    .permission_request(&PermissionRequest::new(OsPermission::Notifications))
                    .expect("permission_request");
                if perm == PermissionStatus::Granted {
                    let receipt = os_notify
                        .notification_send(&OsNotificationRequest::new(
                            "Build Green",
                            "Headless CI passed",
                        ))
                        .expect("notification_send");
                    let _ = os_notify.secure_storage_set(&SecureStorageEntry::from_utf8(
                        "ci",
                        "last_receipt",
                        &receipt.id,
                    ));
                    status_notify.set(format!("Notified: {}", receipt.id));
                } else {
                    status_notify.set("Denied".to_string());
                }
            });

        let os_share = Arc::clone(&self.os);
        let status_share = self.status;
        let share_btn = Button::new("Pick & Share")
            .semantic_key(SemanticKey::new("os/share_btn").expect("valid key"))
            .on_click(move || {
                let items = os_share
                    .pick_files(&FilePickerRequest::default())
                    .expect("pick_files");
                let first_name = items
                    .first()
                    .and_then(|i| i.display_name.clone())
                    .unwrap_or_else(|| "none".into());
                let res = os_share
                    .share(&ShareRequest {
                        title: Some("Report".into()),
                        text: Some(format!("Attached {first_name}")),
                        ..ShareRequest::default()
                    })
                    .expect("share");
                status_share.set(format!("Shared:{first_name}:{}", res.completed));
            });

        WidgetNode::container(vec![
            WidgetNode::component(notify_btn),
            WidgetNode::component(share_btn),
            WidgetNode::text(status_text.clone()).semantics(
                WidgetSemantics::new(
                    SemanticKey::new("os/status").expect("valid key"),
                    SemanticRole::Status,
                )
                .with_label("OS Status")
                .with_value(status_text),
            ),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 8.0,
                ..FlexLayout::default()
            })),
            padding: Some(Insets::all(12.0)),
            ..Style::empty()
        })
    }
}

#[test]
fn e2e_memory_os_capabilities_double_drives_real_component() {
    let os = Arc::new(MemoryOsCapabilities::new());
    os.set_permission_request_outcome(OsPermission::Notifications, Ok(PermissionStatus::Granted));
    os.set_pick_files_outcome(Ok(vec![PickedItem {
        path_or_uri: "file:///tmp/trace.json".into(),
        display_name: Some("trace.json".into()),
        mime_type: Some("application/json".into()),
        size_bytes: Some(512),
    }]));
    os.set_share_outcome(Ok(ShareResult {
        completed: true,
        target_activity: Some("airdrop".into()),
    }));

    let status = signal("Idle".to_string());
    let mut harness = TestHarness::mount_with_config(
        OsActionApp {
            os: Arc::clone(&os),
            status,
        },
        HarnessConfig::desktop(480.0, 260.0).with_os_capabilities(Arc::clone(&os)),
    );

    harness.click("os/notify_btn").expect("click notify");
    assert!(status.get().starts_with("Notified: "));
    assert_eq!(harness.os_capabilities().sent_notifications().len(), 1);
    let stored = harness
        .os_capabilities()
        .secure_storage_get(&SecureStorageKey::new("ci", "last_receipt"))
        .expect("read secure storage");
    assert!(stored.is_some());

    harness.click("os/share_btn").expect("click share");
    harness.assert_semantic_value("os/status", "Shared:trace.json:true");
    assert_eq!(harness.os_capabilities().shared_requests().len(), 1);
    assert!(harness.os_capabilities().invocation_count() >= 5);
    harness.assert_terminal_contains("Shared:trace.json:true");
}

#[test]
fn e2e_joint_kernel_app_approvals_leases_a11y_and_renderers() {
    let mut harness = TestHarness::mount_kernel_app(
        TaskKernelApp::default(),
        kernel_config_with_destructive_approval(),
        HarnessConfig::desktop(720.0, 480.0),
    )
    .expect("mount KernelApp");

    harness.assert_revision(Revision::initial());
    let initial_frame = harness.render_memory_rgba();
    assert!(initial_frame.non_zero_pixel_count() > 0);

    // 1. Focus input via SemanticKey -> verify EditLease acquired and focus reflected in A11y.
    harness.click("tasks/input").expect("click semantic input");
    harness.assert_focused_key("tasks/input");
    assert_eq!(harness.active_leases().len(), 1);
    assert_eq!(harness.active_leases()[0].target.as_str(), "tasks/input");

    let a11y_focused = harness.a11y_snapshot().expect("a11y snapshot");
    assert!(a11y_focused.focus_id.is_some());
    assert!(
        a11y_focused
            .nodes
            .iter()
            .any(|n| { n.semantic_key.as_ref().map(SemanticKey::as_str) == Some("tasks/input") })
    );

    // 2. Type English + CJK IME compose + Enter -> executes `task.add` through AgentKernel.
    harness.type_text("Ship ").expect("type ASCII");
    harness.ime_compose("ceshi", "测试").expect("CJK IME");
    harness
        .press_key(Key::Enter, Modifiers::default())
        .expect("submit task");
    harness.sync_kernel().expect("sync kernel");

    harness.assert_revision(Revision::new(1));
    harness.assert_semantic_value("tasks/count", "1");
    harness.assert_semantic_value("tasks/item/0", "Ship 测试");

    let log_after_add = harness.action_log().expect("action log");
    assert_eq!(log_after_add.len(), 1);
    assert_eq!(log_after_add[0].action, "task.add");

    // 3. Offline renderers jointly reflect the updated task item.
    let updated_frame = harness.render_memory_rgba();
    assert_ne!(
        updated_frame.fnv1a_hash(),
        initial_frame.fnv1a_hash(),
        "RGBA framebuffer must change after adding a task"
    );
    let rendered_texts = harness.rendered_texts();
    assert!(rendered_texts.iter().any(|t| t.contains("Ship 测试")));
    harness.assert_terminal_contains("Ship 测试");

    let has_text_draw_calls = harness.render_with(|scene, _, _| {
        scene
            .draw_calls
            .iter()
            .any(|dc| matches!(dc, DrawCall::Text { text, .. } if text.contains("Ship 测试")))
    });
    assert!(has_text_draw_calls);

    // 4. While human still holds EditLease on `tasks/input`, Agent destructive action is blocked
    //    with `LeaseConflict`; moving focus away releases the lease and lets the action reach
    //    `PendingApproval`.
    let conflict = harness.dispatch_kernel_action(ActionRequest::new(
        Actor::agent("assistant-1"),
        "task.purge_all",
        json!({}),
    ));
    assert!(matches!(
        conflict,
        Err(ironside_devtools::HarnessError::Kernel(
            ActionError::LeaseConflict { .. }
        ))
    ));

    harness
        .press_key(Key::Tab, Modifiers::default())
        .expect("Tab moves focus off input and releases EditLease");
    harness.assert_focused_key("tasks/purge_btn");
    assert!(harness.active_leases().is_empty());

    let outcome = harness
        .dispatch_kernel_action(ActionRequest::new(
            Actor::agent("assistant-1"),
            "task.purge_all",
            json!({}),
        ))
        .expect("dispatch destructive action after releasing lease");
    let approval_id = match outcome {
        DispatchOutcome::PendingApproval(record) => record.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    harness.assert_pending_approvals(1);
    harness.assert_semantic_value("tasks/count", "1");

    let a11y_pending = harness.a11y_tree().expect("a11y tree with approval");
    assert!(a11y_pending.nodes.len() > a11y_focused.nodes.len());

    // 5. Approve -> executes destructive action, clears approval, advances Revision & ActionLog.
    harness
        .decide_approval(
            approval_id,
            Actor::human("reviewer"),
            ApprovalDecision::Approve {
                reason: Some("verified by reviewer".into()),
            },
        )
        .expect("approve purge");
    harness.assert_pending_approvals(0);
    harness.assert_revision(Revision::new(2));
    harness.assert_semantic_value("tasks/count", "0");

    let final_log = harness.action_log().expect("final action log");
    assert!(final_log.iter().any(|e| e.action == "task.purge_all"));

    // 6. Native Terminal mode (1.0 = 1 cell) end-to-end verification in a compact 80x24 CellBuffer.
    let mut tui = TestHarness::mount_kernel_app(
        TaskKernelApp::default(),
        kernel_config_with_destructive_approval(),
        HarnessConfig::terminal(80, 24),
    )
    .expect("mount KernelApp in terminal mode");
    tui.click("tasks/input").expect("focus input in TUI");
    tui.ime_compose("zhongduan", "终端任务")
        .expect("CJK IME in TUI");
    tui.press_key(Key::Enter, Modifiers::default())
        .expect("submit in TUI");
    tui.sync_kernel().expect("sync TUI kernel");
    let tui_frame = tui.render_terminal();
    assert_eq!(tui_frame.buffer.width(), 80);
    assert_eq!(tui_frame.buffer.height(), 24);
    assert!(tui_frame.contains_text("终端任务"));
    assert!(!tui_frame.ansi.is_empty());
}

// ===========================================================================
// Fixture 5: Component + WidgetSurfaceApp bidirectional AgentKernel bridge
// ===========================================================================

struct CounterComponent {
    count: Signal<i32>,
}

impl Component for CounterComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let current = self.count.get();
        let count_sig = self.count;
        let inc = Button::new("Increment")
            .semantic_key(SemanticKey::new("counter/inc").expect("valid key"))
            .on_click(move || {
                count_sig.set(count_sig.get() + 1);
            });
        WidgetNode::container(vec![
            WidgetNode::component(inc),
            WidgetNode::text(format!("Count: {current}")).semantics(
                WidgetSemantics::new(
                    SemanticKey::new("counter/value").expect("valid key"),
                    SemanticRole::Status,
                )
                .with_label("Count")
                .with_value(current.to_string()),
            ),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 8.0,
                ..FlexLayout::default()
            })),
            padding: Some(Insets::all(10.0)),
            ..Style::empty()
        })
    }
}

#[test]
fn e2e_widget_surface_app_bidirectional_sync_with_agent_kernel() {
    let count = signal(0);
    let kernel_cfg = KernelConfig {
        policy: CapabilityPolicy::default().with_rule(CapabilityRule::allow(ActorSelector::Any)),
        ..KernelConfig::default()
    };
    let mut harness = TestHarness::mount_component_with_kernel(
        CounterComponent { count },
        kernel_cfg,
        HarnessConfig::desktop(420.0, 240.0).with_root_key(
            SemanticKey::new("counter/root").expect("valid key"),
            "Counter",
        ),
    )
    .expect("mount component with WidgetSurfaceApp");

    // Human clicks button -> projected SemanticTree automatically syncs into AgentKernel.
    harness.assert_semantic_value("counter/value", "0");
    harness.click("counter/inc").expect("human click inc");
    harness.assert_semantic_value("counter/value", "1");
    assert!(harness.revision().is_some_and(|r| r.value() >= 1));

    // AI Agent dispatches widget.press & widget.set_value -> UI drains queue and applies them.
    harness
        .dispatch_kernel_action(
            ActionRequest::new(Actor::agent("copilot"), ACTION_PRESS, json!({}))
                .with_target(SemanticKey::new("counter/inc").expect("valid key")),
        )
        .expect("agent press");
    harness
        .dispatch_kernel_action(
            ActionRequest::new(
                Actor::agent("copilot"),
                ACTION_SET_VALUE,
                json!({ "value": "42" }),
            )
            .with_target(SemanticKey::new("counter/value").expect("valid key")),
        )
        .expect("agent set_value");

    let commands = harness.drain_widget_actions();
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[0].action, ACTION_PRESS);
    assert_eq!(commands[1].action, ACTION_SET_VALUE);

    // Apply drained Agent command to reactive state and sync back to Kernel.
    if let Some(v) = commands[1]
        .params
        .get("value")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<i32>().ok())
    {
        count.set(v);
    }
    harness.sync_kernel().expect("sync updated component state");
    harness.assert_semantic_value("counter/value", "42");
    harness.assert_terminal_contains("Count: 42");
}
