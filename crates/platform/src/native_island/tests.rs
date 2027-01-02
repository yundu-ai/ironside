use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;

use super::{
    FallbackNativeViewHost, MockNativeViewHost, NativeCustomViewState, NativeHostCall,
    NativeIslandCapability, NativeIslandError, NativeIslandEvent, NativeIslandManager,
    NativeIslandUnsupportedReason, NativeTextInputState, NativeViewHost, NativeViewKind,
};

struct RecordingDestroyHost {
    destroyed: Rc<RefCell<Vec<WidgetId>>>,
}

impl NativeViewHost for RecordingDestroyHost {
    fn create_text_input(
        &mut self,
        _id: WidgetId,
        _frame: Rect<f32>,
        _value: &str,
        _placeholder: &str,
    ) {
    }

    fn update_frame(&mut self, _id: WidgetId, _frame: Rect<f32>) {}

    fn update_text(&mut self, _id: WidgetId, _value: &str) {}

    fn blur(&mut self, _id: WidgetId) {}

    fn destroy(&mut self, id: WidgetId) {
        self.destroyed.borrow_mut().push(id);
    }
}

#[test]
fn process_host_events_handles_focus_blur_and_deduplicated_text() {
    let mut manager = NativeIslandManager::new(MockNativeViewHost::new());
    let id = WidgetId::new(10);
    manager.sync(&[NativeTextInputState {
        id,
        frame: Rect::new(0.0, 0.0, 120.0, 32.0),
        value: "init".into(),
        placeholder: String::new(),
        visible: true,
    }]);
    manager.host_mut().clear_calls();

    manager
        .host_mut()
        .push_event(NativeIslandEvent::Focused { id });
    manager
        .host_mut()
        .push_event(NativeIslandEvent::TextChanged {
            id,
            value: "init".into(),
        });
    manager
        .host_mut()
        .push_event(NativeIslandEvent::TextChanged {
            id,
            value: "updated".into(),
        });
    let updates = manager.process_host_events();
    assert_eq!(updates, vec![(id, "updated".to_string())]);
    assert_eq!(manager.native_focused(), Some(id));
    assert!(!manager.should_route_keyboard_to_runtime());

    manager.sync(&[NativeTextInputState {
        id,
        frame: Rect::new(0.0, 0.0, 120.0, 32.0),
        value: "updated".into(),
        placeholder: String::new(),
        visible: true,
    }]);
    assert!(manager.host().calls().is_empty());

    manager
        .host_mut()
        .push_event(NativeIslandEvent::Blurred { id });
    assert!(manager.process_host_events().is_empty());
    assert!(manager.should_route_keyboard_to_runtime());
}

#[test]
fn destroy_all_and_drop_destroy_in_deterministic_widget_id_order() {
    let mut manager = NativeIslandManager::new(MockNativeViewHost::new());
    manager.sync(&[
        NativeTextInputState {
            id: WidgetId::new(30),
            frame: Rect::new(0.0, 0.0, 50.0, 20.0),
            value: String::new(),
            placeholder: String::new(),
            visible: true,
        },
        NativeTextInputState {
            id: WidgetId::new(5),
            frame: Rect::new(0.0, 30.0, 50.0, 20.0),
            value: String::new(),
            placeholder: String::new(),
            visible: true,
        },
    ]);
    manager.on_native_focus(WidgetId::new(30));
    manager.host_mut().clear_calls();

    manager.destroy_all();
    assert_eq!(manager.live_count(), 0);
    assert!(manager.should_route_keyboard_to_runtime());
    assert_eq!(
        manager.host().calls(),
        &[
            NativeHostCall::Destroy {
                id: WidgetId::new(5),
            },
            NativeHostCall::Destroy {
                id: WidgetId::new(30),
            },
        ]
    );

    // Drop fallback also cleans up any live islands deterministically.
    let destroyed = Rc::new(RefCell::new(Vec::new()));
    {
        let mut drop_manager = NativeIslandManager::new(RecordingDestroyHost {
            destroyed: Rc::clone(&destroyed),
        });
        drop_manager.sync(&[
            NativeTextInputState {
                id: WidgetId::new(9),
                frame: Rect::new(0.0, 0.0, 10.0, 10.0),
                value: String::new(),
                placeholder: String::new(),
                visible: true,
            },
            NativeTextInputState {
                id: WidgetId::new(2),
                frame: Rect::new(0.0, 10.0, 10.0, 10.0),
                value: String::new(),
                placeholder: String::new(),
                visible: true,
            },
        ]);
    }
    assert_eq!(
        *destroyed.borrow(),
        vec![WidgetId::new(2), WidgetId::new(9)]
    );
}

