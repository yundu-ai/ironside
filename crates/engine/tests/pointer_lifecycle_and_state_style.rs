use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, DropPayload, DroppedFile, Event, EventPropagation, ExternalDropEvent,
    ExternalDropKind, Modifiers, PointerButton, PointerEvent, PointerEventKind, ScrollDelta,
    WheelEvent, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::style::{Color, StateStyle, Style};
use ironside_core::types::WidgetId;
use ironside_engine::layout::{
    FlexDirection, FlexLayout, LayoutMode, LayoutTree, MonospaceTextMeasurer, SceneBuilder,
};
use ironside_engine::runtime::Runtime;

#[derive(Clone)]
struct LoggingBox {
    name: &'static str,
    style: Style,
    focusable: bool,
    stop_events: bool,
    log: Rc<RefCell<Vec<String>>>,
    children: Vec<LoggingBox>,
}

impl Component for LoggingBox {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        if self.focusable {
            ctx.set_focusable(true);
        }
        let name = self.name;
        let log = Rc::clone(&self.log);
        let stop = self.stop_events;
        ctx.on_event(move |event| {
            let tag = match event {
                Event::Pointer(p) => format!("{name}:{:?}", p.kind),
                Event::Wheel(_) => format!("{name}:Wheel"),
                Event::ExternalDrop(_) => format!("{name}:ExternalDrop"),
                _ => format!("{name}:Other"),
            };
            log.borrow_mut().push(tag);
            if stop {
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        let child_nodes = self
            .children
            .iter()
            .cloned()
            .map(WidgetNode::component)
            .collect();
        WidgetNode::container(child_nodes).with_style(self.style.clone())
    }
}

fn pointer_event(kind: PointerEventKind, id: WidgetId, pos: (f32, f32)) -> PointerEvent {
    PointerEvent {
        kind,
        ..PointerEvent::down(id, pos, PointerButton::Left)
    }
}

#[test]
fn move_emits_non_bubbling_leave_and_enter_and_bubbling_move() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut rt = Runtime::new();

    let root_id = rt.mount(LoggingBox {
        name: "root",
        style: Style::default(),
        focusable: false,
        stop_events: false,
        log: Rc::clone(&log),
        children: vec![
            LoggingBox {
                name: "a",
                style: Style::default(),
                focusable: false,
                stop_events: false,
                log: Rc::clone(&log),
                children: Vec::new(),
            },
            LoggingBox {
                name: "b",
                style: Style::default(),
                focusable: false,
                stop_events: false,
                log: Rc::clone(&log),
                children: Vec::new(),
            },
        ],
    });

    let children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (a_id, b_id) = (children[0], children[1]);

    // Move onto `a`: Enter root, Enter a (neither bubbles), then Move bubbles a -> root.
    rt.dispatch_pointer(
        Some(a_id),
        pointer_event(PointerEventKind::Move, a_id, (5.0, 5.0)),
    )
    .unwrap();
    assert_eq!(
        *log.borrow(),
        vec!["root:Enter", "a:Enter", "a:Move", "root:Move"]
    );
    assert_eq!(rt.hovered_widgets(), &[root_id, a_id]);
    log.borrow_mut().clear();

    // Move from `a` to `b`: only `a` leaves (non-bubbling), only `b` enters (non-bubbling), then Move bubbles b -> root.
    rt.dispatch_pointer(
        Some(b_id),
        pointer_event(PointerEventKind::Move, b_id, (20.0, 5.0)),
    )
    .unwrap();
    assert_eq!(
        *log.borrow(),
        vec!["a:Leave", "b:Enter", "b:Move", "root:Move"]
    );
    assert_eq!(rt.hovered_widgets(), &[root_id, b_id]);
    log.borrow_mut().clear();

    // Move outside window (`None`): Leave b, Leave root (innermost to outer, non-bubbling).
    rt.dispatch_pointer(
        None,
        pointer_event(PointerEventKind::Move, root_id, (-1.0, -1.0)),
    )
    .unwrap();
    assert_eq!(*log.borrow(), vec!["b:Leave", "root:Leave"]);
    assert!(rt.hovered_widgets().is_empty());
}

#[test]
fn pointer_capture_routes_move_up_and_cancel_to_captor_until_released() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut rt = Runtime::new();

