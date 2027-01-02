use ironside_core::geometry::{Rect, Size};
use ironside_core::native_control::{
    DatePickerMode, KeyboardKind, NativeControlDescriptor, NativeControlEvent, NativeControlKind,
    NativeSelectOption, ReturnKeyKind,
};
use ironside_core::types::WidgetId;

use super::super::super::{
    NativeControlState, NativeIslandError, NativeIslandManager, NativeViewHost,
};
use super::super::{
    FakeX11Backend, FakeX11Op, WaylandFallbackHost, X11HostCore, X11KeyInput, map_keysym_to_input,
};

fn all_six_linux_controls() -> Vec<NativeControlState> {
    vec![
        NativeControlState::new(
            WidgetId::new(1),
            Rect::new(10.0, 10.0, 220.0, 32.0),
            NativeControlDescriptor::new(NativeControlKind::TextInput {
                value: "init".into(),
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
                value: 20.0,
                min: 0.0,
                max: 50.0,
                step: 5.0,
                precision: 0,
                disabled: false,
            }),
        ),
        NativeControlState::new(
            WidgetId::new(3),
            Rect::new(10.0, 90.0, 260.0, 90.0),
            NativeControlDescriptor::new(NativeControlKind::TextArea {
                value: "Line 1".into(),
                placeholder: "Notes".into(),
                max_lines: Some(3),
                disabled: false,
            }),
        ),
        NativeControlState::new(
            WidgetId::new(4),
            Rect::new(10.0, 190.0, 180.0, 32.0),
            NativeControlDescriptor::new(NativeControlKind::DatePicker {
                year: 2026,
                month: 12,
                day: 31,
                mode: DatePickerMode::Date,
                disabled: false,
            }),
        ),
        NativeControlState::new(
            WidgetId::new(5),
            Rect::new(10.0, 230.0, 180.0, 32.0),
            NativeControlDescriptor::new(NativeControlKind::Select {
                options: vec![
                    NativeSelectOption::new("x11", "X11"),
                    NativeSelectOption::new("wl", "Wayland"),
                ],
                selected_value: "x11".into(),
                placeholder: "Session".into(),
                disabled: false,
            }),
        ),
        NativeControlState::new(
            WidgetId::new(6),
            Rect::new(10.0, 270.0, 140.0, 28.0),
            NativeControlDescriptor::new(NativeControlKind::Switch {
                checked: false,
                label: "Dark mode".into(),
                disabled: false,
            }),
        ),
    ]
}

#[test]
fn x11_all_six_controls_sync_interact_and_suppress_echo_with_sync_revision() {
    assert_eq!(map_keysym_to_input(0xff52), Some(X11KeyInput::Up));
    assert_eq!(map_keysym_to_input(0xff54), Some(X11KeyInput::Down));
    assert_eq!(map_keysym_to_input(0xff0d), Some(X11KeyInput::Return));

    let backend = FakeX11Backend::new();
    let state = backend.state();
    let core = X11HostCore::new(backend.clone(), 1.5);
    let mut mgr = NativeIslandManager::new(core);
    let mut desired = all_six_linux_controls();

    // 1. Mount all 6 X11 child windows.
    mgr.sync_controls(&desired, false, &[])
        .expect("mount all 6");
    assert_eq!(mgr.live_control_count(), 6);
    assert_eq!(mgr.host().control_count(), 6);
    assert!(mgr.process_control_events().is_empty());

    let w_text = mgr.host().control_window(WidgetId::new(1)).unwrap();
    let w_num = mgr.host().control_window(WidgetId::new(2)).unwrap();
    let w_area = mgr.host().control_window(WidgetId::new(3)).unwrap();
    let w_date = mgr.host().control_window(WidgetId::new(4)).unwrap();
    let w_sel = mgr.host().control_window(WidgetId::new(5)).unwrap();
    let w_sw = mgr.host().control_window(WidgetId::new(6)).unwrap();

    {
        let s = state.borrow();
        assert_eq!(s.windows[&w_text].rect, (15, 15, 330, 48));
        assert_eq!(s.windows[&w_date].drawn_text, "2026-12-31");
        assert_eq!(s.windows[&w_sel].drawn_text, "X11 [v]");
        assert_eq!(s.windows[&w_sw].drawn_text, "[OFF] Dark mode");
    }

    // 2. Drive user input across all 6 controls.
    backend.simulate_button_press(w_text);
    backend.simulate_key_press(w_text, X11KeyInput::Text("!".into()));
    backend.simulate_key_press(w_text, X11KeyInput::Return);
    backend.simulate_key_press(w_num, X11KeyInput::Up); // 20 -> 25
    backend.simulate_key_press(w_area, X11KeyInput::Return);
    backend.simulate_key_press(w_area, X11KeyInput::Text("Line 2".into()));
    backend.simulate_key_press(w_date, X11KeyInput::Up); // 2026-12-31 -> 2027-01-01
    backend.simulate_button_press(w_sel); // cycles X11 -> Wayland
    backend.simulate_button_press(w_sw); // toggles false -> true

    let events = mgr.process_control_events();
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::TextChanged { widget_id, value, revision }
            if *widget_id == WidgetId::new(1) && value == "init!" && *revision >= 2
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::Submitted { widget_id, value }
            if *widget_id == WidgetId::new(1) && value == "init!"
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::NumberChanged { widget_id, value, .. }
            if *widget_id == WidgetId::new(2) && (*value - 25.0).abs() < 1e-6
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::TextChanged { widget_id, value, .. }
            if *widget_id == WidgetId::new(3) && value == "Line 1\nLine 2"
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::DateChanged { widget_id, year: 2027, month: 1, day: 1, .. }
            if *widget_id == WidgetId::new(4)
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::SelectionChanged { widget_id, value, .. }
            if *widget_id == WidgetId::new(5) && value == "wl"
    )));
    assert!(events.iter().any(|e| matches!(
        e,
        NativeControlEvent::SwitchToggled { widget_id, checked: true, .. }
            if *widget_id == WidgetId::new(6)
    )));

    // 3. Mirroring back user state issues ZERO X11 ops (echo suppression).
    if let NativeControlKind::TextInput { value, .. } = &mut desired[0].descriptor.kind {
        *value = "init!".into();
    }
    if let NativeControlKind::NumberInput { value, .. } = &mut desired[1].descriptor.kind {
        *value = 25.0;
    }
    if let NativeControlKind::TextArea { value, .. } = &mut desired[2].descriptor.kind {
        *value = "Line 1\nLine 2".into();
    }
    if let NativeControlKind::DatePicker {
        year, month, day, ..
    } = &mut desired[3].descriptor.kind
    {
        (*year, *month, *day) = (2027, 1, 1);
    }
    if let NativeControlKind::Select { selected_value, .. } = &mut desired[4].descriptor.kind {
        *selected_value = "wl".into();
    }
    if let NativeControlKind::Switch { checked, .. } = &mut desired[5].descriptor.kind {
        *checked = true;
    }
    state.borrow_mut().ops.clear();
    mgr.sync_controls(&desired, false, &[])
        .expect("echo suppressed");
    assert!(state.borrow().ops.is_empty());

    // 4. Stale sync_revision direct upsert must not overwrite newer user state.
    let mut stale = desired[0].clone();
    stale.descriptor.sync_revision = 1;
    if let NativeControlKind::TextInput { value, .. } = &mut stale.descriptor.kind {
        *value = "stale".into();
    }
    mgr.host_mut()
        .upsert_native_control(&stale)
        .expect("stale upsert ignored");
    assert_eq!(state.borrow().windows[&w_text].drawn_text, "init!");
}