#[test]
fn fallback_host_reports_unsupported_and_never_claims_focus() {
    let host =
        FallbackNativeViewHost::new(NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed);
    let mut manager = NativeIslandManager::new(host);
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
        frame: Rect::new(10.0, 10.0, 200.0, 32.0),
        value: "hello".into(),
        placeholder: "hint".into(),
        visible: true,
    }]);
    assert!(manager.process_host_events().is_empty());
    assert!(manager.should_route_keyboard_to_runtime());
    manager.on_gpu_pointer_down(None);
    manager.destroy_all();
    assert!(manager.should_route_keyboard_to_runtime());
}

#[test]
fn error_display_and_viewport_forwarding() {
    let mut manager = NativeIslandManager::new(MockNativeViewHost::new());
    manager.update_viewport(Size::new(640.0, 480.0), 1.5);
    assert_eq!(
        manager.host().viewport_updates(),
        &[(Size::new(640.0, 480.0), 1.5)]
    );

    let err = NativeIslandError::UnsupportedOnWayland {
        detail: "no foreign child embed".into(),
    };
    assert!(err.to_string().contains("Wayland"));
    let err2 = NativeIslandError::PlatformCallFailed {
        op: "SetWindowSubclass",
        detail: "failed".into(),
    };
    assert!(err2.to_string().contains("SetWindowSubclass"));
}

#[test]
fn sync_custom_views_manages_lifecycle_overlays_kind_recreation_and_cleanup() {
    let mut manager = NativeIslandManager::new(MockNativeViewHost::new());
    let web_id = WidgetId::new(101);
    let map_id = WidgetId::new(102);

    let web = NativeCustomViewState::new(
        web_id,
        NativeViewKind::WebView {
            url: "https://ironside.rs".into(),
        },
        Rect::new(10.0, 10.0, 300.0, 200.0),
    );
    let map = NativeCustomViewState::new(
        map_id,
        NativeViewKind::MapView {
            lat: 37.7749,
            lon: -122.4194,
            zoom: 12.0,
        },
        Rect::new(320.0, 10.0, 200.0, 200.0),
    );

    manager
        .sync_custom_views(&[web.clone(), map.clone()], false, &[])
        .expect("create custom views");
    assert_eq!(manager.live_custom_count(), 2);
    assert!(manager.host().calls().iter().any(|c| matches!(
        c,
        NativeHostCall::CreateCustomView { id, visible: true, .. } if *id == web_id
    )));

    // Non-modal overlay intersects only `web`, hiding it while leaving `map` visible.
    manager.host_mut().clear_calls();
    manager
        .sync_custom_views(
            &[web.clone(), map.clone()],
            false,
            &[Rect::new(50.0, 50.0, 100.0, 80.0)],
        )
        .expect("sync intersecting non-modal overlay");
    assert_eq!(
        manager.host().calls(),
        &[NativeHostCall::UpdateCustomView {
            id: web_id,
            frame: web.frame,
            visible: false,
        }]
    );

    // Modal overlay hides all live custom views.
    manager.host_mut().clear_calls();
    manager
        .sync_custom_views(&[web.clone(), map.clone()], true, &[])
        .expect("sync modal overlay");
    assert_eq!(
        manager.host().calls(),
        &[NativeHostCall::UpdateCustomView {
            id: map_id,
            frame: map.frame,
            visible: false,
        }]
    );

    // Switching kind on the same WidgetId destroys and recreates the custom view.
    manager.host_mut().clear_calls();
    let video = NativeCustomViewState::new(
        web_id,
        NativeViewKind::VideoSurface {
            stream_id: "cam-0".into(),
        },
        web.frame,
    );
    manager
        .sync_custom_views(&[video], false, &[])
        .expect("recreate changed kind and remove map");
    assert_eq!(manager.live_custom_count(), 1);
    assert_eq!(
        manager.host().calls(),
        &[
            NativeHostCall::DestroyCustomView { id: map_id },
            NativeHostCall::DestroyCustomView { id: web_id },
            NativeHostCall::CreateCustomView {
                id: web_id,
                kind: NativeViewKind::VideoSurface {
                    stream_id: "cam-0".into(),
                },
                frame: web.frame,
                visible: true,
            },
        ]
    );

    // destroy_all tears down custom views too.
    manager.host_mut().clear_calls();
    manager.destroy_all();
    assert_eq!(manager.live_custom_count(), 0);
    assert_eq!(
        manager.host().calls(),
        &[NativeHostCall::DestroyCustomView { id: web_id }]
    );

    // Default trait implementation rejects unsupported custom views cleanly.
    let mut basic_host = RecordingDestroyHost {
        destroyed: Rc::new(RefCell::new(Vec::new())),
    };
    assert!(
        basic_host
            .create_custom_view(&NativeCustomViewState::new(
                WidgetId::new(1),
                NativeViewKind::Custom {
                    view_type: "gl-canvas".into(),
                },
                Rect::new(0.0, 0.0, 100.0, 100.0),
            ))
            .is_err()
    );
}

