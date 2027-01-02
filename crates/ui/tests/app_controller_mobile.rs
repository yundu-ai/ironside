use std::ffi::{CStr, c_void};
use std::ptr;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use ironside_core::agent::{ActionRequest, Actor, DispatchOutcome};
use ironside_core::semantic::SemanticKey;
use ironside_ui::mobile_bridge::{
    decode_special_key, decode_touch_phase, ironside_app_attach_headless, ironside_app_create_todo,
    ironside_app_create_todo_kernel, ironside_app_decide_approval, ironside_app_destroy,
    ironside_app_detach_surface, ironside_app_on_background, ironside_app_on_key_special,
    ironside_app_on_key_utf8, ironside_app_on_touch, ironside_app_pending_approval_count,
    ironside_app_pending_approvals_json, ironside_app_render_frame, ironside_app_resize,
    ironside_app_resume_headless, ironside_app_revision, ironside_app_set_redraw_callback,
    ironside_app_state, ironside_app_sync_if_dirty, ironside_app_sync_kernel, ironside_string_free,
    map_android_motion_action, map_harmony_touch_type,
};
use ironside_ui::todo_app::{TodoApp, TodoMetrics, TodoState};
use ironside_ui::{AppController, AppLifecycleState, Key, KeyModifiers, TouchPhase, WidgetKind};
use serde_json::{Value, json};

fn find_widget_center_physical(controller: &AppController, needle: &str) -> Option<(f32, f32)> {
    let app = controller.app()?;
    let tree = app.runtime().widget_tree()?;
    let scale = app.scale_factor();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let w = tree.get(id)?;
        if let WidgetKind::Text(text) = w.kind() {
            if text.contains(needle) {
                let rect = app.layout().geometry(id)?.rect;
                return Some((
                    (rect.x + rect.width * 0.5) * scale,
                    (rect.y + rect.height * 0.5) * scale,
                ));
            }
        }
        for &child in w.children().iter().rev() {
            stack.push(child);
        }
    }
    None
}

#[test]
fn app_controller_handles_out_of_order_calls_and_mobile_todo_background_resume_loop() {
    let mut ctrl = AppController::new();
    assert_eq!(ctrl.state(), AppLifecycleState::Uninitialized);

    assert!(ctrl.render_frame().expect("safe uninit render").is_none());
    assert!(!ctrl.on_touch(TouchPhase::Down, 10.0, 10.0));
    assert!(!ctrl.on_key(Key::Enter, KeyModifiers::default()));
    ctrl.detach_surface();
    assert!(ctrl.attach_headless_surface(390, 844, 3.0).is_err());

    let state = TodoState::new();
    ctrl.start(TodoApp::with_state(state.clone()).with_metrics(TodoMetrics::desktop()));
    assert_eq!(ctrl.state(), AppLifecycleState::StartedNoSurface);
    assert!(ctrl.render_frame().expect("no surface yet").is_none());

    ctrl.attach_headless_surface(1170, 2532, 3.0)
        .expect("attach 3x portrait headless surface");
    assert_eq!(ctrl.state(), AppLifecycleState::Active);
    let first_frame = ctrl
        .render_frame()
        .expect("first frame")
        .expect("initial frame produced");
    assert_eq!((first_frame.width, first_frame.height), (1170, 2532));

    for ch in "手机买牛奶".chars() {
        assert!(ctrl.on_key(Key::Character(ch.to_string()), KeyModifiers::default()));
    }
    assert!(ctrl.on_key(Key::Enter, KeyModifiers::default()));
    assert_eq!(state.items().len(), 1);
    assert_eq!(state.items()[0].title, "手机买牛奶");

    let after_add = ctrl
        .render_frame()
        .expect("render after add")
        .expect("updated pixels");
    assert_ne!(first_frame.pixels, after_add.pixels);

    let (item_x, item_y) =
        find_widget_center_physical(&ctrl, "手机买牛奶").expect("todo item coords");
    assert!(ctrl.on_touch(TouchPhase::Down, item_x, item_y));
    assert!(!ctrl.on_touch(TouchPhase::Move, item_x + 2.0, item_y));
    assert!(!ctrl.on_touch(TouchPhase::Up, item_x + 2.0, item_y));
    assert!(state.items()[0].completed);
    assert!(!ctrl.on_touch(TouchPhase::Cancel, 0.0, 0.0));

    ctrl.resize(1200, 600, 2.0);
    let landscape = ctrl
        .render_frame()
        .expect("landscape render")
        .expect("landscape pixels");
    assert_eq!((landscape.width, landscape.height), (1200, 600));

    ctrl.detach_surface();
    assert_eq!(ctrl.state(), AppLifecycleState::Paused);
    assert!(ctrl.render_frame().expect("paused render skip").is_none());
    assert!(!ctrl.on_touch(TouchPhase::Down, 10.0, 10.0));
    assert_eq!(state.items().len(), 1);
    assert!(state.items()[0].completed);

    ctrl.resume_headless_surface(800, 1200, 2.0)
        .expect("resume surface");
    assert_eq!(ctrl.state(), AppLifecycleState::Active);
    let resumed = ctrl
        .render_frame()
        .expect("resumed render")
        .expect("resumed pixels");
    assert_eq!((resumed.width, resumed.height), (800, 1200));
    assert_eq!(state.items()[0].title, "手机买牛奶");
    assert!(state.items()[0].completed);
}

