use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, DropPayload, Event, EventPropagation, ExternalDropKind, ImeEventKind,
    WidgetNode,
};
use ironside_core::style::Style;
use ironside_platform::PointerKind;
use ironside_ui::{
    AppController, Application, InputEvent, PlatformEvent, PlatformFileDrop, PlatformImeEvent,
    PlatformPointerEvent, PlatformWindowEvent, TerminalApp, TerminalColorMode, TerminalInput,
    TouchPhase,
};

struct InputRecorder {
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for InputRecorder {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let log = Rc::clone(&self.log);
        ctx.on_event(move |event| {
            let tag = match event {
                Event::Pointer(p) => format!("ptr:{:?}:{:?}", p.pointer_type, p.kind),
                Event::Wheel(w) => format!("wheel:{:?}", w.delta),
                Event::Ime(ime) => match &ime.kind {
                    ImeEventKind::Commit(s) => format!("ime:commit:{s}"),
                    ImeEventKind::Preedit { text, .. } => format!("ime:preedit:{text}"),
                    other => format!("ime:{other:?}"),
                },
                Event::ExternalDrop(d) => match &d.kind {
                    ExternalDropKind::Drop {
                        payload: DropPayload::Files(files),
                        ..
                    } => format!("drop:{}", files[0].name),
                    ExternalDropKind::Hover { .. } => "drop:hover".into(),
                    ExternalDropKind::Cancel => "drop:cancel".into(),
                    _ => "drop:other".into(),
                },
                _ => return EventPropagation::Continue,
            };
            log.borrow_mut().push(tag);
            EventPropagation::Continue
        });
        WidgetNode::container(vec![]).with_style(Style {
            width: Some(100.0),
            height: Some(50.0),
            ..Style::default()
        })
    }
}

#[test]
fn application_handle_platform_event_maps_pointer_wheel_ime_and_file_drop() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut app = Application::new().with_component(InputRecorder {
        log: Rc::clone(&log),
    });
    app.handle_platform_event(PlatformEvent::Window(PlatformWindowEvent::Resize(200, 100)));

    app.handle_platform_event(PlatformEvent::Input(InputEvent::Pointer(
        PlatformPointerEvent {
            x: 10.0,
            y: 10.0,
            kind: PointerKind::Down(ironside_platform::PointerButton::Left),
        },
    )));
    app.handle_platform_event(PlatformEvent::Input(InputEvent::Pointer(
        PlatformPointerEvent {
            x: 15.0,
            y: 10.0,
            kind: PointerKind::Move,
        },
    )));
    app.handle_platform_event(PlatformEvent::Input(InputEvent::Pointer(
        PlatformPointerEvent {
            x: 15.0,
            y: 10.0,
            kind: PointerKind::Up(ironside_platform::PointerButton::Left),
        },
    )));
    app.handle_platform_event(PlatformEvent::Input(InputEvent::Pointer(
        PlatformPointerEvent {
            x: 15.0,
            y: 10.0,
            kind: PointerKind::Scroll(0, -3),
        },
    )));
    app.handle_platform_event(PlatformEvent::Input(InputEvent::Ime(
        PlatformImeEvent::Commit("中文".into()),
    )));
    app.handle_platform_event(PlatformEvent::Input(InputEvent::FileDrop(
        PlatformFileDrop::Dropped(PathBuf::from("/tmp/sample.iso")),
    )));

    let recorded = log.borrow();
    assert!(recorded.contains(&"ptr:Mouse:Down".to_string()));
    assert!(recorded.contains(&"ptr:Mouse:Enter".to_string()));
    assert!(recorded.contains(&"ptr:Mouse:Move".to_string()));
    assert!(recorded.contains(&"ptr:Mouse:Up".to_string()));
    assert!(recorded.iter().any(|s| s.starts_with("wheel:")));
    assert!(recorded.contains(&"ime:commit:中文".to_string()));
    assert!(recorded.contains(&"drop:sample.iso".to_string()));
}

#[test]
fn app_controller_maps_full_touch_lifecycle_and_ime_commit() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut ctrl = AppController::new();
    ctrl.start(InputRecorder {
        log: Rc::clone(&log),
    });
    ctrl.attach_headless_surface(200, 100, 1.0).unwrap();

    ctrl.on_touch(TouchPhase::Down, 10.0, 10.0);
    ctrl.on_touch(TouchPhase::Move, 20.0, 15.0);
    ctrl.on_touch(TouchPhase::Up, 20.0, 15.0);
    ctrl.on_text_input("hello");

    let recorded = log.borrow();
    assert!(recorded.contains(&"ptr:Touch:Down".to_string()));
    assert!(recorded.contains(&"ptr:Touch:Move".to_string()));
    assert!(recorded.contains(&"ptr:Touch:Up".to_string()));
    assert!(recorded.contains(&"ime:commit:hello".to_string()));
}

#[test]
fn terminal_app_maps_pointer_move_up_scroll_and_paste_as_ime_commit() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut term = TerminalApp::new(
        InputRecorder {
            log: Rc::clone(&log),
        },
        40,
        10,
        TerminalColorMode::Ansi16,
    );
    term.focus_next();

    term.handle_input(TerminalInput::PointerMove { col: 5, row: 2 });
    term.handle_input(TerminalInput::PointerUp {
        col: 5,
        row: 2,
        button: ironside_ui::PointerButton::Left,
    });
    term.handle_input(TerminalInput::Scroll {
        col: 5,
        row: 2,
        delta_y: 1,
    });
    term.handle_input(TerminalInput::Paste("clip".into()));

    let recorded = log.borrow();
    assert!(recorded.contains(&"ptr:Mouse:Enter".to_string()));
    assert!(recorded.contains(&"ptr:Mouse:Move".to_string()));
    assert!(recorded.contains(&"ptr:Mouse:Up".to_string()));
    assert!(recorded.iter().any(|s| s.starts_with("wheel:")));
    assert!(recorded.contains(&"ime:commit:clip".to_string()));
}
