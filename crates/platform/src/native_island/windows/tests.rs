use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;

use super::super::{
    NativeCustomViewState, NativeIslandCapability, NativeIslandEvent, NativeViewHost,
    NativeViewKind,
};
use super::{
    FakeWin32Backend, FakeWin32Op, Win32HostCore, decode_utf16_slice, encode_utf16_null,
    logical_to_win32_rect,
};

#[test]
fn logical_to_win32_rect_handles_hidpi_fractional_and_invalid_inputs() {
    assert_eq!(
        logical_to_win32_rect(Rect::new(10.0, 20.0, 100.0, 32.0), 1.5),
        (15, 30, 150, 48)
    );
    assert_eq!(
        logical_to_win32_rect(Rect::new(10.4, 20.6, -5.0, 12.2), 2.0),
        (21, 41, 0, 24)
    );
    assert_eq!(
        logical_to_win32_rect(Rect::new(10.0, 20.0, 50.0, 30.0), 0.0),
        (10, 20, 50, 30)
    );
    assert_eq!(
        logical_to_win32_rect(Rect::new(f32::NAN, f32::INFINITY, f32::NAN, 16.0), f32::NAN),
        (0, 0, 0, 16)
    );
}

#[test]
fn utf16_codec_roundtrips_cjk_surrogates_embedded_nul_and_invalid_surrogates() {
    let encoded = encode_utf16_null("你好\0🦀Win32");
    assert_eq!(*encoded.last().unwrap(), 0);
    assert!(!encoded[..encoded.len() - 1].contains(&0));
    assert_eq!(decode_utf16_slice(&encoded), "你好🦀Win32");

    // Truncates at first NUL terminator.
    assert_eq!(decode_utf16_slice(&[b'A' as u16, 0, b'B' as u16]), "A");

    // Lone surrogate decodes lossily without panicking.
    let decoded = decode_utf16_slice(&[0xD800, b'!' as u16, 0]);
    assert_eq!(decoded, "\u{FFFD}!");
}

#[test]
fn scale_factor_change_reflows_all_live_edits_even_when_logical_rect_is_unchanged() {
    let backend = FakeWin32Backend::new();
    let state = backend.state();
    let mut core = Win32HostCore::new(backend, 1.0).unwrap();
    assert!(state.borrow().clip_children_enabled);
    assert_eq!(state.borrow().subclass_install_count, 1);

    let id1 = WidgetId::new(1);
    let id2 = WidgetId::new(2);
    core.create_text_input(id1, Rect::new(10.0, 20.0, 100.0, 30.0), "a", "hint");
    core.create_text_input(id2, Rect::new(20.0, 60.0, 120.0, 30.0), "b", "hint");

    core.update_viewport(Size::new(640.0, 360.0), 1.5);
    assert_eq!(state.borrow().edits[&1].rect, (15, 30, 150, 45));
    assert_eq!(state.borrow().edits[&2].rect, (30, 90, 180, 45));

    core.set_scale_factor(2.0);
    assert_eq!(state.borrow().edits[&1].rect, (20, 40, 200, 60));
    assert_eq!(state.borrow().edits[&2].rect, (40, 120, 240, 60));
}

#[test]
fn set_window_text_suppresses_synchronous_en_change_echo_while_user_edits_emit() {
    let backend = FakeWin32Backend::new();
    let state = backend.state();
    let mut core = Win32HostCore::new(backend.clone(), 1.0).unwrap();
    let id = WidgetId::new(7);

    core.create_text_input(id, Rect::new(0.0, 0.0, 160.0, 32.0), "初始", "输入");
    assert!(core.drain_events().is_empty());
    assert_eq!(state.borrow().suppressed_echo_count, 1);

    // Rust-side update must suppress synchronous EN_CHANGE echo.
    core.update_text(id, "Rust 回写🦀");
    assert!(core.drain_events().is_empty());
    assert_eq!(state.borrow().suppressed_echo_count, 2);

    // Native user edit emits TextChanged once, then duplicate is deduplicated.
    backend.simulate_user_text(1, "微软拼音🦀");
    assert_eq!(
        core.drain_events(),
        vec![NativeIslandEvent::TextChanged {
            id,
            value: "微软拼音🦀".to_string(),
        }]
    );
    backend.simulate_user_text(1, "微软拼音🦀");
    assert!(core.drain_events().is_empty());
}

