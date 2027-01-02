use ironside_core::component::{
    BuildContext, Component, Event, Key, KeyboardEvent, Modifiers, PointerButton, PointerEvent,
    PointerEventKind, WidgetNode,
};
use ironside_core::geometry::{Point, Size};
use ironside_core::style::{FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_core::text::TextEditor;
use ironside_core::types::WidgetId;
use ironside_engine::runtime::Runtime;
use ironside_reactivity::{Signal, signal};
use ironside_widget::test_seam::UiTestHarness;
use ironside_widget::{
    Button, Checkbox, NumberInput, RadioGroup, RadioOption, Select, SelectOption, Switch, TextInput,
};

use crate::{find_widget_by_text, parent_of, pointer_ev};

#[test]
fn form_controls_transient_focus_and_hover_cause_zero_sibling_layout_shift() {
    struct FormControlsHost {
        text: Signal<TextEditor>,
        num: Signal<f64>,
        sel: Signal<String>,
        chk: Signal<bool>,
    }
    impl Component for FormControlsHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::component(TextInput::new(self.text).width(160.0)),
                WidgetNode::component(NumberInput::new(self.num, 0.0, 100.0)),
                WidgetNode::component(
                    Select::new(
                        vec![
                            SelectOption::new("a", "Alpha"),
                            SelectOption::new("b", "Beta"),
                        ],
                        self.sel,
                    )
                    .width(120.0),
                ),
                WidgetNode::component(Checkbox::new("Enable", self.chk)),
                WidgetNode::text("trailing-anchor"),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    cross_align: FlexAlign::Center,
                    gap: 8.0,
                    ..FlexLayout::default()
                })),
                ..Style::default()
            })
        }
    }

    let mut h = UiTestHarness::mount(
        FormControlsHost {
            text: signal(TextEditor::with_text("abc")),
            num: signal(42.0),
            sel: signal("a".into()),
            chk: signal(false),
        },
        Size::new(720.0, 120.0),
    );

    let anchor_id = find_widget_by_text(&h, "trailing-anchor");
    let baseline = h.layout().geometry(anchor_id).expect("anchor rect").rect;
    let controls: Vec<WidgetId> = h
        .runtime()
        .widget_tree()
        .unwrap()
        .get(h.root_id())
        .unwrap()
        .children()[..4]
        .to_vec();

    for id in controls {
        let _ = h.runtime_mut().set_focus(Some(id));
        h.update();
        let rect = h.layout().geometry(anchor_id).expect("anchor rect").rect;
        assert_eq!(
            rect, baseline,
            "focusing form control {id:?} shifted sibling layout"
        );
        let r = h.layout().geometry(id).unwrap().rect;
        let center = Point::new(r.x + r.width * 0.5, r.y + r.height * 0.5);
        let mut mv = PointerEvent::down(id, (center.x, center.y), PointerButton::Left);
        mv.kind = PointerEventKind::Move;
        let _ = h.runtime_mut().dispatch_event(Event::Pointer(mv));
        h.update();
        let rect_hover = h.layout().geometry(anchor_id).expect("anchor rect").rect;
        assert_eq!(
            rect_hover, baseline,
            "hovering form control {id:?} shifted sibling layout"
        );
    }
}

