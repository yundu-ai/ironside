use std::ffi::CStr;
use std::ptr;
use std::time::Duration;

use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode};
use ironside_reactivity::Signal;
use ironside_ui::app_controller::SafeAreaInsets;
use ironside_ui::flagship::{DaypulseApp, DaypulseTab};
use ironside_ui::mobile_bridge::{
    IronsideAppHandle, ironside_app_destroy, ironside_app_dispatch_native_control_event_json,
    ironside_app_export_native_controls_json, ironside_app_on_memory_warning,
    ironside_app_preferred_status_bar_style, ironside_app_set_dynamic_type_scale,
    ironside_app_set_reduce_motion, ironside_app_sync_if_dirty, ironside_string_free,
};
use ironside_widget::SimpleDate;

use super::{AllSixForm, export_controls_json, make_editor, mount_headless};

#[test]
fn daypulse_shelf_layout_native_session_form_and_layer_b_cffi_roundtrip() {
    let app = DaypulseApp::new();
    let state_sig = app.state_signal();
    let mut ctrl = mount_headless(app, 1179, 2556, 3.0);
    ctrl.set_safe_area_insets(SafeAreaInsets::new(59.0, 0.0, 34.0, 0.0));

    // Verify My shelf Coverflow side cards stay locked & In this collection rows span full width.
    state_sig.update(|s| s.switch_tab(DaypulseTab::MyShelf));
    let _ = ctrl.sync_if_dirty();
    let _ = ctrl.render_frame();
    {
        let app_ref = ctrl.app().unwrap();
        let tree = app_ref.runtime().widget_tree().unwrap();
        let layout = app_ref.layout();
        let (mut locked_cards, mut wide_rows) = (0usize, 0usize);
        let mut stack = vec![tree.root_id()];
        while let Some(id) = stack.pop() {
            let Some(w) = tree.get(id) else { continue };
            if let Some(s) = w.style() {
                if s.flex_shrink == Some(0.0)
                    && s.min_width.is_some_and(|mw| mw >= 150.0)
                    && let Some(g) = layout.geometry(id)
                {
                    assert!(g.rect.width + 0.5 >= s.min_width.unwrap());
                    locked_cards += 1;
                }
                if s.width_percent == Some(100.0)
                    && matches!(
                        s.layout,
                        Some(LayoutMode::Flex(FlexLayout {
                            direction: FlexDirection::Row,
                            main_align: FlexAlign::SpaceBetween,
                            ..
                        }))
                    )
                    && w.children().len() == 2
                    && let (Some(rg), Some(lg), Some(rrg)) = (
                        layout.geometry(id),
                        layout.geometry(w.children()[0]),
                        layout.geometry(w.children()[1]),
                    )
                    && rg.rect.width > 300.0
                    && rrg.rect.x > lg.rect.x + 120.0
                {
                    wide_rows += 1;
                }
            }
            stack.extend_from_slice(w.children());
        }
        assert!(locked_cards >= 3 && wide_rows >= 1);
    }

    // Open New session sheet and exercise all 6 ADR-0041 Layer B C-FFI symbols end-to-end.
    state_sig.update(|s| {
        s.switch_tab(DaypulseTab::Today);
        s.toggle_log_sheet();
        for _ in 0..8 {
            s.step_animations(100);
        }
    });
    let _ = ctrl.advance_time(Duration::from_millis(16));
    let _ = ctrl.render_frame();
    let sessions_before = state_sig.get().sessions.len();

    let handle = IronsideAppHandle::from_controller(ctrl);
    #[allow(unsafe_code)]
    unsafe {
        assert!(ironside_app_export_native_controls_json(ptr::null()).is_null());
        assert_eq!(
            ironside_app_dispatch_native_control_event_json(ptr::null_mut(), ptr::null(), 0),
            -1
        );
        assert_eq!(
            ironside_app_set_dynamic_type_scale(ptr::null_mut(), 1.2),
            -1
        );
        assert_eq!(ironside_app_set_dynamic_type_scale(handle, f32::NAN), -1);
        assert_eq!(ironside_app_set_reduce_motion(ptr::null_mut(), 1), -1);
        assert_eq!(ironside_app_on_memory_warning(ptr::null_mut()), -1);
        assert_eq!(ironside_app_preferred_status_bar_style(ptr::null()), -1);
        let bad: [u8; 2] = [0xff, 0xfe];
        assert_eq!(
            ironside_app_dispatch_native_control_event_json(handle, bad.as_ptr(), 2),
            -1
        );

        let raw = ironside_app_export_native_controls_json(handle);
        assert!(!raw.is_null());
        let parsed: Vec<serde_json::Value> =
            serde_json::from_str(CStr::from_ptr(raw).to_str().unwrap()).unwrap();
        ironside_string_free(raw);
        assert_eq!(parsed.len(), 4);
        let id_of = |k: &str| {
            parsed
                .iter()
                .find(|v| v["descriptor"]["kind"]["kind"].as_str() == Some(k))
                .unwrap()["id"]
                .as_u64()
                .unwrap()
        };
        let (tid, nid, did, sid) = (
            id_of("text_input"),
            id_of("number_input"),
            id_of("date_picker"),
            id_of("switch"),
        );
        for payload in [
            format!(
                r#"{{"event":"text_changed","widget_id":{tid},"value":"Vinyl Spin","revision":1}}"#
            ),
            format!(r#"{{"event":"number_changed","widget_id":{nid},"value":45.0,"revision":1}}"#),
            format!(
                r#"{{"event":"date_changed","widget_id":{did},"year":2026,"month":12,"day":26,"revision":1}}"#
            ),
            format!(
                r#"{{"event":"switch_toggled","widget_id":{sid},"checked":false,"revision":1}}"#
            ),
            format!(r#"{{"event":"submitted","widget_id":{tid},"value":"Vinyl Spin"}}"#),
        ] {
            assert_eq!(
                ironside_app_dispatch_native_control_event_json(
                    handle,
                    payload.as_ptr(),
                    payload.len()
                ),
                1
            );
        }
        assert_eq!(ironside_app_set_dynamic_type_scale(handle, 1.35), 1);
        assert_eq!(ironside_app_set_reduce_motion(handle, 1), 1);
        assert_eq!(ironside_app_on_memory_warning(handle), 1);
        assert!(matches!(
            ironside_app_preferred_status_bar_style(handle),
            1 | 2
        ));
        ironside_app_destroy(handle);
    }

    assert_eq!(state_sig.get().sessions.len(), sessions_before + 1);
    assert_eq!(state_sig.get().sessions[0].title, "Vinyl Spin");
    assert_eq!(state_sig.get().sessions[0].duration_min, 45);
}

#[test]
fn first_open_form_and_immediate_edit_export_fresh_native_control_snapshots_after_dirty_sync() {
    // 1. Daypulse first-open sheet + immediate host edits without an intervening `render_frame()`.
    let app = DaypulseApp::new();
    let state_sig = app.state_signal();
    let mut ctrl = mount_headless(app, 1179, 2556, 3.0);
    ctrl.set_safe_area_insets(SafeAreaInsets::new(59.0, 0.0, 34.0, 0.0));
    let _ = ctrl.render_frame();

    let handle = IronsideAppHandle::from_controller(ctrl);
    #[allow(unsafe_code)]
    unsafe {
        assert_eq!(ironside_app_sync_if_dirty(handle), 0);
        assert!(export_controls_json(handle).is_empty());

        // First open of the New Session form (dirty signal mutation, no render_frame yet).
        state_sig.update(|s| {
            s.switch_tab(DaypulseTab::Today);
            s.toggle_log_sheet();
            for _ in 0..8 {
                s.step_animations(100);
            }
        });

        // Without dirty sync, the exported snapshot is still stale/empty.
        assert!(export_controls_json(handle).is_empty());

        // Following the generated N-API order (`sync_if_dirty` -> `export_native_controls_json`)
        // immediately surfaces all 4 `.native()` form controls with valid layout rects.
        assert_eq!(ironside_app_sync_if_dirty(handle), 1);
        let opened = export_controls_json(handle);
        assert_eq!(opened.len(), 4);
        assert!(opened.iter().all(|c| {
            c["visible"].as_bool() == Some(true)
                && c["width"].as_f64().unwrap_or(0.0) > 0.0
                && c["height"].as_f64().unwrap_or(0.0) > 0.0
        }));

        let id_of = |items: &[serde_json::Value], kind: &str| {
            items
                .iter()
                .find(|v| v["descriptor"]["kind"]["kind"].as_str() == Some(kind))
                .unwrap_or_else(|| panic!("missing native control kind `{kind}`"))["id"]
                .as_u64()
                .unwrap()
        };
        let (tid, nid, did, sid) = (
            id_of(&opened, "text_input"),
            id_of(&opened, "number_input"),
            id_of(&opened, "date_picker"),
            id_of(&opened, "switch"),
        );

        // Immediately edit controls via C-FFI and read back snapshots without `render_frame()`.
        for payload in [
            format!(
                r#"{{"event":"text_changed","widget_id":{tid},"value":"Morning Pages","revision":1}}"#
            ),
            format!(r#"{{"event":"number_changed","widget_id":{nid},"value":55.0,"revision":1}}"#),
            format!(
                r#"{{"event":"date_changed","widget_id":{did},"year":2026,"month":12,"day":30,"revision":1}}"#
            ),
            format!(
                r#"{{"event":"switch_toggled","widget_id":{sid},"checked":false,"revision":1}}"#
            ),
        ] {
            assert_eq!(
                ironside_app_dispatch_native_control_event_json(
                    handle,
                    payload.as_ptr(),
                    payload.len()
                ),
                1
            );
        }

        let _ = ironside_app_sync_if_dirty(handle);
        let after_edit = export_controls_json(handle);
        assert_eq!(after_edit.len(), 4);
        let find_kind = |kind: &str| {
            &after_edit
                .iter()
                .find(|v| v["descriptor"]["kind"]["kind"].as_str() == Some(kind))
                .unwrap()["descriptor"]["kind"]
        };
        assert_eq!(
            find_kind("text_input")["value"].as_str(),
            Some("Morning Pages")
        );
        assert!((find_kind("number_input")["value"].as_f64().unwrap() - 55.0).abs() < 1e-6);
        assert_eq!(find_kind("date_picker")["year"].as_i64(), Some(2026));
        assert_eq!(find_kind("date_picker")["month"].as_u64(), Some(12));
        assert_eq!(find_kind("date_picker")["day"].as_u64(), Some(30));
        assert_eq!(find_kind("switch")["checked"].as_bool(), Some(false));

        ironside_app_destroy(handle);
    }

    // 2. External/Agent Signal mutation after mount -> immediate `sync_if_dirty` + export reflects
    //    updated values without calling `render_frame()`.
    let email = make_editor("before@ironside.dev");
    let amount = Signal::new(20.0);
    let remind = Signal::new(true);
    let form_ctrl = mount_headless(
        AllSixForm {
            use_native: true,
            email,
            submitted: Signal::new(String::new()),
            password: make_editor("pw"),
            amount,
            notes: make_editor("notes"),
            date: Signal::new(SimpleDate::new(2026, 12, 25)),
            category: Signal::new("reading".to_string()),
            remind,
        },
        400,
        600,
        1.0,
    );
    let form_handle = IronsideAppHandle::from_controller(form_ctrl);
    #[allow(unsafe_code)]
    unsafe {
        let before = export_controls_json(form_handle);
        assert_eq!(
            before[0]["descriptor"]["kind"]["value"].as_str(),
            Some("before@ironside.dev")
        );

        email.update(|ed| {
            ed.text = "after@ironside.dev".to_string();
            ed.cursor_position = ed.text.len();
        });
        amount.set(125.0);
        remind.set(false);

        // Before `sync_if_dirty`, the exported snapshot still reflects pre-mutation values.
        let stale = export_controls_json(form_handle);
        assert_eq!(
            stale[0]["descriptor"]["kind"]["value"].as_str(),
            Some("before@ironside.dev")
        );

        assert_eq!(ironside_app_sync_if_dirty(form_handle), 1);
        let updated = export_controls_json(form_handle);
        assert_eq!(
            updated[0]["descriptor"]["kind"]["value"].as_str(),
            Some("after@ironside.dev")
        );
        let updated_num = updated
            .iter()
            .find(|v| v["descriptor"]["kind"]["kind"].as_str() == Some("number_input"))
            .unwrap();
        assert!(
            (updated_num["descriptor"]["kind"]["value"].as_f64().unwrap() - 125.0).abs() < 1e-6
        );
        let updated_switch = updated
            .iter()
            .find(|v| v["descriptor"]["kind"]["kind"].as_str() == Some("switch"))
            .unwrap();
        assert_eq!(
            updated_switch["descriptor"]["kind"]["checked"].as_bool(),
            Some(false)
        );

        ironside_app_destroy(form_handle);
    }
}