#[test]
fn focus_and_blur_return_keyboard_focus_to_parent_window() {
    let backend = FakeWin32Backend::new();
    let state = backend.state();
    let mut core = Win32HostCore::new(backend.clone(), 1.0).unwrap();
    assert_eq!(core.capability(), NativeIslandCapability::full_native());

    let id = WidgetId::new(3);
    core.create_text_input(id, Rect::new(0.0, 0.0, 120.0, 28.0), "", "");
    backend.simulate_focus(1);
    assert_eq!(core.drain_events(), vec![NativeIslandEvent::Focused { id }]);

    core.blur(id);
    assert_eq!(state.borrow().focused_handle, None);
    assert_eq!(state.borrow().parent_focus_calls, 1);

    backend.simulate_blur(1);
    assert_eq!(core.drain_events(), vec![NativeIslandEvent::Blurred { id }]);
}

#[test]
fn normal_drop_blurs_destroys_children_removes_subclass_and_reclaims_ref_once() {
    let backend = FakeWin32Backend::new();
    let state = backend.state();
    {
        let mut core = Win32HostCore::new(backend.clone(), 1.0).unwrap();
        core.create_text_input(WidgetId::new(20), Rect::new(0.0, 0.0, 80.0, 24.0), "", "");
        core.create_text_input(WidgetId::new(5), Rect::new(0.0, 30.0, 80.0, 24.0), "", "");
        backend.simulate_focus(1);
        let _ = core.drain_events();
        state.borrow_mut().ops.clear();
    }

    let s = state.borrow();
    assert!(s.edits.is_empty());
    assert!(!s.subclass_installed);
    assert_eq!(s.subclass_remove_count, 1);
    assert_eq!(s.ref_data_allocated, 1);
    assert_eq!(s.ref_data_reclaimed, 1);
    // Deterministic WidgetId order: WidgetId(5) has handle 2, WidgetId(20) has handle 1.
    assert_eq!(
        s.ops,
        vec![
            FakeWin32Op::FocusParent,
            FakeWin32Op::DestroyEdit(2),
            FakeWin32Op::DestroyEdit(1),
            FakeWin32Op::RemoveSubclass,
            FakeWin32Op::ReclaimRefData,
        ]
    );
}

#[test]
fn parent_ncdestroy_before_drop_avoids_double_destroy_and_double_reclaim() {
    let backend = FakeWin32Backend::new();
    let state = backend.state();
    {
        let mut core = Win32HostCore::new(backend.clone(), 1.0).unwrap();
        core.create_text_input(WidgetId::new(1), Rect::new(0.0, 0.0, 80.0, 24.0), "", "");
        backend.simulate_focus(1);
        let _ = core.drain_events();
        state.borrow_mut().ops.clear();

        // Simulate OS closing the parent HWND before the Rust host drops.
        backend.simulate_parent_ncdestroy();
    }

    let s = state.borrow();
    assert!(!s.parent_alive);
    assert!(s.edits.is_empty());
    assert!(!s.subclass_installed);
    assert_eq!(s.subclass_remove_count, 1);
    assert_eq!(s.ref_data_allocated, 1);
    assert_eq!(s.ref_data_reclaimed, 1);
    assert_eq!(
        s.ops,
        vec![FakeWin32Op::RemoveSubclass, FakeWin32Op::ReclaimRefData]
    );
}

