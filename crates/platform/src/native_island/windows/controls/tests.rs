use ironside_core::geometry::{Rect, Size};
use ironside_core::native_control::{
    DatePickerMode, KeyboardKind, NativeControlDescriptor, NativeControlEvent, NativeControlKind,
    NativeSelectOption, ReturnKeyKind,
};
use ironside_core::types::WidgetId;

use super::super::super::{NativeControlState, NativeIslandManager, NativeViewHost};
use super::super::{
    FakeWin32Backend, FakeWin32Op, Win32ControlClass, Win32HostCore, decode_utf16_slice,
};

fn all_six_win32_controls() -> Vec<NativeControlState> {
    vec![
        NativeControlState::new(
            WidgetId::new(1),
            Rect::new(10.0, 10.0, 220.0, 32.0),
            NativeControlDescriptor::new(NativeControlKind::TextInput {
                value: "hello".into(),
                placeholder: "Email".into(),
                keyboard: KeyboardKind::Email,
                return_key: ReturnKeyKind::Done,
                disabled: false,
            }),
        ),
        NativeControlState::new(
            WidgetId::new(2),
            Rect::new(10.0, 50.0, 140.0, 32.0),
            NativeControlDescriptor::new(NativeControlKind::NumberInput {
                value: 25.0,
                min: 0.0,
                max: 100.0,
                step: 5.0,
                precision: 1,
                disabled: false,
            }),
        ),
        NativeControlState::new(
            WidgetId::new(3),
            Rect::new(10.0, 90.0, 260.0, 96.0),
            NativeControlDescriptor::new(NativeControlKind::TextArea {
                value: "Line 1\nLine 2".into(),
                placeholder: "Notes...".into(),
                max_lines: Some(6),
                disabled: false,
            }),
        ),
        NativeControlState::new(
            WidgetId::new(4),
            Rect::new(10.0, 196.0, 180.0, 32.0),
            NativeControlDescriptor::new(NativeControlKind::DatePicker {
                year: 2026,
                month: 12,
                day: 29,
                mode: DatePickerMode::Date,
                disabled: false,
            }),
        ),
        NativeControlState::new(
            WidgetId::new(5),
            Rect::new(10.0, 236.0, 180.0, 32.0),
            NativeControlDescriptor::new(NativeControlKind::Select {
                options: vec![
                    NativeSelectOption::new("rust", "Rust"),
                    NativeSelectOption::new("zig", "Zig"),
                ],
                selected_value: "rust".into(),
                placeholder: "Lang".into(),
                disabled: false,
            }),
        ),
        NativeControlState::new(
            WidgetId::new(6),
            Rect::new(10.0, 276.0, 120.0, 28.0),
            NativeControlDescriptor::new(NativeControlKind::Switch {
                checked: true,
                label: "Enable telemetry".into(),
                disabled: false,
            }),
        ),
    ]
}

#[test]
fn win32_all_six_controls_create_sync_emit_wm_events_and_suppress_echo() {
    let backend = FakeWin32Backend::new();
    let state = backend.state();
    let core = Win32HostCore::new(backend.clone(), 1.5).expect("create win32 host");
    let mut mgr = NativeIslandManager::new(core);
    let mut desired = all_six_win32_controls();

    // 1. Mount all 6 controls with HiDPI 1.5x scaling and zero echoed events.
    mgr.sync_controls(&desired, false, &[])
        .expect("mount all 6");
    assert_eq!(mgr.live_control_count(), 6);
    assert_eq!(mgr.host().control_count(), 6);
    assert!(mgr.process_control_events().is_empty());

    let h_text = mgr.host().control_handle(WidgetId::new(1)).unwrap();
    let h_num = mgr.host().control_handle(WidgetId::new(2)).unwrap();
    let h_area = mgr.host().control_handle(WidgetId::new(3)).unwrap();
    let h_date = mgr.host().control_handle(WidgetId::new(4)).unwrap();
    let h_sel = mgr.host().control_handle(WidgetId::new(5)).unwrap();
    let h_sw = mgr.host().control_handle(WidgetId::new(6)).unwrap();

    {
        let s = state.borrow();
        assert_eq!(
            s.controls[&h_text].class,
            Win32ControlClass::SingleLineEdit { password: false }
        );
        assert_eq!(s.controls[&h_text].rect, (15, 15, 330, 48));
        assert_eq!(decode_utf16_slice(&s.controls[&h_num].text_utf16), "25.0");
        assert_eq!(s.controls[&h_area].class, Win32ControlClass::MultiLineEdit);
        assert_eq!(
            s.controls[&h_date].class,
            Win32ControlClass::DateTimePicker {
                mode: DatePickerMode::Date
            }
        );
        assert_eq!(s.controls[&h_date].date_ymd, Some((2026, 12, 29)));
        assert_eq!(s.controls[&h_sel].class, Win32ControlClass::ComboBox);
        assert_eq!(s.controls[&h_sel].combo_selected, Some(0));
        assert_eq!(s.controls[&h_sw].class, Win32ControlClass::CheckBox);
        assert!(s.controls[&h_sw].checked);
        assert!(s.suppressed_echo_count >= 6);
    }

    // 2. Simulate real Win32 WM_COMMAND & WM_NOTIFY inbound user events across all 6 classes.
    backend.simulate_focus(h_text);
    backend.simulate_user_text(h_text, "win32@ironside.dev");
    backend.simulate_user_text(h_num, "150.0"); // clamped to max=100.0
    backend.simulate_user_text(h_area, "Updated notes");
    backend.simulate_date_change(h_date, 2027, 1, 15);
    backend.simulate_combo_select(h_sel, 1);
    backend.simulate_checkbox_toggle(h_sw, false);

    let events = mgr.process_control_events();
    assert_eq!(mgr.native_focused(), Some(WidgetId::new(1)));
    assert!(!mgr.should_route_keyboard_to_runtime());
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::TextChanged { widget_id, value, revision }
            if *widget_id == WidgetId::new(1) && value == "win32@ironside.dev" && *revision >= 2
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::NumberChanged { widget_id, value, .. }
            if *widget_id == WidgetId::new(2) && (*value - 100.0).abs() < 1e-6
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::TextChanged { widget_id, value, .. }
            if *widget_id == WidgetId::new(3) && value == "Updated notes"
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::DateChanged { widget_id, year: 2027, month: 1, day: 15, .. }
            if *widget_id == WidgetId::new(4)
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::SelectionChanged { widget_id, value, .. }
            if *widget_id == WidgetId::new(5) && value == "zig"
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::SwitchToggled { widget_id, checked: false, .. }
            if *widget_id == WidgetId::new(6)
    )));

    // 3. Echo suppression: syncing mirrored values back issues zero Win32 write ops.
    if let NativeControlKind::TextInput { value, .. } = &mut desired[0].descriptor.kind {
        *value = "win32@ironside.dev".into();
    }
    if let NativeControlKind::NumberInput { value, .. } = &mut desired[1].descriptor.kind {
        *value = 100.0;
    }
    if let NativeControlKind::TextArea { value, .. } = &mut desired[2].descriptor.kind {
        *value = "Updated notes".into();
    }
    if let NativeControlKind::DatePicker {
        year, month, day, ..
    } = &mut desired[3].descriptor.kind
    {
        (*year, *month, *day) = (2027, 1, 15);
    }
    if let NativeControlKind::Select { selected_value, .. } = &mut desired[4].descriptor.kind {
        *selected_value = "zig".into();
    }
    if let NativeControlKind::Switch { checked, .. } = &mut desired[5].descriptor.kind {
        *checked = false;
    }
    state.borrow_mut().ops.clear();
    mgr.sync_controls(&desired, false, &[])
        .expect("echo-suppressed noop sync");
    assert!(
        state.borrow().ops.is_empty(),
        "echo from native Win32 input must not issue redundant Win32 writes"
    );

    // 4. Stale sync_revision direct upsert must NOT clobber newer user text.
    let mut stale = desired[0].clone();
    stale.descriptor.sync_revision = 1;
    if let NativeControlKind::TextInput { value, .. } = &mut stale.descriptor.kind {
        *value = "stale-value".into();
    }
    mgr.host_mut()
        .upsert_native_control(&stale)
        .expect("stale upsert ignored");
    assert_eq!(
        decode_utf16_slice(&state.borrow().controls[&h_text].text_utf16),
        "win32@ironside.dev"
    );
}

