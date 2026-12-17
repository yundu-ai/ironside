use std::num::NonZeroU32;
use std::ptr::NonNull;

use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;
use raw_window_handle::{RawWindowHandle, WaylandWindowHandle, XcbWindowHandle, XlibWindowHandle};

use super::super::{
    NativeIslandCapability, NativeIslandError, NativeIslandEvent, NativeIslandManager,
    NativeIslandUnsupportedReason, NativeTextInputState, NativeViewHost,
};
use super::{
    FakeX11Backend, FakeX11Op, LinuxDisplayServer, WaylandFallbackHost, X11HostCore, X11KeyInput,
    detect_display_server, extract_x11_parent_window, logical_to_x11_rect, map_keysym_to_input,
};

#[test]
fn logical_to_x11_rect_scales_and_clamps_extent_to_at_least_one() {
    assert_eq!(
        logical_to_x11_rect(Rect::new(10.0, 20.0, 200.0, 36.0), 1.5),
        (15, 30, 300, 54)
    );
    assert_eq!(
        logical_to_x11_rect(Rect::new(-5.0, 0.0, 0.0, -10.0), 2.0),
        (-10, 0, 1, 1)
    );
    assert_eq!(
        logical_to_x11_rect(Rect::new(f32::NAN, f32::INFINITY, f32::NAN, 0.0), 0.0),
        (0, 0, 1, 1)
    );
}

#[test]
fn keysym_mapping_handles_ascii_navigation_and_unicode_keysyms() {
    assert_eq!(map_keysym_to_input(0xff08), Some(X11KeyInput::Backspace));
    assert_eq!(map_keysym_to_input(0xffff), Some(X11KeyInput::Delete));
    assert_eq!(map_keysym_to_input(0xff51), Some(X11KeyInput::Left));
    assert_eq!(map_keysym_to_input(0xff53), Some(X11KeyInput::Right));
    assert_eq!(map_keysym_to_input(0xff50), Some(X11KeyInput::Home));
    assert_eq!(map_keysym_to_input(0xff57), Some(X11KeyInput::End));
    assert_eq!(
        map_keysym_to_input(u32::from(b'A')),
        Some(X11KeyInput::Text("A".into()))
    );
    // Unicode keysym for '中' (U+4E2D) => 0x0100_4E2D.
    assert_eq!(
        map_keysym_to_input(0x0100_4e2d),
        Some(X11KeyInput::Text("中".into()))
    );
    assert_eq!(map_keysym_to_input(0x0000), None);
}

#[test]
fn display_server_detection_and_wayland_strict_error() {
    let xlib = RawWindowHandle::Xlib(XlibWindowHandle::new(42));
    assert_eq!(detect_display_server(xlib), Ok(LinuxDisplayServer::X11));
    assert_eq!(extract_x11_parent_window(xlib), Ok(42));

    let xcb = RawWindowHandle::Xcb(XcbWindowHandle::new(NonZeroU32::new(77).unwrap()));
    assert_eq!(detect_display_server(xcb), Ok(LinuxDisplayServer::X11));
    assert_eq!(extract_x11_parent_window(xcb), Ok(77));

    let wayland = RawWindowHandle::Wayland(WaylandWindowHandle::new(NonNull::dangling()));
    assert_eq!(
        detect_display_server(wayland),
        Ok(LinuxDisplayServer::Wayland)
    );
    assert!(matches!(
        extract_x11_parent_window(wayland),
        Err(NativeIslandError::UnsupportedOnWayland { .. })
    ));
}

