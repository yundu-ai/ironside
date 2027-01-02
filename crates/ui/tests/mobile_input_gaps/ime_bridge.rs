use std::ffi::CStr;

use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_ui::app_controller::AppController;
use ironside_ui::mobile_bridge::{
    IronsideAppHandle, ironside_app_attach_headless, ironside_app_backspace,
    ironside_app_create_todo_kernel, ironside_app_destroy,
    ironside_app_dispatch_native_control_event_json, ironside_app_ime_text_context_json,
    ironside_app_on_background, ironside_app_text_input, ironside_string_free,
};

use super::ScrollAndInputPage;

#[test]
fn ime_bridge_replaces_middle_cjk_with_caret_at_end_syncs_select_all_and_guards_stale_sequences() {
    let editor = Signal::new(TextEditor::with_text("甲乙丙"));
    assert_eq!(editor.get().cursor_position, "甲乙丙".len());

    let mut ctrl = AppController::new();
    ctrl.start(ScrollAndInputPage { editor });
    ctrl.attach_headless_surface(640, 800, 2.0)
        .expect("attach headless");
    assert!(ctrl.focus_next().is_some());
    let _ = ctrl.render_frame();

    let handle = IronsideAppHandle::from_controller(ctrl);
    #[allow(unsafe_code)]
    unsafe {
        let fetch_ime_ctx = |h: *const IronsideAppHandle| -> serde_json::Value {
            let raw = ironside_app_ime_text_context_json(h, 64, 64);
            assert!(!raw.is_null(), "focused input must export IME context JSON");
            let text = CStr::from_ptr(raw).to_str().unwrap().to_string();
            ironside_string_free(raw);
            serde_json::from_str(&text).unwrap()
        };
        let dispatch_cmd = |h: *mut IronsideAppHandle, payload: &str| -> i32 {
            ironside_app_dispatch_native_control_event_json(h, payload.as_ptr(), payload.len())
        };

        // 1. Exported IME context carries mount_instance_id and real glyph geometry for "甲乙丙".
        let ctx = fetch_ime_ctx(handle);
        let mount_id = ctx["mount_instance_id"].as_u64().unwrap();
        assert!(mount_id >= 1);
        assert_eq!(ctx["cursor_utf16_offset"].as_u64(), Some(3));
        let glyphs = ctx["glyph_rects"].as_array().expect("glyph_rects array");
        assert_eq!(glyphs.len(), 3);
        assert_eq!(glyphs[0]["utf16_start"].as_u64(), Some(0));
        assert_eq!(glyphs[0]["utf16_end"].as_u64(), Some(1));
        assert_eq!(glyphs[1]["utf16_start"].as_u64(), Some(1));
        assert_eq!(glyphs[1]["utf16_end"].as_u64(), Some(2));
        assert_eq!(glyphs[2]["utf16_start"].as_u64(), Some(2));
        assert_eq!(glyphs[2]["utf16_end"].as_u64(), Some(3));
        let x0 = glyphs[0]["x"].as_f64().unwrap();
        let x1 = glyphs[1]["x"].as_f64().unwrap();
        let x2 = glyphs[2]["x"].as_f64().unwrap();
        assert!(
            x0 < x1 && x1 < x2,
            "glyph X positions must strictly increase: {x0}, {x1}, {x2}"
        );

        // 2. While caret sits at the end of "甲乙丙", replace UTF-16 range [1, 2) ("乙") with "中".
        let replace_cmd = format!(
            r#"{{"event":"ime_replace_range","start_utf16":1,"end_utf16":2,"text":"中","mount_instance_id":{mount_id},"event_sequence":1}}"#
        );
        assert_eq!(dispatch_cmd(handle, &replace_cmd), 1);
        assert_eq!(
            editor.get().text,
            "甲中丙",
            "replacing middle CJK character with caret at end must preserve both surrounding chars"
        );
        assert_eq!(editor.get().cursor_position, "甲中".len());
        assert!(!editor.get().has_selection());

        // 3. Replaying stale event_sequence (1 <= 1) is rejected without clobbering "甲中丙".
        let stale_seq_cmd = format!(
            r#"{{"event":"ime_replace_range","start_utf16":0,"end_utf16":3,"text":"污染","mount_instance_id":{mount_id},"event_sequence":1}}"#
        );
        assert_eq!(dispatch_cmd(handle, &stale_seq_cmd), 0);
        assert_eq!(editor.get().text, "甲中丙");

        // 4. Trigger selectAll -> core TextEditor selection spans entire string; next insert replaces all.
        let select_all_cmd = format!(
            r#"{{"event":"ime_select_all","mount_instance_id":{mount_id},"event_sequence":2}}"#
        );
        assert_eq!(dispatch_cmd(handle, &select_all_cmd), 1);
        assert_eq!(editor.get().selection_range(), (0, "甲中丙".len()));
        assert_eq!(editor.get().selected_text(), Some("甲中丙"));
        let ctx_sel = fetch_ime_ctx(handle);
        assert_eq!(ctx_sel["selection_utf16_start"].as_u64(), Some(0));
        assert_eq!(ctx_sel["selection_utf16_end"].as_u64(), Some(3));
        assert_eq!(ctx_sel["selected_text"].as_str(), Some("甲中丙"));

        let replacement = "全选替换";
        assert_eq!(
            ironside_app_text_input(handle, replacement.as_ptr(), replacement.len()),
            1
        );
        assert_eq!(editor.get().text, "全选替换");

        // 5. selectAll followed by backspace deletes the entire string.
        let select_all_2 = format!(
            r#"{{"event":"ime_select_all","mount_instance_id":{mount_id},"event_sequence":3}}"#
        );
        assert_eq!(dispatch_cmd(handle, &select_all_2), 1);
        assert_eq!(ironside_app_backspace(handle), 1);
        assert_eq!(editor.get().text, "");

        // 6. Explicit selection range sync updates core TextEditor selection bidirectionally.
        let seed = "甲乙丙";
        assert_eq!(
            ironside_app_text_input(handle, seed.as_ptr(), seed.len()),
            1
        );
        let set_sel_cmd = format!(
            r#"{{"event":"ime_set_selection","start_utf16":0,"end_utf16":1,"mount_instance_id":{mount_id},"event_sequence":4}}"#
        );
        assert_eq!(dispatch_cmd(handle, &set_sel_cmd), 1);
        assert_eq!(editor.get().selected_text(), Some("甲"));

        // 7. Backgrounding invalidates active IME mount_instance_id so late callbacks are dropped.
        assert_eq!(ironside_app_on_background(handle), 0);
        let late_bg_cmd = format!(
            r#"{{"event":"ime_replace_range","start_utf16":0,"end_utf16":3,"text":"后台污染","mount_instance_id":{mount_id},"event_sequence":99}}"#
        );
        assert_eq!(dispatch_cmd(handle, &late_bg_cmd), 0);
        assert_eq!(editor.get().text, "甲乙丙");

        ironside_app_destroy(handle);
    }
}