#[test]
fn capability_declares_custom_views_support_accurately() {
    let full = NativeIslandCapability::full_native();
    assert!(full.supported);
    assert!(full.native_ime);
    assert!(full.custom_views);

    let x11 = NativeIslandCapability::x11_child_window();
    assert!(x11.supported);
    assert!(!x11.native_ime);
    assert!(x11.custom_views);

    let wayland = NativeIslandCapability::unsupported(
        NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed,
    );
    assert!(!wayland.supported);
    assert!(!wayland.custom_views);
}

#[test]
fn custom_view_focus_exclusivity_blurs_before_overlay_hide_and_on_gpu_click() {
    let mut manager = NativeIslandManager::new(MockNativeViewHost::new());
    let custom_id = WidgetId::new(201);
    let view = NativeCustomViewState::new(
        custom_id,
        NativeViewKind::Custom {
            view_type: "native-video".into(),
        },
        Rect::new(20.0, 20.0, 240.0, 140.0),
    );

    manager
        .sync_custom_views(std::slice::from_ref(&view), false, &[])
        .expect("create custom view");
    manager.host_mut().clear_calls();

    // Custom view can claim native focus and shield Rust runtime keyboard routing.
    manager.on_native_focus(custom_id);
    assert_eq!(manager.native_focused(), Some(custom_id));
    assert!(!manager.should_route_keyboard_to_runtime());

    // Opening modal overlay must blur focused custom view before hiding it.
    manager
        .sync_custom_views(std::slice::from_ref(&view), true, &[])
        .expect("hide under modal overlay");
    assert_eq!(manager.native_focused(), None);
    assert!(manager.should_route_keyboard_to_runtime());
    assert_eq!(
        manager.host().calls(),
        &[
            NativeHostCall::Blur { id: custom_id },
            NativeHostCall::UpdateCustomView {
                id: custom_id,
                frame: view.frame,
                visible: false,
            },
        ]
    );

    // Closing modal overlay restores visibility cleanly.
    manager.host_mut().clear_calls();
    manager
        .sync_custom_views(std::slice::from_ref(&view), false, &[])
        .expect("restore after modal overlay");
    assert_eq!(
        manager.host().calls(),
        &[NativeHostCall::UpdateCustomView {
            id: custom_id,
            frame: view.frame,
            visible: true,
        }]
    );

    // GPU click outside focused custom view blurs it and returns keyboard routing to runtime.
    manager.host_mut().clear_calls();
    manager.on_native_focus(custom_id);
    manager.on_gpu_pointer_down(Some(WidgetId::new(999)));
    assert_eq!(manager.native_focused(), None);
    assert!(manager.should_route_keyboard_to_runtime());
    assert_eq!(
        manager.host().calls(),
        &[NativeHostCall::Blur { id: custom_id }]
    );

    // Removing focused custom view clears focus cleanly.
    manager.host_mut().clear_calls();
    manager.on_native_focus(custom_id);
    manager
        .sync_custom_views(&[], false, &[])
        .expect("destroy custom view");
    assert_eq!(manager.native_focused(), None);
    assert!(manager.should_route_keyboard_to_runtime());
    assert_eq!(
        manager.host().calls(),
        &[NativeHostCall::DestroyCustomView { id: custom_id }]
    );
}
