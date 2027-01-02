use std::path::PathBuf;

use crate::types::WidgetId;

use super::{
    DragEvent, DragEventKind, DragPayload, DropPayload, DroppedFile, Event, ExternalDropEvent,
    ExternalDropKind, FocusEvent, ImeEvent, ImeEventKind, Key, KeyboardEvent, Modifiers,
    PointerButton, PointerEvent, PointerEventKind, PointerType, ScrollDelta, WheelEvent,
    WindowEvent,
};

#[test]
fn pointer_event_carries_full_lifecycle_fields_and_down_helper() {
    let id = WidgetId::new(7);
    let down = PointerEvent::down(id, (12.5, 24.0), PointerButton::Left);
    assert_eq!(down.widget_id, id);
    assert_eq!(down.position, (12.5, 24.0));
    assert_eq!(down.button, PointerButton::Left);
    assert_eq!(down.kind, PointerEventKind::Down);
    assert_eq!(down.pointer_type, PointerType::Mouse);
    assert_eq!(down.pointer_id, 0);
    assert_eq!(down.click_count, 1);
    assert_eq!(down.modifiers, Modifiers::default());

    let double_tap = PointerEvent {
        widget_id: id,
        position: (1.0, 2.0),
        local_position: Some((0.5, 1.0)),
        button: PointerButton::Left,
        kind: PointerEventKind::Down,
        pointer_type: PointerType::Touch,
        pointer_id: 42,
        click_count: 2,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    };
    assert_eq!(double_tap.local_position(), (0.5, 1.0));
    assert_eq!(down.local_position(), (12.5, 24.0));
    assert_eq!(double_tap.pointer_type, PointerType::Touch);
    assert_eq!(double_tap.pointer_id, 42);
    assert_eq!(double_tap.click_count, 2);
    assert!(double_tap.modifiers.shift);
}

#[test]
fn target_widget_id_covers_all_widget_scoped_and_window_events() {
    let id = WidgetId::new(11);

    let pointer = Event::Pointer(PointerEvent::down(id, (0.0, 0.0), PointerButton::Left));
    let keyboard = Event::Keyboard(KeyboardEvent {
        widget_id: id,
        key: Key::Delete,
        modifiers: Modifiers::default(),
    });
    let focus = Event::Focus(FocusEvent {
        widget_id: id,
        focused: true,
    });
    let wheel = Event::Wheel(WheelEvent {
        widget_id: id,
        delta: ScrollDelta::Lines(0.0, -3.0),
        position: (10.0, 20.0),
        modifiers: Modifiers::default(),
    });
    let ime = Event::Ime(ImeEvent {
        widget_id: id,
        kind: ImeEventKind::Preedit {
            text: "zhong".into(),
            cursor: Some((0, 5)),
        },
    });
    let drop_evt = Event::ExternalDrop(ExternalDropEvent {
        widget_id: id,
        kind: ExternalDropKind::Drop {
            payload: DropPayload::Files(vec![DroppedFile {
                name: "archive.zip".into(),
                path: Some(PathBuf::from("/tmp/archive.zip")),
                size: Some(1024),
                handle: 9,
            }]),
            position: (5.0, 6.0),
        },
    });
    let drag_evt = Event::Drag(DragEvent {
        widget_id: id,
        kind: DragEventKind::Start {
            payload: DragPayload::text("card-1"),
            position: (12.0, 34.0),
        },
    });
    let window = Event::Window(WindowEvent::Close);

    assert_eq!(pointer.target_widget_id(), Some(id));
    assert_eq!(keyboard.target_widget_id(), Some(id));
    assert_eq!(focus.target_widget_id(), Some(id));
    assert_eq!(wheel.target_widget_id(), Some(id));
    assert_eq!(ime.target_widget_id(), Some(id));
    assert_eq!(drop_evt.target_widget_id(), Some(id));
    assert_eq!(drag_evt.target_widget_id(), Some(id));
    assert_eq!(window.target_widget_id(), None);
}

#[test]
fn new_key_variants_ime_and_drop_payload_variants_construct_cleanly() {
    let keys = [
        Key::Delete,
        Key::Home,
        Key::End,
        Key::PageUp,
        Key::PageDown,
        Key::Insert,
        Key::Space,
        Key::F(1),
        Key::F(12),
        Key::F(24),
    ];
    assert_eq!(keys.len(), 10);
    assert_ne!(Key::F(1), Key::F(2));

    assert_eq!(
        ScrollDelta::Pixels(12.0, -4.0),
        ScrollDelta::Pixels(12.0, -4.0)
    );
    assert_eq!(
        ImeEventKind::Commit("中文".into()),
        ImeEventKind::Commit("中文".into())
    );
    assert_eq!(ImeEventKind::Enabled, ImeEventKind::Enabled);
    assert_eq!(ImeEventKind::Disabled, ImeEventKind::Disabled);

    let browser_file = DroppedFile {
        name: "download.iso".into(),
        path: None,
        size: None,
        handle: 1,
    };
    assert!(browser_file.path.is_none());
    let _url = DropPayload::Url("https://example.com".into());
    let _text = DropPayload::Text("hello".into());
    let _cancel = ExternalDropKind::Cancel;
    let _hover = ExternalDropKind::Hover {
        payload: DropPayload::Files(vec![browser_file]),
        position: (1.0, 2.0),
    };

    let drag_payload = DragPayload::text("dragged-item");
    assert_eq!(drag_payload.mime, "text/plain");
    assert_eq!(drag_payload.data, "dragged-item");
}