#[test]
#[allow(unsafe_code)]
fn ios_cffi_handle_and_android_harmony_touch_mappers_satisfy_contract() {
    unsafe {
        assert_eq!(ironside_app_state(std::ptr::null()), -1);
        assert_eq!(
            ironside_app_attach_headless(std::ptr::null_mut(), 100, 100, 1.0),
            -1
        );
        assert_eq!(ironside_app_render_frame(std::ptr::null_mut()), -1);
        ironside_app_destroy(std::ptr::null_mut());

        let handle = ironside_app_create_todo();
        assert!(!handle.is_null());
        assert_eq!(ironside_app_state(handle), 1);

        assert_eq!(ironside_app_attach_headless(handle, 750, 1334, 2.0), 0);
        assert_eq!(ironside_app_state(handle), 2);
        assert_eq!(ironside_app_render_frame(handle), 1);
        assert_eq!(ironside_app_render_frame(handle), 0);

        let text = "FFI任务";
        assert_eq!(
            ironside_app_on_key_utf8(handle, text.as_ptr(), text.len()),
            1
        );
        assert_eq!(ironside_app_on_key_special(handle, 1), 1);
        assert_eq!(ironside_app_on_touch(handle, 99, 0.0, 0.0), -1);
        assert_eq!(ironside_app_on_touch(handle, 3, 0.0, 0.0), 0);
        assert_eq!(ironside_app_render_frame(handle), 1);

        assert_eq!(ironside_app_resize(handle, 1334, 750, 2.0), 0);
        assert_eq!(ironside_app_render_frame(handle), 1);

        assert_eq!(ironside_app_detach_surface(handle), 0);
        assert_eq!(ironside_app_state(handle), 3);
        assert_eq!(ironside_app_render_frame(handle), 0);

        assert_eq!(ironside_app_resume_headless(handle, 750, 1334, 2.0), 0);
        assert_eq!(ironside_app_state(handle), 2);
        assert_eq!(ironside_app_render_frame(handle), 1);

        ironside_app_destroy(handle);
    }

    assert_eq!(map_android_motion_action(0), Some(TouchPhase::Down));
    assert_eq!(map_android_motion_action(2), Some(TouchPhase::Move));
    assert_eq!(map_android_motion_action(1), Some(TouchPhase::Up));
    assert_eq!(map_android_motion_action(3), Some(TouchPhase::Cancel));
    assert_eq!(map_android_motion_action(99), None);

    assert_eq!(map_harmony_touch_type(0), Some(TouchPhase::Down));
    assert_eq!(map_harmony_touch_type(2), Some(TouchPhase::Move));
    assert_eq!(map_harmony_touch_type(1), Some(TouchPhase::Up));
    assert_eq!(map_harmony_touch_type(3), Some(TouchPhase::Cancel));
    assert_eq!(map_harmony_touch_type(99), None);

    assert_eq!(decode_touch_phase(0), Some(TouchPhase::Down));
    assert_eq!(decode_special_key(1), Some(Key::Enter));
    assert_eq!(decode_special_key(99), None);
}

struct KernelFfiCallbackState {
    wakes: AtomicUsize,
    releases: AtomicUsize,
}

#[allow(unsafe_code)]
extern "C" fn on_kernel_ffi_redraw(user_data: *mut c_void) {
    let state = unsafe { &*(user_data as *const KernelFfiCallbackState) };
    state.wakes.fetch_add(1, Ordering::SeqCst);
}

#[allow(unsafe_code)]
extern "C" fn release_kernel_ffi_state(user_data: *mut c_void) {
    let state = unsafe { Arc::from_raw(user_data as *const KernelFfiCallbackState) };
    state.releases.fetch_add(1, Ordering::SeqCst);
}

