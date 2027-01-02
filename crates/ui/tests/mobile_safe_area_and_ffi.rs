use std::cell::Cell;
use std::ffi::CStr;
use std::ptr;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::agent::CapabilityPolicy;
use ironside_kernel::{KernelConfig, KernelHandle};
use ironside_ui::mobile_bridge::{
    IronsideAppHandle, ironside_app_attach_headless, ironside_app_create_default_registered,
    ironside_app_create_registered, ironside_app_create_todo_kernel, ironside_app_destroy,
    ironside_app_export_a11y_snapshot_json, ironside_app_ime_caret_rect,
    ironside_app_ime_text_context_json, ironside_app_pending_approvals_json, ironside_app_revision,
    ironside_app_state, ironside_app_submit, ironside_app_text_input, ironside_string_free,
    register_default_mobile_app_factory, register_mobile_app_factory,
};
use ironside_ui::widget::{Button, TextInput, TextInputMode};
use ironside_ui::*;
use serde_json::{Value, json};

struct SafeAreaButtonPage {
    clicks: Rc<Cell<usize>>,
}

impl Component for SafeAreaButtonPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let clicks = Rc::clone(&self.clicks);
        WidgetNode::container(vec![WidgetNode::component(
            Button::new("Tap Me")
                .on_click(move || clicks.set(clicks.get() + 1))
                .style(Style::empty().size(120.0, 44.0))
                .semantic_key(SemanticKey::new("page/tap").unwrap()),
        )])
        .with_style(
            Style::empty()
                .flex_col()
                .width_percent(100.0)
                .height_percent(100.0),
        )
    }
}

#[test]
fn safe_area_insets_shrink_root_layout_and_viewport_offset_aligns_hit_test_1_to_1() {
    let clicks = Rc::new(Cell::new(0usize));
    let mut ctrl = AppController::new();
    ctrl.start(SafeAreaButtonPage {
        clicks: Rc::clone(&clicks),
    });
    ctrl.attach_headless_surface(800, 1200, 2.0)
        .expect("attach headless");

    // Apply four-sided safe area (logical viewport 400x600 -> safe layout 340x510).
    ctrl.set_safe_area_insets(SafeAreaInsets::new(50.0, 20.0, 40.0, 40.0));
    let app = ctrl.app().unwrap();
    let root_id = app.runtime().widget_tree().unwrap().root().id();
    let root_rect = app.layout().geometry(root_id).unwrap().rect;
    assert!(
        (root_rect.width - 340.0).abs() < 1.0,
        "got {}",
        root_rect.width
    );
    assert!(
        (root_rect.height - 510.0).abs() < 1.0,
        "got {}",
        root_rect.height
    );

    // Button is at layout (0, 0, 120, 44), rendered at screen logical (40, 50, 120, 44) due to
    // viewport_offset = (40, 50). Tapping at physical (120, 130) => screen logical (60, 65)
    // must hit the button 1:1!
    assert!(ctrl.on_touch(TouchPhase::Down, 120.0, 130.0));
    assert_eq!(clicks.get(), 1);

    // Tapping at physical (10, 10) => screen logical (5, 5) is inside top/left safe-area inset
    // (above/left of rendered button) and must NOT hit the button.
    let _ = ctrl.on_touch(TouchPhase::Up, 120.0, 130.0);
    let _ = ctrl.on_touch(TouchPhase::Down, 10.0, 10.0);
    assert_eq!(clicks.get(), 1);
}

#[test]
fn generic_mobile_ffi_factory_creates_custom_registered_app() {
    struct CustomApp;
    impl Component for CustomApp {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::text("Custom Business App")
        }
    }

    register_mobile_app_factory("acme_business_app", || {
        let mut ctrl = AppController::new();
        ctrl.start(CustomApp);
        ctrl
    });

    #[allow(unsafe_code)]
    unsafe {
        let missing = b"unknown_factory";
        assert!(ironside_app_create_registered(missing.as_ptr(), missing.len()).is_null());

        let name = b"acme_business_app";
        let handle = ironside_app_create_registered(name.as_ptr(), name.len());
        assert!(!handle.is_null());
        assert_eq!(ironside_app_state(handle), 1); // StartedNoSurface
        ironside_app_destroy(handle);
    }
}