#[test]
fn x11_controls_handle_password_masking_overlay_occlusion_reflow_and_cleanup() {
    let backend = FakeX11Backend::new();
    let state = backend.state();
    {
        let core = X11HostCore::new(backend.clone(), 1.0);
        let mut mgr = NativeIslandManager::new(core);
        let mut desired = all_six_linux_controls();
        if let NativeControlKind::TextInput {
            keyboard, value, ..
        } = &mut desired[0].descriptor.kind
        {
            *keyboard = KeyboardKind::Password;
            *value = "secret".into();
        }
        mgr.sync_controls(&desired, false, &[]).expect("mount");
        let w_pw = mgr.host().control_window(WidgetId::new(1)).unwrap();
        assert_eq!(state.borrow().windows[&w_pw].drawn_text, "******");

        // HiDPI scale reflow updates all X11 child windows.
        mgr.update_viewport(Size::new(800.0, 600.0), 2.0);
        assert_eq!(state.borrow().windows[&w_pw].rect, (20, 20, 440, 64));

        // Focus then hide under intersecting overlay -> blurs parent and unmaps window.
        backend.simulate_button_press(w_pw);
        let _ = mgr.process_control_events();
        assert_eq!(mgr.native_focused(), Some(WidgetId::new(1)));
        mgr.sync_controls(&desired, false, &[Rect::new(0.0, 0.0, 300.0, 45.0)])
            .expect("occlude");
        assert_eq!(mgr.native_focused(), None);
        assert!(!state.borrow().windows[&w_pw].visible);
        assert!(state.borrow().parent_focus_calls >= 1);

        // Restore visibility on overlay dismiss.
        mgr.sync_controls(&desired, false, &[]).expect("restore");
        assert!(state.borrow().windows[&w_pw].visible);

        // Unmount destroys all 6 X11 windows cleanly.
        mgr.sync_controls(&[], false, &[]).expect("unmount");
        assert_eq!(mgr.host().control_count(), 0);
        assert!(state.borrow().windows.is_empty());

        // Remount one control to verify Drop cleanup destroys it cleanly.
        mgr.sync_controls(&desired[..1], false, &[])
            .expect("remount");
        state.borrow_mut().ops.clear();
    }
    assert!(state.borrow().windows.is_empty());
    assert!(
        state
            .borrow()
            .ops
            .iter()
            .any(|op| matches!(op, FakeX11Op::DestroyWindow(_)))
    );

    // ParentDestroyed before Drop leaves zero duplicate destroy calls.
    let backend2 = FakeX11Backend::new();
    let state2 = backend2.state();
    {
        let mut core2 = X11HostCore::new(backend2.clone(), 1.0);
        for spec in all_six_linux_controls() {
            core2.upsert_native_control(&spec).unwrap();
        }
        state2.borrow_mut().ops.clear();
        backend2.simulate_parent_destroyed();
    }
    assert!(state2.borrow().windows.is_empty());
    assert!(state2.borrow().ops.is_empty());
}

#[test]
fn wayland_fallback_host_returns_explicit_observable_degradation_for_native_controls() {
    let mut mgr = NativeIslandManager::new(WaylandFallbackHost::new());
    let desired = all_six_linux_controls();
    let err = mgr.sync_controls(&desired, false, &[]);
    assert!(matches!(
        err,
        Err(NativeIslandError::UnsupportedOnWayland { ref detail })
            if detail.contains("text_input")
    ));
    assert_eq!(mgr.live_control_count(), 0);
    assert!(mgr.process_control_events().is_empty());
    assert!(mgr.should_route_keyboard_to_runtime());
}