#[test]
#[allow(unsafe_code)]
fn ios_cffi_kernel_handle_wakeup_approvals_background_and_exact_release() {
    let cb_state = Arc::new(KernelFfiCallbackState {
        wakes: AtomicUsize::new(0),
        releases: AtomicUsize::new(0),
    });

    unsafe {
        let handle = ironside_app_create_todo_kernel();
        assert!(!handle.is_null());
        assert_eq!(ironside_app_state(handle), 1);
        assert_eq!(ironside_app_revision(handle), 0);

        assert_eq!(ironside_app_attach_headless(handle, 1170, 2532, 3.0), 0);
        assert_eq!(ironside_app_state(handle), 2);
        assert_eq!(ironside_app_render_frame(handle), 1);
        assert_eq!(ironside_app_render_frame(handle), 0);

        assert_eq!(
            ironside_app_set_redraw_callback(
                handle,
                Some(on_kernel_ffi_redraw),
                Arc::into_raw(Arc::clone(&cb_state)) as *mut c_void,
                Some(release_kernel_ffi_state),
            ),
            0
        );

        let kernel = (&*handle).kernel_handle().expect("attached kernel");
        let agent = Actor::agent("mobile-ffi-agent").with_session("ffi-e2e");

        kernel
            .dispatch(ActionRequest::new(
                agent.clone(),
                "todo.add",
                json!({ "title": "后台代理任务" }),
            ))
            .wait()
            .expect("agent todo.add");
        assert_eq!(cb_state.wakes.load(Ordering::SeqCst), 1);
        assert_eq!(ironside_app_sync_kernel(handle), 1);
        assert_eq!(ironside_app_revision(handle), 1);
        assert_eq!(ironside_app_render_frame(handle), 1);

        let pending = kernel
            .dispatch(
                ActionRequest::new(agent, "todo.delete", json!({ "id": 1 }))
                    .with_target(SemanticKey::new("todo/list/item:1").unwrap()),
            )
            .wait()
            .expect("agent delete queued for approval");
        let approval_id = match pending {
            DispatchOutcome::PendingApproval(record) => record.id.value(),
            other => panic!("expected PendingApproval, got {other:?}"),
        };
        assert_eq!(cb_state.wakes.load(Ordering::SeqCst), 2);
        assert_eq!(ironside_app_sync_if_dirty(handle), 1);
        assert_eq!(ironside_app_pending_approval_count(handle), 1);

        let raw_json = ironside_app_pending_approvals_json(handle);
        assert!(!raw_json.is_null());
        let parsed: Vec<Value> = serde_json::from_str(
            CStr::from_ptr(raw_json)
                .to_str()
                .expect("valid approvals UTF-8"),
        )
        .expect("valid approvals JSON");
        ironside_string_free(raw_json);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0]["id"].as_u64(), Some(approval_id));

        assert_eq!(
            ironside_app_decide_approval(handle, approval_id, 1, ptr::null(), 0),
            0
        );
        assert_eq!(ironside_app_pending_approval_count(handle), 0);
        assert_eq!(ironside_app_revision(handle), 2);
        assert_eq!(ironside_app_render_frame(handle), 1);

        // Acquire an EditLease via focus, then verify on_background releases it immediately.
        (&mut *handle).controller_mut().focus_next();
        assert_eq!(kernel.snapshot().wait().active_leases.len(), 1);
        assert_eq!(ironside_app_on_background(handle), 0);
        assert_eq!(ironside_app_state(handle), 3);
        assert!(kernel.snapshot().wait().active_leases.is_empty());

        assert_eq!(ironside_app_resume_headless(handle, 1170, 2532, 3.0), 0);
        assert_eq!(ironside_app_state(handle), 2);
        assert_eq!(ironside_app_render_frame(handle), 1);

        ironside_app_destroy(handle);
    }

    assert_eq!(cb_state.releases.load(Ordering::SeqCst), 1);
}