struct NotesKernelApp {
    entries: Vec<String>,
}

impl KernelApp for NotesKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("notes.demo", "Notes", "1.0.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![ActionDescriptor::new(
            "notes.append",
            "Append Note",
            "Append a note entry",
            ActionRisk::Write,
            json!({ "type": "object", "properties": { "text": { "type": "string" } } }),
        )]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        if request.action != "notes.append" {
            return Err(ActionError::UnknownAction {
                action: request.action.clone(),
            });
        }
        let text = request
            .params
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if text.is_empty() {
            return Err(ActionError::InvalidParams {
                reason: "text must not be empty".into(),
            });
        }
        self.entries.push(text.clone());
        Ok(json!({ "count": self.entries.len(), "text": text }))
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root_key = SemanticKey::new("notes/root")?;
        let input_key = SemanticKey::new("notes/input")?;
        let root =
            b.set_root(SemanticNodeDraft::new(root_key, SemanticRole::Main).with_label("Notes"))?;
        b.add_child(
            root,
            SemanticNodeDraft::new(input_key, SemanticRole::TextInput)
                .with_label("输入笔记")
                .with_action(
                    ActionBinding::new("notes.append")
                        .with_trigger("submit")
                        .with_default_params(json!({ "text": "" })),
                ),
        )?;
        for (idx, item) in self.entries.iter().enumerate() {
            let key = SemanticKey::new(format!("notes/item:{idx}"))?;
            b.add_child(
                root,
                SemanticNodeDraft::new(key, SemanticRole::Text).with_label(item.clone()),
            )?;
        }
        b.build()
    }
}

fn build_notes_controller() -> AppController {
    let config = KernelConfig {
        policy: CapabilityPolicy::human_and_system_default(),
        ..KernelConfig::default()
    };
    let kernel =
        AgentKernel::mount_with_config(NotesKernelApp { entries: vec![] }, config).unwrap();
    let handle = KernelHandle::spawn(kernel);
    let mut ctrl = AppController::new();
    ctrl.start_with_kernel(
        handle,
        Actor::human("mobile-user").with_session("notes"),
        SemanticRenderMetrics::mobile(),
        ViewOverrideRegistry::default(),
    );
    ctrl
}

#[test]
fn default_registered_mobile_factory_mounts_custom_kernel_app_and_interacts_via_cffi() {
    #[allow(unsafe_code)]
    unsafe {
        // Before registering a default factory, the C-FFI entry returns NULL cleanly.
        assert!(ironside_app_create_default_registered().is_null());

        register_default_mobile_app_factory(build_notes_controller);
        let handle = ironside_app_create_default_registered();
        assert!(!handle.is_null());
        assert_eq!(ironside_app_state(handle), 1);
        assert_eq!(ironside_app_revision(handle), 0);
        assert_eq!(ironside_app_attach_headless(handle, 780, 1688, 2.0), 0);
        assert_eq!(ironside_app_state(handle), 2);

        // Focus the custom KernelApp SemanticTextInput, type + submit -> commits Revision(1).
        (&mut *handle).controller_mut().focus_next();
        let note = "第一条自定义笔记";
        assert_eq!(
            ironside_app_text_input(handle, note.as_ptr(), note.len()),
            1
        );
        assert_eq!(ironside_app_submit(handle), 1);
        assert_eq!(ironside_app_revision(handle), 1);

        ironside_app_destroy(handle);
    }
}

struct ScrollableImePage {
    editor: Signal<TextEditor>,
}