#[test]
fn x11_host_core_handles_utf8_editing_scale_reflow_and_focus_exclusivity() {
    let backend = FakeX11Backend::new();
    let state = backend.state();
    let mut core = X11HostCore::new(backend.clone(), 1.0);
    assert_eq!(
        core.capability(),
        NativeIslandCapability::x11_child_window()
    );
    assert!(!core.capability().native_ime);

    let id = WidgetId::new(1);
    core.create_text_input(id, Rect::new(8.0, 12.0, 0.0, 0.0), "a", "hint");
    assert_eq!(state.borrow().windows[&100].rect, (8, 12, 1, 1));

    core.update_frame(id, Rect::new(8.0, 12.0, 100.0, 30.0));
    core.update_viewport(Size::new(640.0, 360.0), 2.0);
    assert_eq!(state.borrow().windows[&100].rect, (16, 24, 200, 60));

    backend.simulate_button_press(100);
    assert_eq!(core.drain_events(), vec![NativeIslandEvent::Focused { id }]);
    assert_eq!(state.borrow().focused_window, Some(100));

    backend.simulate_key_press(100, X11KeyInput::Text("中文".into()));
    backend.simulate_key_press(100, X11KeyInput::Left);
    backend.simulate_key_press(100, X11KeyInput::Backspace);
    backend.simulate_key_press(100, X11KeyInput::Home);
    backend.simulate_key_press(100, X11KeyInput::Delete);
    backend.simulate_key_press(100, X11KeyInput::End);
    backend.simulate_key_press(100, X11KeyInput::Text("!".into()));

    let events = core.drain_events();
    assert_eq!(
        events,
        vec![
            NativeIslandEvent::TextChanged {
                id,
                value: "a中文".into(),
            },
            NativeIslandEvent::TextChanged {
                id,
                value: "a文".into(),
            },
            NativeIslandEvent::TextChanged {
                id,
                value: "文".into(),
            },
            NativeIslandEvent::TextChanged {
                id,
                value: "文!".into(),
            },
        ]
    );

    // Rust-side update redraws without emitting echo events.
    core.update_text(id, "reset");
    assert!(core.drain_events().is_empty());
    assert_eq!(state.borrow().windows[&100].drawn_text, "reset");

    core.blur(id);
    assert_eq!(state.borrow().focused_window, None);
    assert_eq!(state.borrow().parent_focus_calls, 1);
}

#[test]
fn x11_drop_and_destroy_notify_leave_zero_orphan_windows() {
    // Normal Drop path: blurs parent, destroys windows in WidgetId order, and flushes.
    let backend = FakeX11Backend::new();
    let state = backend.state();
    {
        let mut core = X11HostCore::new(backend.clone(), 1.0);
        core.create_text_input(WidgetId::new(10), Rect::new(0.0, 0.0, 80.0, 24.0), "", "");
        core.create_text_input(WidgetId::new(2), Rect::new(0.0, 30.0, 80.0, 24.0), "", "");
        backend.simulate_button_press(100);
        let _ = core.drain_events();
        state.borrow_mut().ops.clear();
    }
    {
        let s = state.borrow();
        assert!(s.windows.is_empty());
        assert_eq!(
            s.ops,
            vec![
                FakeX11Op::FocusParent,
                FakeX11Op::DestroyWindow(101),
                FakeX11Op::DestroyWindow(100),
                FakeX11Op::Flush,
            ]
        );
    }

    // DestroyNotify / ParentDestroyed before Drop: must not issue duplicate destroys.
    let backend2 = FakeX11Backend::new();
    let state2 = backend2.state();
    {
        let mut core = X11HostCore::new(backend2.clone(), 1.0);
        core.create_text_input(WidgetId::new(1), Rect::new(0.0, 0.0, 80.0, 24.0), "", "");
        backend2.simulate_button_press(100);
        let _ = core.drain_events();
        state2.borrow_mut().ops.clear();
        backend2.simulate_destroy_notify(100);
        assert_eq!(
            core.drain_events(),
            vec![NativeIslandEvent::Blurred {
                id: WidgetId::new(1),
            }]
        );
        backend2.simulate_parent_destroyed();
    }
    assert!(state2.borrow().windows.is_empty());
    assert!(state2.borrow().ops.is_empty());
}

#[test]
fn wayland_fallback_host_never_claims_focus_and_is_idempotent() {
    let mut manager = NativeIslandManager::new(WaylandFallbackHost::new());
    assert_eq!(
        manager.capability(),
        NativeIslandCapability::unsupported(
            NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed
        )
    );
    let id = WidgetId::new(1);
    manager.update_viewport(Size::new(800.0, 600.0), 2.0);
    manager.sync(&[NativeTextInputState {
        id,
        frame: Rect::new(0.0, 0.0, 120.0, 32.0),
        value: "wayland".into(),
        placeholder: String::new(),
        visible: true,
    }]);
    assert!(manager.process_host_events().is_empty());
    assert!(manager.should_route_keyboard_to_runtime());
    manager.on_gpu_pointer_down(None);
    manager.destroy_all();
    assert!(manager.should_route_keyboard_to_runtime());
}