#[test]
fn pointer_up_click_activation_and_leave_cancellation_for_button_checkbox_radio_switch() {
    // 1. Button
    let clicks = signal(0usize);
    let mut rt = Runtime::new();
    let btn_id = rt.mount(Button::new("Go").on_click(move || clicks.update(|n| *n += 1)));

    rt.dispatch_event(pointer_ev(btn_id, PointerEventKind::Down))
        .unwrap();
    assert_eq!(clicks.get(), 0, "Button must not activate on PointerDown");
    rt.dispatch_event(pointer_ev(btn_id, PointerEventKind::Leave))
        .unwrap();
    rt.dispatch_event(pointer_ev(btn_id, PointerEventKind::Up))
        .unwrap();
    assert_eq!(
        clicks.get(),
        0,
        "Button must cancel activation when pointer leaves before Up"
    );
    rt.dispatch_event(pointer_ev(btn_id, PointerEventKind::Down))
        .unwrap();
    rt.dispatch_event(pointer_ev(btn_id, PointerEventKind::Cancel))
        .unwrap();
    rt.dispatch_event(pointer_ev(btn_id, PointerEventKind::Up))
        .unwrap();
    assert_eq!(
        clicks.get(),
        0,
        "Button must cancel activation on PointerCancel"
    );
    rt.dispatch_event(pointer_ev(btn_id, PointerEventKind::Down))
        .unwrap();
    rt.dispatch_event(pointer_ev(btn_id, PointerEventKind::Up))
        .unwrap();
    assert_eq!(clicks.get(), 1, "Button must activate on Down + Up");

    // 2. Checkbox
    let checked = signal(false);
    let chk_id = rt.mount(Checkbox::new("Opt", checked));
    rt.dispatch_event(pointer_ev(chk_id, PointerEventKind::Down))
        .unwrap();
    assert!(!checked.get(), "Checkbox must not toggle on PointerDown");
    rt.dispatch_event(pointer_ev(chk_id, PointerEventKind::Leave))
        .unwrap();
    rt.dispatch_event(pointer_ev(chk_id, PointerEventKind::Up))
        .unwrap();
    assert!(
        !checked.get(),
        "Checkbox must cancel toggle when pointer leaves before Up"
    );
    rt.dispatch_event(pointer_ev(chk_id, PointerEventKind::Down))
        .unwrap();
    rt.dispatch_event(pointer_ev(chk_id, PointerEventKind::Up))
        .unwrap();
    assert!(checked.get(), "Checkbox must toggle on Down + Up");

    // 3. RadioGroup / RadioItem
    let selected = signal("a".to_string());
    let radio_root = rt.mount(RadioGroup::new(
        vec![RadioOption::new("a", "A"), RadioOption::new("b", "B")],
        selected,
    ));
    let item_b = rt
        .widget_tree()
        .unwrap()
        .get(radio_root)
        .unwrap()
        .children()[1];
    rt.dispatch_event(pointer_ev(item_b, PointerEventKind::Down))
        .unwrap();
    assert_eq!(
        selected.get(),
        "a",
        "RadioItem must not select on PointerDown"
    );
    rt.dispatch_event(pointer_ev(item_b, PointerEventKind::Leave))
        .unwrap();
    rt.dispatch_event(pointer_ev(item_b, PointerEventKind::Up))
        .unwrap();
    assert_eq!(
        selected.get(),
        "a",
        "RadioItem must cancel selection when pointer leaves before Up"
    );
    rt.dispatch_event(pointer_ev(item_b, PointerEventKind::Down))
        .unwrap();
    rt.dispatch_event(pointer_ev(item_b, PointerEventKind::Up))
        .unwrap();
    assert_eq!(selected.get(), "b", "RadioItem must select on Down + Up");

    // 4. Switch
    let enabled = signal(false);
    let sw_id = rt.mount(Switch::new("Dark", enabled));
    rt.dispatch_event(pointer_ev(sw_id, PointerEventKind::Down))
        .unwrap();
    assert!(!enabled.get(), "Switch must not toggle on PointerDown");
    rt.dispatch_event(pointer_ev(sw_id, PointerEventKind::Leave))
        .unwrap();
    rt.dispatch_event(pointer_ev(sw_id, PointerEventKind::Up))
        .unwrap();
    assert!(
        !enabled.get(),
        "Switch must cancel toggle when pointer leaves before Up"
    );
    rt.dispatch_event(pointer_ev(sw_id, PointerEventKind::Down))
        .unwrap();
    rt.dispatch_event(pointer_ev(sw_id, PointerEventKind::Up))
        .unwrap();
    assert!(enabled.get(), "Switch must toggle on Down + Up");
}

#[test]
fn checkbox_and_radio_toggle_on_space_only_not_enter() {
    let mut rt = Runtime::new();

    // Checkbox: Enter ignored, Space toggles.
    let checked = signal(false);
    let chk_id = rt.mount(Checkbox::new("Accept", checked));
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: chk_id,
        key: Key::Enter,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    assert!(!checked.get(), "Checkbox must NOT toggle on Key::Enter");
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: chk_id,
        key: Key::Space,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    assert!(checked.get(), "Checkbox must toggle on Key::Space");

    // RadioItem: Enter ignored, Space selects.
    let selected = signal("a".to_string());
    let radio_root = rt.mount(RadioGroup::new(
        vec![RadioOption::new("a", "A"), RadioOption::new("b", "B")],
        selected,
    ));
    let item_b = rt
        .widget_tree()
        .unwrap()
        .get(radio_root)
        .unwrap()
        .children()[1];
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: item_b,
        key: Key::Enter,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    assert_eq!(
        selected.get(),
        "a",
        "RadioItem must NOT select on Key::Enter"
    );
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: item_b,
        key: Key::Space,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    assert_eq!(selected.get(), "b", "RadioItem must select on Key::Space");

    // Button: both Enter and Space activate.
    let clicks = signal(0usize);
    let btn_id = rt.mount(Button::new("Submit").on_click(move || clicks.update(|n| *n += 1)));
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: btn_id,
        key: Key::Enter,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: btn_id,
        key: Key::Space,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    assert_eq!(
        clicks.get(),
        2,
        "Button must activate on both Key::Enter and Key::Space"
    );
}

#[test]
fn radio_group_roving_tabindex_visits_group_once_on_tab() {
    struct RovingHost {
        selected: Signal<String>,
    }
    impl Component for RovingHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::component(Button::new("Before")),
                WidgetNode::component(RadioGroup::new(
                    vec![
                        RadioOption::new("a", "Alpha"),
                        RadioOption::new("b", "Beta"),
                        RadioOption::new("c", "Gamma"),
                    ],
                    self.selected,
                )),
                WidgetNode::component(Button::new("After")),
            ])
        }
    }

    let selected = signal("b".to_string());
    let mut h = UiTestHarness::mount(RovingHost { selected }, Size::new(320.0, 240.0));
    let before_btn = parent_of(&h, find_widget_by_text(&h, "Before"));
    let beta_item = parent_of(&h, find_widget_by_text(&h, "Beta"));
    let after_btn = parent_of(&h, find_widget_by_text(&h, "After"));

    h.press_key(Key::Tab, Modifiers::default()).unwrap();
    assert_eq!(h.runtime().focused_widget(), Some(before_btn));

    h.press_key(Key::Tab, Modifiers::default()).unwrap();
    assert_eq!(
        h.runtime().focused_widget(),
        Some(beta_item),
        "Tab must land directly on the selected RadioItem"
    );

    h.press_key(Key::Tab, Modifiers::default()).unwrap();
    assert_eq!(
        h.runtime().focused_widget(),
        Some(after_btn),
        "Next Tab must exit RadioGroup, skipping non-selected items"
    );
}