#[test]
fn win32_controls_handle_password_recreation_dpi_reflow_overlay_occlusion_and_teardown() {
    let backend = FakeWin32Backend::new();
    let state = backend.state();
    {
        let core = Win32HostCore::new(backend.clone(), 1.0).expect("host");
        let mut mgr = NativeIslandManager::new(core);
        let mut desired = all_six_win32_controls();
        mgr.sync_controls(&desired, false, &[]).expect("mount");

        // Switching TextInput to Password recreates child HWND with ES_PASSWORD class.
        let old_handle = mgr.host().control_handle(WidgetId::new(1)).unwrap();
        if let NativeControlKind::TextInput { keyboard, .. } = &mut desired[0].descriptor.kind {
            *keyboard = KeyboardKind::Password;
        }
        mgr.sync_controls(&desired, false, &[])
            .expect("switch to password");
        let new_handle = mgr.host().control_handle(WidgetId::new(1)).unwrap();
        assert_ne!(old_handle, new_handle);
        assert_eq!(
            state.borrow().controls[&new_handle].class,
            Win32ControlClass::SingleLineEdit { password: true }
        );

        // HiDPI viewport change reflows all 6 controls.
        mgr.update_viewport(Size::new(800.0, 600.0), 2.0);
        assert_eq!(state.borrow().controls[&new_handle].rect, (20, 20, 440, 64));

        // Focus control, then open intersecting overlay -> blurs back to parent and hides HWND.
        backend.simulate_focus(new_handle);
        let _ = mgr.process_control_events();
        assert_eq!(mgr.native_focused(), Some(WidgetId::new(1)));

        let popover = [Rect::new(0.0, 0.0, 250.0, 45.0)];
        mgr.sync_controls(&desired, false, &popover)
            .expect("occlude");
        assert_eq!(mgr.native_focused(), None);
        assert!(!state.borrow().controls[&new_handle].visible);
        assert!(state.borrow().parent_focus_calls >= 1);

        // Dismiss overlay -> restores visibility cleanly.
        mgr.sync_controls(&desired, false, &[]).expect("restore");
        assert!(state.borrow().controls[&new_handle].visible);

        // Unmounting removes all 6 HWNDs cleanly.
        mgr.sync_controls(&[], false, &[]).expect("unmount");
        assert_eq!(mgr.host().control_count(), 0);
        assert!(state.borrow().controls.is_empty());
    }

    // Parent WM_NCDESTROY before Drop leaves zero double-destroy.
    let backend2 = FakeWin32Backend::new();
    let state2 = backend2.state();
    {
        let mut core2 = Win32HostCore::new(backend2.clone(), 1.0).expect("host2");
        for spec in all_six_win32_controls() {
            core2.upsert_native_control(&spec).unwrap();
        }
        state2.borrow_mut().ops.clear();
        backend2.simulate_parent_ncdestroy();
    }
    assert!(state2.borrow().controls.is_empty());
    assert_eq!(
        state2.borrow().ops,
        vec![FakeWin32Op::RemoveSubclass, FakeWin32Op::ReclaimRefData]
    );
}
