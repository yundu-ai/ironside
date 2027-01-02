use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use ironside_core::component::{
    BuildContext, Component, Key, Modifiers, ScrollDelta, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::{Insets, Point, Size};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{
    Color, FlexDirection, FlexLayout, LayoutMode, Style, StyleTransition, TransitionEasing,
};
use ironside_core::text::TextEditor;
use ironside_devtools::{HarnessConfig, Locator, TestHarness};
use ironside_engine::runtime::{DisplayRefreshRate, MemoryClipboard, SpringConfig};
use ironside_reactivity::{Signal, signal};
use ironside_widget::{Button, TextInput};

use crate::fixtures::{PlaygroundApp, PlaygroundState};

#[test]
fn e2e_semantic_locators_inputs_clipboard_and_cjk_ime() {
    let clipboard = Arc::new(MemoryClipboard::new());
    let state = PlaygroundState::new(Arc::clone(&clipboard));
    let mut harness = TestHarness::mount_with_config(
        PlaygroundApp {
            state: state.clone(),
        },
        HarnessConfig::desktop(640.0, 520.0).with_clipboard(Arc::clone(&clipboard)),
    );

    // 1. Semantic-first locators: by SemanticKey, SemanticRole, and label.
    let input_by_key = harness
        .find_by_key("play/input")
        .expect("find input by key");
    assert_eq!(input_by_key.role, Some(SemanticRole::TextInput));
    assert_eq!(input_by_key.label.as_deref(), Some("Search Query"));
    assert!(input_by_key.bounds.width > 100.0 && input_by_key.bounds.height > 10.0);

    let buttons = harness.find_by_role(SemanticRole::Button);
    assert_eq!(buttons.len(), 1);
    assert_eq!(
        buttons[0].semantic_key.as_ref().map(SemanticKey::as_str),
        Some("play/submit")
    );

    let by_label = harness
        .find_first_by_label("Submit")
        .expect("find Submit button by label");
    assert_eq!(by_label.widget_id, buttons[0].widget_id);

    let input_geom = harness
        .geometry_of("play/input")
        .expect("computed geometry for input");
    assert_eq!(input_geom, input_by_key.geometry);

    // 2. Click input, type ASCII, paste via virtual MemoryClipboard shortcut.
    harness.click("play/input").expect("click input");
    harness.assert_focused_key("play/input");
    harness.type_text("Hi ").expect("type ASCII");

    harness.set_clipboard_text("Ironside ");
    let paste_mods = Modifiers {
        meta: cfg!(target_os = "macos"),
        ctrl: !cfg!(target_os = "macos"),
        ..Modifiers::default()
    };
    harness
        .press_key(Key::Character("v".into()), paste_mods)
        .expect("paste from MemoryClipboard");
    assert_eq!(state.editor.with(|e| e.text.clone()), "Hi Ironside ");

    // 3. Full Chinese IME composition: Preedit -> snapshot -> Cancel -> Compose (Preedit + Commit).
    harness
        .ime_preedit("nihao", Some((0, 5)))
        .expect("IME preedit");
    let snap_preedit = harness
        .ime_snapshot()
        .expect("ImeSnapshot while TextInput focused");
    assert_eq!(snap_preedit.composing_text(), Some("nihao"));

    harness.ime_cancel().expect("IME cancel");
    let snap_cancelled = harness.ime_snapshot().expect("ImeSnapshot after cancel");
    assert_eq!(snap_cancelled.composing_text(), None);
    assert_eq!(state.editor.with(|e| e.text.clone()), "Hi Ironside ");

    harness
        .ime_compose("shijie", "世界")
        .expect("IME compose CJK");
    assert_eq!(state.editor.with(|e| e.text.clone()), "Hi Ironside 世界");
    let snap_committed = harness.ime_snapshot().expect("ImeSnapshot after commit");
    assert_eq!(snap_committed.composing_text(), None);
    assert!(snap_committed.full_text().contains("世界"));

    // 4. Click Submit button by label and Checkbox by label.
    harness
        .click(Locator::label("Submit"))
        .expect("click Submit");
    assert_eq!(state.submitted.get(), "Hi Ironside 世界");
    assert_eq!(state.telemetry.borrow().button_clicks, 1);

    harness
        .click(Locator::label("Accept Terms"))
        .expect("toggle checkbox");
    assert!(state.checked.get());

    // 5. Double-click, drag, pinch on InteractiveCanvas, and wheel scroll on Scroll container.
    harness
        .double_click("play/canvas")
        .expect("double click canvas");
    assert_eq!(state.telemetry.borrow().double_clicks, 1);

    let canvas = harness.find_by_key("play/canvas").expect("canvas handle");
    let drag_from = Point::new(canvas.bounds.x + 12.0, canvas.center.y);
    let drag_to = Point::new(canvas.bounds.x + 180.0, canvas.center.y);
    harness
        .drag(drag_from, drag_to, 5)
        .expect("drag across canvas");
    assert!(state.telemetry.borrow().drag_moves >= 5);
    assert!(state.telemetry.borrow().drag_completed);

    harness.pinch("play/canvas", 0.35).expect("pinch canvas");
    let scale = state
        .telemetry
        .borrow()
        .last_pinch_scale
        .expect("pinch scale recorded");
    assert!((scale - 1.35).abs() < 1e-4);

    let row0_before = harness.find_by_key("play/row/0").expect("row 0 before");
    let list_handle = harness.find_by_key("play/list").expect("list handle");
    let scrolled = harness
        .scroll("play/list", ScrollDelta::Pixels(0.0, 96.0))
        .expect("scroll list");
    assert!(scrolled);
    assert!(harness.scroll_offset(list_handle.widget_id).y > 0.0);
    let row0_after = harness.find_by_key("play/row/0").expect("row 0 after");
    assert!(
        row0_after.bounds.y < row0_before.bounds.y,
        "viewport bounds must reflect ancestor scroll offset"
    );

    // 6. Offline RGBA framebuffer, custom renderer hook, and Terminal CellBuffer assertions.
    harness.assert_rendered_non_empty();
    let mem_frame = harness.render_memory_rgba();
    assert_eq!(mem_frame.width, 640);
    assert_eq!(mem_frame.height, 520);
    assert!(mem_frame.pixel(16, 16).is_some());

    let custom_draw_calls = harness.render_with(|scene, vp, scale| {
        assert_eq!(vp, Size::new(640.0, 520.0));
        assert!((scale - 1.0).abs() <= f32::EPSILON);
        scene.draw_calls.len()
    });
    assert!(custom_draw_calls > 0);

    let term = harness.render_terminal();
    assert!(term.contains_text("Submitted: Hi Ironside"));
    assert!(!term.ansi.is_empty());
}

// ===========================================================================
// Fixture 2: Virtual monotonic clock, transitions, reduced-motion, and idle
// ===========================================================================

struct AnimatedBoxApp {
    expanded: Signal<bool>,
    editor: Signal<TextEditor>,
}

impl Component for AnimatedBoxApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let expanded = self.expanded.get();
        let expanded_sig = self.expanded;
        let toggle = Button::new("Toggle")
            .semantic_key(SemanticKey::new("anim/toggle").expect("valid key"))
            .on_click(move || {
                expanded_sig.set(!expanded_sig.get());
            });

        let panel = WidgetNode::container(vec![WidgetNode::text(if expanded {
            "Expanded"
        } else {
            "Collapsed"
        })])
        .with_style(Style {
            width: Some(200.0),
            height: Some(60.0),
            opacity: Some(if expanded { 1.0 } else { 0.25 }),
            background_color: Some(if expanded {
                Color::rgb(40, 180, 120)
            } else {
                Color::rgb(50, 60, 80)
            }),
            transition: Some(StyleTransition {
                duration_ms: 240,
                easing: TransitionEasing::EaseInOut,
            }),
            ..Style::empty()
        })
        .semantics(
            WidgetSemantics::new(
                SemanticKey::new("anim/panel").expect("valid key"),
                SemanticRole::Region,
            )
            .with_label("Animated Panel"),
        );

        let input = TextInput::new(self.editor)
            .semantic_key(SemanticKey::new("anim/input").expect("valid key"))
            .label("Input");

        WidgetNode::container(vec![
            WidgetNode::component(toggle),
            panel,
            WidgetNode::component(input),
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
fn e2e_virtual_clock_transitions_reduced_motion_and_idle() {
    let expanded = signal(false);
    let editor = signal(TextEditor::new());
    let mut harness = TestHarness::mount_with_config(
        AnimatedBoxApp { expanded, editor },
        HarnessConfig::desktop(480.0, 320.0),
    );
    harness.set_display_refresh_rate(DisplayRefreshRate::Hz120);

    // Static initial screen must be completely idle (zero busy-loop wakeups).
    assert_eq!(harness.next_deadline(), None);
    let initial_idle = harness.run_until_idle(16);
    assert!(initial_idle.settled);
    assert_eq!(initial_idle.steps, 0);

    // Schedule a virtual timer + trigger a declarative style transition + a spring transition.
    let timer_fired = Rc::new(RefCell::new(false));
    let timer_flag = Rc::clone(&timer_fired);
    harness
        .runtime_mut()
        .schedule_timer(Duration::from_millis(120), move || {
            *timer_flag.borrow_mut() = true;
        });

    let panel_id = harness.find_by_key("anim/panel").expect("panel").widget_id;
    harness.click("anim/toggle").expect("toggle panel");
    harness.runtime_mut().start_spring_transition(
        panel_id,
        "offset_x",
        0.0,
        100.0,
        SpringConfig::snappy(),
    );

    assert!(harness.runtime().has_active_transitions());
    assert!(harness.next_deadline().is_some());

    // Mid-way step: timer not yet fired at 60ms, spring mid-flight.
    harness.advance(Duration::from_millis(60));
    assert!(!*timer_fired.borrow());
    let mid_spring = harness
        .runtime()
        .sample_scalar_transition(panel_id, "offset_x")
        .expect("spring mid-flight");
    assert!(mid_spring > 0.0 && mid_spring < 100.0);

    // Advance past 120ms timer.
    harness.advance_to(Duration::from_millis(130));
    assert!(*timer_fired.borrow());

    // Run until all animations and timers settle completely.
    let full_motion_report = harness.run_until_idle(500);
    assert!(full_motion_report.settled);
    assert!(full_motion_report.steps > 0);
    assert_eq!(harness.next_deadline(), None);
    assert!(!harness.runtime().has_active_transitions());

    // Focus TextInput (activates infinite caret blink), start a new transition, and verify
    // `run_until_transitions_idle` settles cleanly while caret blink remains active.
    harness.click("anim/input").expect("focus input");
    harness.runtime_mut().start_spring_transition(
        panel_id,
        "offset_y",
        0.0,
        48.0,
        SpringConfig::gentle(),
    );
    assert!(harness.runtime().has_active_transitions());
    let trans_idle = harness.run_until_transitions_idle(500);
    assert!(trans_idle.settled);
    assert!(!harness.runtime().has_active_transitions());

    // Enable prefers-reduced-motion: declarative transitions settle far faster / immediately.
    harness.set_reduced_motion(true);
    let before_rm = harness.now();
    harness
        .click("anim/toggle")
        .expect("toggle under reduced motion");
    let rm_report = harness.run_until_transitions_idle(100);
    assert!(rm_report.settled);
    assert!(
        harness.now().saturating_sub(before_rm) <= Duration::from_millis(100),
        "reduced motion must degrade long transitions promptly"
    );
}