impl Component for ScrollableImePage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut children = Vec::new();
        for i in 0..8 {
            children.push(
                WidgetNode::container(vec![WidgetNode::text(format!("Header {i}"))]).with_style(
                    Style {
                        width: Some(300.0),
                        height: Some(30.0),
                        flex_shrink: Some(0.0),
                        ..Style::default()
                    },
                ),
            );
        }
        children.push(WidgetNode::component(
            TextInput::new(self.editor)
                .mode(TextInputMode::SingleLine)
                .placeholder("请输入内容")
                .width(260.0),
        ));
        children.push(WidgetNode::component(
            Button::new("NonEditable").style(Style::empty().size(120.0, 36.0)),
        ));
        for i in 0..8 {
            children.push(
                WidgetNode::container(vec![WidgetNode::text(format!("Footer {i}"))]).with_style(
                    Style {
                        width: Some(300.0),
                        height: Some(30.0),
                        flex_shrink: Some(0.0),
                        ..Style::default()
                    },
                ),
            );
        }

        WidgetNode::container(children).with_style(Style {
            width: Some(320.0),
            height: Some(360.0),
            overflow: Some(Overflow::Scroll),
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                ..FlexLayout::default()
            })),
            ..Style::default()
        })
    }
}

#[test]
fn bidirectional_ime_snapshot_and_cffi_sync_caret_selection_scroll_safe_area_and_context() {
    let editor = Signal::new(TextEditor::new());
    let mut ctrl = AppController::new();
    ctrl.start(ScrollableImePage { editor });
    ctrl.attach_headless_surface(720, 800, 2.0)
        .expect("attach headless");

    // 1. Focus is initially on TextInput (from start()); verify empty input excludes placeholder.
    let empty_snap = ctrl.ime_snapshot().expect("focused TextInput IME snapshot");
    assert_eq!(empty_snap.text_before_cursor(32), "");
    assert_eq!(empty_snap.text_after_cursor(32), "");
    assert_eq!(empty_snap.selected_text(), None);
    assert!(empty_snap.selection_rects.is_empty());
    assert!(empty_snap.caret_rect.width > 0.0 && empty_snap.caret_rect.height > 0.0);
    let initial_caret = empty_snap.caret_rect;

    // 2. Type mixed ASCII + CJK text, move caret left by 2 chars -> "Hello 你好|世界".
    assert!(ctrl.on_text_input("Hello 你好世界"));
    assert!(ctrl.on_key(Key::ArrowLeft, KeyModifiers::default()));
    assert!(ctrl.on_key(Key::ArrowLeft, KeyModifiers::default()));

    let mid_snap = ctrl.ime_snapshot().expect("mid-text IME snapshot");
    assert_eq!(mid_snap.text_before_cursor(0), "");
    assert_eq!(mid_snap.text_before_cursor(2), "你好");
    assert_eq!(mid_snap.text_before_cursor(4), "o 你好");
    assert_eq!(mid_snap.text_before_cursor(64), "Hello 你好");
    assert_eq!(mid_snap.text_after_cursor(0), "");
    assert_eq!(mid_snap.text_after_cursor(1), "世");
    assert_eq!(mid_snap.text_after_cursor(64), "世界");
    assert_eq!(mid_snap.selected_text(), None);
    assert!(
        mid_snap.caret_rect.x > initial_caret.x,
        "caret x should advance right after typing: {} vs {}",
        mid_snap.caret_rect.x,
        initial_caret.x
    );

    // 3. Select "你好" with Shift+ArrowLeft x2 -> selected_text & non-empty selection_rects.
    let shift = KeyModifiers {
        shift: true,
        ..KeyModifiers::default()
    };
    assert!(ctrl.on_key(Key::ArrowLeft, shift));
    assert!(ctrl.on_key(Key::ArrowLeft, shift));

    let sel_snap = ctrl.ime_snapshot().expect("selection IME snapshot");
    assert_eq!(sel_snap.selected_text(), Some("你好"));
    assert_eq!(sel_snap.text_before_cursor(32), "Hello ");
    assert_eq!(sel_snap.text_after_cursor(32), "你好世界");
    assert!(
        !sel_snap.selection_rects.is_empty(),
        "expected non-empty selection_rects"
    );
    let sel_rect_before = sel_snap.selection_rects[0];
    assert!(sel_rect_before.width > 0.0 && sel_rect_before.height > 0.0);
    let caret_before_offsets = sel_snap.caret_rect;

    // 4. Scroll the outer container + apply four-sided safe area + soft keyboard avoidance.
    let scroll_root_id = ctrl
        .app()
        .unwrap()
        .runtime()
        .widget_tree()
        .unwrap()
        .root()
        .id();
    // Drag upward inside scroll container (logical dy = -40 -> scroll_y increases by ~40).
    let _ = ctrl.on_touch_at(TouchPhase::Down, 100.0, 140.0, Duration::from_millis(0));
    let _ = ctrl.on_touch_at(TouchPhase::Move, 100.0, 60.0, Duration::from_millis(20));
    let _ = ctrl.on_touch_at(TouchPhase::Up, 100.0, 60.0, Duration::from_millis(30));
    // Re-focus TextInput (tapping Header cleared focus; selection in TextEditor is preserved).
    assert!(ctrl.focus_next().is_some());
    let scroll_y = ctrl
        .app()
        .unwrap()
        .runtime()
        .scroll_offset(scroll_root_id)
        .y;
    assert!(scroll_y > 0.0, "expected container scroll_y > 0");

    ctrl.set_safe_area_insets(SafeAreaInsets::new(48.0, 16.0, 34.0, 24.0));
    let avoidance = ctrl.set_soft_keyboard_height(260.0);
    let (vp_x, vp_y) = ctrl.app().unwrap().runtime().viewport_offset();
    assert!((vp_x - 24.0).abs() < 1e-3);
    assert!((vp_y - (48.0 - avoidance)).abs() < 1e-3);

    let shifted_snap = ctrl.ime_snapshot().expect("shifted IME snapshot");
    assert!(
        (shifted_snap.caret_rect.x - (caret_before_offsets.x + vp_x)).abs() < 1.5,
        "caret x should include safe_area.left: got {}, expected ~{}",
        shifted_snap.caret_rect.x,
        caret_before_offsets.x + vp_x
    );
    assert!(
        (shifted_snap.caret_rect.y - (caret_before_offsets.y - scroll_y + vp_y)).abs() < 1.5,
        "caret y should include -scroll_y + safe_area.top - avoidance: got {}, expected ~{}",
        shifted_snap.caret_rect.y,
        caret_before_offsets.y - scroll_y + vp_y
    );
    assert!(
        (shifted_snap.selection_rects[0].x - (sel_rect_before.x + vp_x)).abs() < 1.5,
        "selection rect x should include safe_area.left"
    );
    assert!(
        (shifted_snap.selection_rects[0].y - (sel_rect_before.y - scroll_y + vp_y)).abs() < 1.5,
        "selection rect y should include -scroll_y + safe_area.top - avoidance"
    );

    // 5. Verify C-FFI read-only queries & null guards match AppController snapshot 1:1.
    #[allow(unsafe_code)]
    unsafe {
        let mut x = 0.0f32;
        let mut y = 0.0f32;
        let mut w = 0.0f32;
        let mut h = 0.0f32;
        assert_eq!(
            ironside_app_ime_caret_rect(ptr::null(), &mut x, &mut y, &mut w, &mut h),
            -1
        );
        assert!(ironside_app_ime_text_context_json(ptr::null(), 16, 16).is_null());

        let handle = IronsideAppHandle::from_controller(ctrl);
        assert_eq!(
            ironside_app_ime_caret_rect(handle, ptr::null_mut(), &mut y, &mut w, &mut h),
            -1
        );
        assert_eq!(
            ironside_app_ime_caret_rect(handle, &mut x, &mut y, &mut w, &mut h),
            1
        );
        assert!((x - shifted_snap.caret_rect.x).abs() < 1e-3);
        assert!((y - shifted_snap.caret_rect.y).abs() < 1e-3);
        assert!((w - shifted_snap.caret_rect.width).abs() < 1e-3);
        assert!((h - shifted_snap.caret_rect.height).abs() < 1e-3);

        let raw_json = ironside_app_ime_text_context_json(handle, 4, 3);
        assert!(!raw_json.is_null());
        let parsed: Value = serde_json::from_str(CStr::from_ptr(raw_json).to_str().unwrap())
            .expect("valid IME JSON");
        ironside_string_free(raw_json);
        assert_eq!(parsed["text_before"].as_str(), Some("llo "));
        assert_eq!(parsed["text_after"].as_str(), Some("你好世"));
        assert_eq!(parsed["selected_text"].as_str(), Some("你好"));
        assert!(!parsed["selection_rects"].as_array().unwrap().is_empty());

        // Move focus to the non-editable Button -> IME queries return 0 / NULL.
        (&mut *handle).controller_mut().focus_next();
        assert_eq!(
            ironside_app_ime_caret_rect(handle, &mut x, &mut y, &mut w, &mut h),
            0
        );
        assert!(ironside_app_ime_text_context_json(handle, 16, 16).is_null());

        ironside_app_destroy(handle);
    }
}