#[test]
fn win32_custom_view_lifecycle_hidpi_visibility_blur_and_dual_teardown() {
    let backend = FakeWin32Backend::new();
    let state = backend.state();
    {
        let mut core = Win32HostCore::new(backend.clone(), 1.0).unwrap();
        assert!(core.capability().custom_views);

        let id = WidgetId::new(40);
        let spec = NativeCustomViewState::new(
            id,
            NativeViewKind::VideoSurface {
                stream_id: "cam-win".into(),
            },
            Rect::new(10.0, 20.0, 160.0, 90.0),
        );
        core.create_custom_view(&spec)
            .expect("win32 custom container creation succeeds");
        assert_eq!(core.custom_view_count(), 1);
        let handle = core
            .custom_view_handle(id)
            .expect("custom container handle recorded");
        assert_eq!(state.borrow().custom_views[&handle].rect, (10, 20, 160, 90));
        assert!(state.borrow().custom_views[&handle].visible);

        // HiDPI scale factor change reflows custom container physical rect.
        core.update_viewport(Size::new(800.0, 600.0), 1.5);
        assert_eq!(
            state.borrow().custom_views[&handle].rect,
            (15, 30, 240, 135)
        );

        // Generic update_frame, focus, blur, and set_visible apply to custom views.
        core.update_frame(id, Rect::new(20.0, 40.0, 200.0, 100.0));
        assert_eq!(
            state.borrow().custom_views[&handle].rect,
            (30, 60, 300, 150)
        );

        backend.simulate_focus(handle);
        assert_eq!(core.drain_events(), vec![NativeIslandEvent::Focused { id }]);
        core.set_visible(id, false);
        assert!(!state.borrow().custom_views[&handle].visible);
        assert_eq!(state.borrow().parent_focus_calls, 1);

        core.update_custom_view(id, Rect::new(24.0, 44.0, 210.0, 110.0), true);
        assert!(state.borrow().custom_views[&handle].visible);
        assert_eq!(
            state.borrow().custom_views[&handle].rect,
            (36, 66, 315, 165)
        );

        backend.simulate_focus(handle);
        let _ = core.drain_events();
        core.blur(id);
        assert_eq!(state.borrow().parent_focus_calls, 2);

        // Generic destroy() also tears down custom view cleanly.
        core.destroy(id);
        assert_eq!(core.custom_view_count(), 0);
        assert!(state.borrow().custom_views.is_empty());

        // Recreate to verify Drop cleans up custom containers deterministically.
        core.create_custom_view(&spec)
            .expect("recreate win32 custom container");
        let h2 = core.custom_view_handle(id).unwrap();
        backend.simulate_focus(h2);
        let _ = core.drain_events();
        state.borrow_mut().ops.clear();
    }

    let s = state.borrow();
    assert!(s.custom_views.is_empty());
    assert!(!s.subclass_installed);
    assert_eq!(s.ref_data_reclaimed, 1);
    assert!(s.ops.contains(&FakeWin32Op::FocusParent));
    assert!(s.ops.contains(&FakeWin32Op::DestroyEdit(2)));

    // Path B: Parent WM_NCDESTROY before Drop leaves zero double-destroy on custom containers.
    let backend2 = FakeWin32Backend::new();
    let state2 = backend2.state();
    {
        let mut core2 = Win32HostCore::new(backend2.clone(), 1.0).unwrap();
        core2
            .create_custom_view(&NativeCustomViewState::new(
                WidgetId::new(41),
                NativeViewKind::Custom {
                    view_type: "dx-surface".into(),
                },
                Rect::new(0.0, 0.0, 100.0, 80.0),
            ))
            .unwrap();
        state2.borrow_mut().ops.clear();
        backend2.simulate_parent_ncdestroy();
    }
    let s2 = state2.borrow();
    assert!(s2.custom_views.is_empty());
    assert_eq!(
        s2.ops,
        vec![FakeWin32Op::RemoveSubclass, FakeWin32Op::ReclaimRefData]
    );
}
