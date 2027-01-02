use std::sync::Arc;
use std::time::Duration;

use ironside_core::agent::{ActionRequest, Actor};
use ironside_core::component::{
    BuildContext, Component, Key, Modifiers, PointerButton, ScrollDelta, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::os_capabilities::MemoryOsCapabilities;
use ironside_core::semantic::SemanticRole;
use ironside_core::style::Style;
use ironside_core::types::WidgetId;
use ironside_engine::runtime::MemoryClipboard;
use serde_json::json;

use super::{
    DEFAULT_VIEWPORT_HEIGHT, DEFAULT_VIEWPORT_WIDTH, HarnessConfig, HarnessError, Locator,
    TestHarness, TraceKey, TraceModifiers, TracePointerButton, TraceScrollDelta,
    UI_TRACE_FORMAT_VERSION, UiInteractionTrace,
};

struct MinimalComponent;

impl Component for MinimalComponent {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::text("Hello Harness").with_style(Style {
            width: Some(160.0),
            height: Some(32.0),
            ..Style::empty()
        })
    }
}

#[test]
fn config_sanitizes_scale_and_viewport_dimensions() {
    let cfg = HarnessConfig::desktop(-50.0, 0.0).with_scale_factor(f32::NAN);
    let harness = TestHarness::mount_with_config(MinimalComponent, cfg);
    assert_eq!(harness.viewport(), Size::new(1.0, 1.0));
    assert!((harness.scale_factor() - 1.0).abs() <= f32::EPSILON);

    let default_harness = TestHarness::mount(MinimalComponent);
    assert_eq!(
        default_harness.viewport(),
        Size::new(DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT)
    );
}

#[test]
fn shared_clipboard_and_os_capabilities_injection() {
    let clipboard = Arc::new(MemoryClipboard::new());
    let os = Arc::new(MemoryOsCapabilities::new());
    let cfg = HarnessConfig::default()
        .with_clipboard(Arc::clone(&clipboard))
        .with_os_capabilities(Arc::clone(&os));
    let harness = TestHarness::mount_with_config(MinimalComponent, cfg);

    harness.set_clipboard_text("shared-secret");
    assert_eq!(harness.clipboard_text().as_deref(), Some("shared-secret"));
    assert!(Arc::ptr_eq(&harness.clipboard(), &clipboard));
    assert!(Arc::ptr_eq(&harness.os_capabilities(), &os));
}

#[test]
fn detached_harness_errors_on_kernel_and_unfocused_inputs() {
    let mut harness = TestHarness::mount(MinimalComponent);
    assert_eq!(harness.revision(), None);
    assert!(harness.pending_approvals().is_empty());
    assert!(harness.active_leases().is_empty());
    assert!(matches!(
        harness.action_log(),
        Err(HarnessError::NoKernelAttached)
    ));
    assert!(matches!(
        harness.dispatch_kernel_action(ActionRequest::new(Actor::human("u"), "noop", json!({}))),
        Err(HarnessError::NoKernelAttached)
    ));
    assert!(matches!(
        harness.type_text("abc"),
        Err(HarnessError::NoFocusedWidget)
    ));
    assert!(matches!(
        harness.ime_preedit("ni", Some((0, 2))),
        Err(HarnessError::NoFocusedWidget)
    ));
    assert!(matches!(
        harness.ime_commit("你"),
        Err(HarnessError::NoFocusedWidget)
    ));
    assert!(matches!(
        harness.ime_cancel(),
        Err(HarnessError::NoFocusedWidget)
    ));
    assert!(matches!(
        harness.locate(&Locator::key("missing/node")),
        Err(HarnessError::NotFound { .. })
    ));
}

#[test]
fn trace_rejects_unsupported_version_and_round_trips_mirror_types() {
    let bad = format!(
        r#"{{"version":{},"viewport":[800.0,600.0],"scale_factor":1.0,"actions":[]}}"#,
        UI_TRACE_FORMAT_VERSION + 99
    );
    let err = UiInteractionTrace::from_json(&bad).expect_err("version mismatch must fail");
    assert!(matches!(
        err,
        HarnessError::UnsupportedTraceVersion {
            found,
            expected: UI_TRACE_FORMAT_VERSION
        } if found == UI_TRACE_FORMAT_VERSION + 99
    ));

    assert_eq!(
        PointerButton::from(TracePointerButton::from(PointerButton::Right)),
        PointerButton::Right
    );
    assert_eq!(
        PointerButton::from(TracePointerButton::from(PointerButton::Middle)),
        PointerButton::Middle
    );
    let mods = Modifiers {
        shift: true,
        ctrl: false,
        alt: true,
        meta: true,
    };
    assert_eq!(Modifiers::from(TraceModifiers::from(mods)), mods);
    for key in [
        Key::Character("x".into()),
        Key::Enter,
        Key::Escape,
        Key::Backspace,
        Key::Tab,
        Key::ArrowUp,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowRight,
        Key::Delete,
        Key::Home,
        Key::End,
        Key::PageUp,
        Key::PageDown,
        Key::Insert,
        Key::Space,
        Key::F(12),
    ] {
        let round = Key::from(&TraceKey::from(&key));
        assert_eq!(round, key);
    }
    assert_eq!(
        ScrollDelta::from(TraceScrollDelta::from(ScrollDelta::Lines(1.5, -2.0))),
        ScrollDelta::Lines(1.5, -2.0)
    );
    assert_eq!(
        ScrollDelta::from(TraceScrollDelta::from(ScrollDelta::Pixels(12.0, 24.0))),
        ScrollDelta::Pixels(12.0, 24.0)
    );
}

#[test]
fn locator_display_and_idle_clock_behavior() {
    assert_eq!(Locator::key("a/b").to_string(), "key:a/b");
    assert_eq!(
        Locator::role(SemanticRole::Button).to_string(),
        "role:Button"
    );
    assert_eq!(
        Locator::role_nth(SemanticRole::Button, 2).to_string(),
        "role:Button[2]"
    );
    assert_eq!(Locator::label("Save").to_string(), "label:\"Save\"");
    assert_eq!(
        Locator::label_nth("Save", 1).to_string(),
        "label:\"Save\"[1]"
    );
    assert_eq!(
        Locator::widget_id(WidgetId::new(42)).to_string(),
        "widget_id:42"
    );

    let mut harness = TestHarness::mount(MinimalComponent);
    assert_eq!(harness.now(), Duration::ZERO);
    assert_eq!(harness.next_deadline(), None);
    let report = harness.run_until_idle(10);
    assert!(report.settled);
    assert_eq!(report.steps, 0);
    assert_eq!(report.elapsed, Duration::ZERO);
}