    let root_id = rt.mount(LoggingBox {
        name: "root",
        style: Style::default(),
        focusable: false,
        stop_events: false,
        log: Rc::clone(&log),
        children: vec![
            LoggingBox {
                name: "slider",
                style: Style::default(),
                focusable: false,
                stop_events: false,
                log: Rc::clone(&log),
                children: Vec::new(),
            },
            LoggingBox {
                name: "other",
                style: Style::default(),
                focusable: false,
                stop_events: false,
                log: Rc::clone(&log),
                children: Vec::new(),
            },
        ],
    });

    let children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (slider_id, other_id) = (children[0], children[1]);

    rt.dispatch_pointer(
        Some(slider_id),
        pointer_event(PointerEventKind::Down, slider_id, (10.0, 10.0)),
    )
    .unwrap();
    rt.capture_pointer(0, slider_id).unwrap();
    assert_eq!(rt.pointer_capture(0), Some(slider_id));
    log.borrow_mut().clear();

    // Even when hit target is `other`, captured Move goes directly to `slider`.
    rt.dispatch_pointer(
        Some(other_id),
        pointer_event(PointerEventKind::Move, other_id, (150.0, 10.0)),
    )
    .unwrap();
    assert_eq!(*log.borrow(), vec!["slider:Move"]);
    log.borrow_mut().clear();

    // Up goes to `slider` and releases capture.
    rt.dispatch_pointer(
        Some(other_id),
        pointer_event(PointerEventKind::Up, other_id, (150.0, 10.0)),
    )
    .unwrap();
    assert_eq!(*log.borrow(), vec!["slider:Up"]);
    assert_eq!(rt.pointer_capture(0), None);
    log.borrow_mut().clear();

    // Capture again and verify Cancel releases it too.
    rt.capture_pointer(0, slider_id).unwrap();
    rt.dispatch_pointer(
        None,
        pointer_event(PointerEventKind::Cancel, slider_id, (0.0, 0.0)),
    )
    .unwrap();
    assert_eq!(*log.borrow(), vec!["slider:Cancel"]);
    assert_eq!(rt.pointer_capture(0), None);
}