#[test]
fn semantic_text_input_ime_context_excludes_prompt_and_placeholder() {
    #[allow(unsafe_code)]
    unsafe {
        let handle = ironside_app_create_todo_kernel();
        assert!(!handle.is_null());
        assert_eq!(ironside_app_attach_headless(handle, 780, 1688, 2.0), 0);

        // Before focusing any input, IME context is NULL.
        assert!(ironside_app_ime_text_context_json(handle, 32, 32).is_null());

        // Focus `todo/input` (SemanticTextInput): empty draft must not leak "❯ " or placeholder.
        (&mut *handle).controller_mut().focus_next();
        let raw_empty = ironside_app_ime_text_context_json(handle, 32, 32);
        assert!(!raw_empty.is_null());
        let empty_json: Value =
            serde_json::from_str(CStr::from_ptr(raw_empty).to_str().unwrap()).unwrap();
        ironside_string_free(raw_empty);
        assert_eq!(empty_json["text_before"].as_str(), Some(""));
        assert_eq!(empty_json["text_after"].as_str(), Some(""));

        let text = "买咖啡";
        assert_eq!(
            ironside_app_text_input(handle, text.as_ptr(), text.len()),
            1
        );
        let raw_filled = ironside_app_ime_text_context_json(handle, 32, 32);
        assert!(!raw_filled.is_null());
        let filled_json: Value =
            serde_json::from_str(CStr::from_ptr(raw_filled).to_str().unwrap()).unwrap();
        ironside_string_free(raw_filled);
        assert_eq!(filled_json["text_before"].as_str(), Some("买咖啡"));
        assert_eq!(filled_json["text_after"].as_str(), Some(""));

        // Layer B ABI contract: 4-byte Emoji UTF-8 round-trip, A11y/Approval JSON, RAII free.
        let emoji_payload = " 🚀🔥👨‍👩‍👧‍👦";
        assert_eq!(
            ironside_app_text_input(handle, emoji_payload.as_ptr(), emoji_payload.len()),
            1
        );
        let raw_emoji = ironside_app_ime_text_context_json(handle, 64, 64);
        assert!(!raw_emoji.is_null());
        let emoji_json: Value =
            serde_json::from_str(CStr::from_ptr(raw_emoji).to_str().unwrap()).unwrap();
        ironside_string_free(raw_emoji);
        assert_eq!(emoji_json["text_before"].as_str(), Some("买咖啡 🚀🔥👨‍👩‍👧‍👦"));

        let raw_a11y = ironside_app_export_a11y_snapshot_json(handle);
        assert!(!raw_a11y.is_null());
        let a11y_json: Value =
            serde_json::from_str(CStr::from_ptr(raw_a11y).to_str().unwrap()).unwrap();
        ironside_string_free(raw_a11y);
        assert!(a11y_json["nodes"].as_array().is_some_and(|n| !n.is_empty()));

        let raw_approvals = ironside_app_pending_approvals_json(handle);
        assert!(!raw_approvals.is_null());
        let approvals_json: Value =
            serde_json::from_str(CStr::from_ptr(raw_approvals).to_str().unwrap()).unwrap();
        ironside_string_free(raw_approvals);
        assert!(approvals_json.is_array());

        ironside_app_destroy(handle);
    }
}