#[test]
fn ime_dto_truncates_long_text_with_window_start_and_composing_utf16_range() {
    use ironside_core::component::{BuildContext, Component, WidgetNode};
    use ironside_core::style::Style;
    use ironside_core::text::TextEditor;
    use ironside_reactivity::Signal;
    use ironside_widget::{TextInput, TextInputMode};

    struct LongInputPage {
        editor: Signal<TextEditor>,
    }

    impl Component for LongInputPage {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![WidgetNode::component(
                TextInput::new(self.editor.clone())
                    .mode(TextInputMode::MultiLine)
                    .width(360.0)
                    .height(240.0),
            )])
            .with_style(Style::empty().size(400.0, 300.0))
        }
    }

    let mut initial = TextEditor::new();
    // 320 ASCII + 1 surrogate-pair emoji (2 UTF-16 units) + 2 CJK chars before caret,
    // plus 40 ASCII chars after caret (total > 360 chars).
    let before = format!("{}😀你好", "a".repeat(320));
    let after = "z".repeat(40);
    initial.text = format!("{before}{after}");
    initial.cursor_position = before.len();
    let editor = Signal::new(initial);

    let mut ctrl = AppController::new();
    ctrl.start(LongInputPage { editor });
    ctrl.attach_headless_surface(800, 600, 2.0)
        .expect("attach headless");
    assert!(ctrl.focus_next().is_some());

    // Window of 256 chars before / 16 chars after truncates prefix cleanly.
    let dto = ctrl.ime_text_context_dto(256, 16).expect("truncated DTO");
    assert_eq!(dto.text_before.chars().count(), 256);
    assert_eq!(dto.text_after.chars().count(), 16);
    let full_before_utf16 = before.encode_utf16().count(); // 320 + 2 + 2 = 324
    assert_eq!(dto.cursor_utf16_offset, full_before_utf16);
    assert_eq!(
        dto.window_start_utf16,
        full_before_utf16 - dto.text_before.encode_utf16().count()
    );
    assert!(dto.window_start_utf16 > 0);
    let window_text = format!("{}{}", dto.text_before, dto.text_after);
    let window_utf16_len = window_text.encode_utf16().count();
    let local_cursor = dto
        .cursor_utf16_offset
        .saturating_sub(dto.window_start_utf16);
    assert_eq!(local_cursor, dto.text_before.encode_utf16().count());
    assert!(local_cursor <= window_utf16_len);
    assert_eq!(dto.composing_utf16_start, None);
    assert_eq!(dto.composing_utf16_end, None);

    // Active IME preedit with surrogate-pair emoji + CJK ("😀你好" = 4 UTF-16 code units).
    assert!(ctrl.on_ime_preedit("😀你好", Some((10, 10))));
    let comp_dto = ctrl.ime_text_context_dto(256, 256).expect("composing DTO");
    let preedit_utf16_len = "😀你好".encode_utf16().count(); // 2 + 1 + 1 = 4
    assert_eq!(comp_dto.composing_text.as_deref(), Some("😀你好"));
    assert_eq!(comp_dto.composing_utf16_start, Some(full_before_utf16));
    assert_eq!(
        comp_dto.composing_utf16_end,
        Some(full_before_utf16 + preedit_utf16_len)
    );
    assert_eq!(
        comp_dto.cursor_utf16_offset,
        full_before_utf16 + preedit_utf16_len
    );
    let comp_window = format!("{}{}", comp_dto.text_before, comp_dto.text_after);
    let comp_window_utf16: Vec<u16> = comp_window.encode_utf16().collect();
    let local_comp_start = comp_dto
        .composing_utf16_start
        .unwrap()
        .saturating_sub(comp_dto.window_start_utf16);
    let local_comp_end = comp_dto
        .composing_utf16_end
        .unwrap()
        .saturating_sub(comp_dto.window_start_utf16);
    assert!(local_comp_end <= comp_window_utf16.len());
    assert_eq!(
        String::from_utf16(&comp_window_utf16[local_comp_start..local_comp_end]).unwrap(),
        "😀你好"
    );

    // Verify JSON wire field names expected by iOS/Android/HarmonyOS shells.
    let json_val = serde_json::to_value(&comp_dto).expect("serialize DTO");
    assert_eq!(
        json_val["window_start_utf16"].as_u64(),
        Some(comp_dto.window_start_utf16 as u64)
    );
    assert_eq!(
        json_val["composing_utf16_start"].as_u64(),
        Some(full_before_utf16 as u64)
    );
    assert_eq!(
        json_val["composing_utf16_end"].as_u64(),
        Some((full_before_utf16 + preedit_utf16_len) as u64)
    );

    // Zero-width query still reports exact full-document offsets and composing range.
    let zero_dto = ctrl.ime_text_context_dto(0, 0).expect("zero-window DTO");
    assert!(zero_dto.text_before.is_empty());
    assert!(zero_dto.text_after.is_empty());
    assert_eq!(zero_dto.window_start_utf16, zero_dto.cursor_utf16_offset);
    assert_eq!(zero_dto.composing_utf16_start, Some(full_before_utf16));
    assert_eq!(
        zero_dto.composing_utf16_end,
        Some(full_before_utf16 + preedit_utf16_len)
    );
}