#[test]
fn semantic_text_input_supports_ime_range_replace_and_select_all_via_cffi() {
    #[allow(unsafe_code)]
    unsafe {
        let handle = ironside_app_create_todo_kernel();
        assert!(!handle.is_null());
        assert_eq!(ironside_app_attach_headless(handle, 400, 640, 1.0), 0);
        assert!((&mut *handle).controller_mut().focus_next().is_some());

        let seed = "甲乙丙";
        assert_eq!(
            ironside_app_text_input(handle, seed.as_ptr(), seed.len()),
            1
        );

        let raw = ironside_app_ime_text_context_json(handle, 64, 64);
        assert!(!raw.is_null());
        let ctx: serde_json::Value =
            serde_json::from_str(CStr::from_ptr(raw).to_str().unwrap()).unwrap();
        ironside_string_free(raw);
        let mount_id = ctx["mount_instance_id"].as_u64().unwrap();

        let replace_cmd = format!(
            r#"{{"event":"ime_replace_range","start_utf16":1,"end_utf16":2,"text":"中","mount_instance_id":{mount_id},"event_sequence":1}}"#
        );
        assert_eq!(
            ironside_app_dispatch_native_control_event_json(
                handle,
                replace_cmd.as_ptr(),
                replace_cmd.len()
            ),
            1
        );

        let raw_after = ironside_app_ime_text_context_json(handle, 64, 64);
        assert!(!raw_after.is_null());
        let ctx_after: serde_json::Value =
            serde_json::from_str(CStr::from_ptr(raw_after).to_str().unwrap()).unwrap();
        ironside_string_free(raw_after);
        let full_after = format!(
            "{}{}",
            ctx_after["text_before"].as_str().unwrap(),
            ctx_after["text_after"].as_str().unwrap()
        );
        assert_eq!(full_after, "甲中丙");

        let select_all = format!(
            r#"{{"event":"ime_select_all","mount_instance_id":{mount_id},"event_sequence":2}}"#
        );
        assert_eq!(
            ironside_app_dispatch_native_control_event_json(
                handle,
                select_all.as_ptr(),
                select_all.len()
            ),
            1
        );
        assert_eq!(ironside_app_backspace(handle), 1);

        let raw_empty = ironside_app_ime_text_context_json(handle, 64, 64);
        assert!(!raw_empty.is_null());
        let ctx_empty: serde_json::Value =
            serde_json::from_str(CStr::from_ptr(raw_empty).to_str().unwrap()).unwrap();
        ironside_string_free(raw_empty);
        assert_eq!(ctx_empty["text_before"].as_str(), Some(""));
        assert_eq!(ctx_empty["text_after"].as_str(), Some(""));

        ironside_app_destroy(handle);
    }
}
