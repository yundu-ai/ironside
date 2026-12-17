use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;

use super::{
    FallbackNativeViewHost, MockNativeViewHost, NativeHostCall, NativeIslandCapability,
    NativeIslandError, NativeIslandEvent, NativeIslandManager, NativeIslandUnsupportedReason,
    NativeTextInputState, NativeViewHost,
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