#[test]
fn wheel_and_external_drop_bubble_and_respect_stop_propagation() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut rt = Runtime::new();

    let root_id = rt.mount(LoggingBox {
        name: "root",
        style: Style::default(),
        focusable: false,
        stop_events: false,
        log: Rc::clone(&log),
        children: vec![LoggingBox {
            name: "child",
            style: Style::default(),
            focusable: false,
            stop_events: false,
            log: Rc::clone(&log),
            children: Vec::new(),
        }],
    });
    let child_id = rt.get_widget(root_id).unwrap().children()[0];

    rt.dispatch_event(Event::Wheel(WheelEvent {
        widget_id: child_id,
        delta: ScrollDelta::Lines(0.0, -2.0),
        position: (10.0, 10.0),
        modifiers: Modifiers::default(),
    }))
    .unwrap();

    rt.dispatch_event(Event::ExternalDrop(ExternalDropEvent {
        widget_id: child_id,
        kind: ExternalDropKind::Drop {
            payload: DropPayload::Files(vec![DroppedFile {
                name: "file.bin".into(),
                path: Some(PathBuf::from("/tmp/file.bin")),
                size: Some(64),
                handle: 1,
            }]),
            position: (10.0, 10.0),
        },
    }))
    .unwrap();

    assert_eq!(
        *log.borrow(),
        vec![
            "child:Wheel",
            "root:Wheel",
            "child:ExternalDrop",
            "root:ExternalDrop"
        ]
    );
    log.borrow_mut().clear();

    // Verify EventPropagation::Stop blocks bubbling to ancestors.
    let stop_root = rt.mount(LoggingBox {
        name: "root",
        style: Style::default(),
        focusable: false,
        stop_events: false,
        log: Rc::clone(&log),
        children: vec![LoggingBox {
            name: "stopper",
            style: Style::default(),
            focusable: false,
            stop_events: true,
            log: Rc::clone(&log),
            children: Vec::new(),
        }],
    });
    let stopper_id = rt.get_widget(stop_root).unwrap().children()[0];
    rt.dispatch_event(Event::Wheel(WheelEvent {
        widget_id: stopper_id,
        delta: ScrollDelta::Pixels(0.0, 12.0),
        position: (1.0, 1.0),
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    assert_eq!(*log.borrow(), vec!["stopper:Wheel"]);
}

#[test]
fn state_style_resolves_hovered_pressed_focused_and_disabled_in_render_scene() {
    let base_bg = Color::rgb(10, 20, 30);
    let hover_bg = Color::rgb(40, 80, 120);
    let press_bg = Color::rgb(180, 40, 40);
    let focus_bg = Color::rgb(40, 160, 80);
    let disabled_bg = Color::rgb(90, 90, 90);

    let style = Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Column,
            ..FlexLayout::default()
        })),
        width: Some(100.0),
        height: Some(40.0),
        background_color: Some(base_bg),
        states: Some(Box::new(StateStyle {
            hovered: Style {
                background_color: Some(hover_bg),
                ..Style::default()
            },
            pressed: Style {
                background_color: Some(press_bg),
                ..Style::default()
            },
            focused: Style {
                background_color: Some(focus_bg),
                ..Style::default()
            },
            disabled: Style {
                background_color: Some(disabled_bg),
                ..Style::default()
            },
        })),
        ..Style::default()
    };

    let mut rt = Runtime::new();
    let root_id = rt.mount(LoggingBox {
        name: "btn",
        style,
        focusable: true,
        stop_events: false,
        log: Rc::new(RefCell::new(Vec::new())),
        children: Vec::new(),
    });

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &MonospaceTextMeasurer::default());

    let first_rect_fill = |rt: &Runtime, layout: &LayoutTree| -> Option<Color> {
        let scene = SceneBuilder::build_for_runtime(rt, layout).unwrap();
        scene.draw_calls.into_iter().find_map(|dc| match dc {
            DrawCall::Rectangle { color, .. } => Some(color),
            _ => None,
        })
    };

    // Base state
    assert_eq!(first_rect_fill(&rt, &layout), Some(base_bg));

    // Hovered
    rt.dispatch_pointer(
        Some(root_id),
        pointer_event(PointerEventKind::Move, root_id, (10.0, 10.0)),
    )
    .unwrap();
    assert_eq!(first_rect_fill(&rt, &layout), Some(hover_bg));

    // Pressed overrides hovered
    rt.dispatch_pointer(
        Some(root_id),
        pointer_event(PointerEventKind::Down, root_id, (10.0, 10.0)),
    )
    .unwrap();
    assert_eq!(first_rect_fill(&rt, &layout), Some(press_bg));

    // Up clears pressed, back to hovered
    rt.dispatch_pointer(
        Some(root_id),
        pointer_event(PointerEventKind::Up, root_id, (10.0, 10.0)),
    )
    .unwrap();
    assert_eq!(first_rect_fill(&rt, &layout), Some(hover_bg));

    // Leave clears hovered; focus applies focused style
    rt.dispatch_pointer(
        None,
        pointer_event(PointerEventKind::Move, root_id, (-10.0, -10.0)),
    )
    .unwrap();
    rt.set_focus(Some(root_id)).unwrap();
    assert_eq!(first_rect_fill(&rt, &layout), Some(focus_bg));

    // Disabled overrides focused
    rt.set_disabled(root_id, true);
    assert_eq!(first_rect_fill(&rt, &layout), Some(disabled_bg));
}
