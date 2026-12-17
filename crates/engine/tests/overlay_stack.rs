use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::{
    BuildContext, Component, DismissReason, Event, EventPropagation, Key, Modifiers, OverlaySpec,
    WidgetNode,
};
use ironside_core::geometry::{Point, Size};
use ironside_core::scene::DrawCall;
use ironside_core::style::{Color, Style};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::{Runtime, TooltipDelay};
use ironside_reactivity::Signal;

struct FocusableButton {
    label: &'static str,
    width: f32,
    height: f32,
}

impl Component for FocusableButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        WidgetNode::container(vec![WidgetNode::text(self.label)]).with_style(Style {
            width: Some(self.width),
            height: Some(self.height),
            background_color: Some(Color::rgb(40, 50, 60)),
            ..Style::default()
        })
    }
}

struct OverlayApp {
    show_modal: Signal<bool>,
    show_popover: Signal<bool>,
    show_tooltip: Signal<bool>,
    dismiss_log: Rc<RefCell<Vec<DismissReason>>>,
}

impl Component for OverlayApp {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let log = Rc::clone(&self.dismiss_log);
        let show_modal = self.show_modal.clone();
        let show_popover = self.show_popover.clone();
        ctx.on_event(move |event| {
            if let Event::Dismiss(d) = event {
                log.borrow_mut().push(d.reason);
                if show_popover.get() {
                    show_popover.set(false);
                } else if show_modal.get() {
                    show_modal.set(false);
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let mut children = vec![
            WidgetNode::keyed_component(
                "main-btn",
                FocusableButton {
                    label: "MainBtn",
                    width: 100.0,
                    height: 30.0,
                },
            ),
            WidgetNode::container(vec![WidgetNode::text("Sibling")]).with_style(Style {
                width: Some(100.0),
                height: Some(30.0),
                ..Style::default()
            }),
        ];

        if self.show_modal.get() {
            let modal_body = WidgetNode::container(vec![
                WidgetNode::keyed_component(
                    "modal-ok",
                    FocusableButton {
                        label: "ModalOK",
                        width: 80.0,
                        height: 30.0,
                    },
                ),
                WidgetNode::keyed_component(
                    "modal-cancel",
                    FocusableButton {
                        label: "ModalCancel",
                        width: 80.0,
                        height: 30.0,
                    },
                ),
            ])
            .with_style(Style {
                width: Some(200.0),
                height: Some(100.0),
                background_color: Some(Color::rgb(20, 20, 20)),
                ..Style::default()
            });
            children.push(WidgetNode::overlay(OverlaySpec::modal(), modal_body));
        }

        if self.show_popover.get() {
            let pop_body =
                WidgetNode::container(vec![WidgetNode::text("PopBody")]).with_style(Style {
                    width: Some(120.0),
                    height: Some(40.0),
                    background_color: Some(Color::rgb(60, 70, 80)),
                    ..Style::default()
                });
            children.push(WidgetNode::overlay(
                OverlaySpec::menu(Point::new(20.0, 20.0)),
                pop_body,
            ));
        }

        if self.show_tooltip.get() {
            let tip_body =
                WidgetNode::container(vec![WidgetNode::text("TipBody")]).with_style(Style {
                    width: Some(100.0),
                    height: Some(20.0),
                    background_color: Some(Color::rgb(90, 90, 90)),
                    ..Style::default()
                });
            children.push(WidgetNode::overlay(
                OverlaySpec::tooltip().with_anchor(ironside_core::component::OverlayAnchor::Point(
                    Point::new(0.0, 0.0),
                )),
                tip_body,
            ));
        }

        WidgetNode::container(children).with_style(Style {
            width: Some(400.0),
            height: Some(300.0),
            ..Style::default()
        })
    }
}

#[test]
fn overlay_stack_open_order_hit_test_focus_trap_dismiss_and_scene_order() {
    let show_modal = Signal::new(false);
    let show_popover = Signal::new(false);
    let show_tooltip = Signal::new(false);
    let dismiss_log = Rc::new(RefCell::new(Vec::new()));

    let mut rt = Runtime::new();
    let root = rt.mount(OverlayApp {
        show_modal: show_modal.clone(),
        show_popover: show_popover.clone(),
        show_tooltip: show_tooltip.clone(),
        dismiss_log: Rc::clone(&dismiss_log),
    });

    let mut layout = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::default();
    let vp = Constraints::tight(Size::new(400.0, 300.0));

    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(vp, &measurer);

    // Focus main button before opening modal.
    let main_btn_id = rt.focus_next().expect("main button focusable");
    let sibling_id = rt.widget_tree().unwrap().get(root).unwrap().children()[1];
    let sibling_rect_before = layout.geometry(sibling_id).unwrap().rect;

    // 1. Open modal first, then popover on top.
    show_modal.set(true);
    rt.update();
    assert!(rt.has_modal_overlay());
    assert_eq!(rt.overlay_stack().len(), 1);
    let modal_overlay_id = rt.overlay_stack()[0].widget_id;

    // Focus trapped inside modal: Tab only cycles between ModalOK and ModalCancel.
    let focused_first = rt.focused_widget().expect("modal first focusable");
    assert_ne!(focused_first, main_btn_id);
    let focused_second = rt.focus_next().expect("modal second focusable");
    assert_ne!(focused_second, focused_first);
    assert_ne!(focused_second, main_btn_id);
    let wrapped = rt.focus_next().expect("wrap inside modal");
    assert_eq!(wrapped, focused_first);

    // Open popover second -> stack order is [modal, popover].
    show_popover.set(true);
    rt.update();
    assert_eq!(rt.overlay_stack().len(), 2);
    assert_eq!(rt.overlay_stack()[0].widget_id, modal_overlay_id);

    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(vp, &measurer);

    // Overlays are lifted out of normal flow so main-tree sibling geometry does not shift.
    assert_eq!(
        layout.geometry(sibling_id).unwrap().rect,
        sibling_rect_before
    );

    // Modal is centered in 400x300 viewport -> x=100, y=100.
    let modal_rect = layout.geometry(modal_overlay_id).unwrap().rect;
    assert!((modal_rect.x - 100.0).abs() < 1.0);
    assert!((modal_rect.y - 100.0).abs() < 1.0);

    // Hit test at (5, 5) hits neither popover (at 20,20) nor modal (at 100,100), and is blocked by modal backdrop!
    assert_eq!(
        rt.hit_test_with_overlays(&layout, Point::new(5.0, 5.0)),
        None
    );
    // Hit test inside popover at (30, 30) hits popover content.
    assert!(
        rt.hit_test_with_overlays(&layout, Point::new(30.0, 30.0))
            .is_some()
    );

    // RenderScene order: main tree ("MainBtn") -> modal backdrop -> modal ("ModalOK") -> popover ("PopBody").
    let scene = SceneBuilder::build_for_runtime(&rt, &layout).unwrap();
    let texts: Vec<&str> = scene
        .draw_calls
        .iter()
        .filter_map(|dc| match dc {
            DrawCall::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let main_idx = texts.iter().position(|&t| t == "MainBtn").unwrap();
    let modal_idx = texts.iter().position(|&t| t == "ModalOK").unwrap();
    let pop_idx = texts.iter().position(|&t| t == "PopBody").unwrap();
    assert!(main_idx < modal_idx && modal_idx < pop_idx);

    // Outside click dismisses topmost popover first.
    let dismissed = rt
        .handle_overlay_pointer_down(&layout, Point::new(5.0, 5.0))
        .unwrap();
    assert!(dismissed);
    rt.update();
    assert_eq!(rt.overlay_stack().len(), 1);
    assert_eq!(*dismiss_log.borrow(), vec![DismissReason::OutsidePointer]);

    // Escape dismisses modal and restores focus to MainBtn.
    let handled = rt
        .dispatch_keyboard(Key::Escape, Modifiers::default())
        .unwrap();
    assert!(handled);
    rt.update();
    assert!(rt.overlay_stack().is_empty());
    assert!(!rt.has_modal_overlay());
    assert_eq!(rt.focused_widget(), Some(main_btn_id));
    assert_eq!(
        *dismiss_log.borrow(),
        vec![DismissReason::OutsidePointer, DismissReason::Escape]
    );

    // Tooltip with pass_through does not block hit test on underlying main button.
    let mut tip = TooltipDelay::new(Duration::from_millis(500), show_tooltip.clone());
    tip.on_hover_enter(&mut rt);
    rt.advance_time(Duration::from_millis(200));
    assert!(!tip.is_open());
    rt.advance_time(Duration::from_millis(500));
    assert!(tip.is_open());
    rt.update();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(vp, &measurer);
    let hit_under_tooltip = rt.hit_test_with_overlays(&layout, Point::new(10.0, 10.0));
    assert!(
        hit_under_tooltip.is_some(),
        "pass_through tooltip must let pointer hit underlying widget"
    );
    tip.on_hover_leave(&mut rt);
    assert!(!tip.is_open());
}
