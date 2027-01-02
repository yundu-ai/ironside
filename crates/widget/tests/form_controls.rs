use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{
    Event, Key, KeyboardEvent, Modifiers, PointerButton, PointerEvent, PointerEventKind,
};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::{Runtime, project_widget_tree_to_semantic_tree};
use ironside_reactivity::Signal;
use ironside_widget::{
    Button, Checkbox, NumberInput, RadioGroup, RadioOption, Select, SelectOption, Slider, Switch,
};

#[test]
fn button_checkbox_radio_and_switch_handle_events_callbacks_and_semantics() {
    // 1. Button
    let clicks = Rc::new(RefCell::new(0usize));
    let clicks_cb = Rc::clone(&clicks);
    let mut rt = Runtime::new();
    let btn_root = rt.mount(
        Button::new("Start")
            .semantic_key(SemanticKey::new("form/start").unwrap())
            .on_click(move || *clicks_cb.borrow_mut() += 1),
    );
    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        btn_root,
        (5.0, 5.0),
        PointerButton::Left,
    )))
    .unwrap();
    let mut btn_up = PointerEvent::down(btn_root, (5.0, 5.0), PointerButton::Left);
    btn_up.kind = PointerEventKind::Up;
    rt.dispatch_event(Event::Pointer(btn_up)).unwrap();
    assert_eq!(*clicks.borrow(), 1);
    let sem = project_widget_tree_to_semantic_tree(
        rt.widget_tree().unwrap(),
        SemanticKey::new("root").unwrap(),
        "root",
    )
    .unwrap();
    assert_eq!(
        sem.get_by_key(&SemanticKey::new("form/start").unwrap())
            .unwrap()
            .role,
        SemanticRole::Button
    );

    // 2. Checkbox
    let checked = Signal::new(false);
    let cb_log = Rc::new(RefCell::new(Vec::new()));
    let cb_log_ref = Rc::clone(&cb_log);
    let chk_root = rt.mount(
        Checkbox::new("Auto-resume", checked)
            .semantic_key(SemanticKey::new("form/auto").unwrap())
            .on_change(move |v| cb_log_ref.borrow_mut().push(v)),
    );
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: chk_root,
        key: Key::Character(" ".to_string()),
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert!(checked.get());
    assert_eq!(*cb_log.borrow(), vec![true]);

    // 3. RadioGroup
    let selected = Signal::new("http".to_string());
    let radio_root = rt.mount(
        RadioGroup::new(
            vec![
                RadioOption::new("http", "HTTP"),
                RadioOption::new("socks", "SOCKS5"),
            ],
            selected,
        )
        .semantic_key(SemanticKey::new("form/proto").unwrap()),
    );
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: radio_root,
        key: Key::ArrowDown,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(selected.get(), "socks");

    // 4. Switch
    let enabled = Signal::new(false);
    let sw_root = rt.mount(
        Switch::new("Speed limit", enabled).semantic_key(SemanticKey::new("form/limit").unwrap()),
    );
    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        sw_root,
        (10.0, 5.0),
        PointerButton::Left,
    )))
    .unwrap();
    let mut sw_up = PointerEvent::down(sw_root, (10.0, 5.0), PointerButton::Left);
    sw_up.kind = PointerEventKind::Up;
    rt.dispatch_event(Event::Pointer(sw_up)).unwrap();
    rt.update();
    assert!(enabled.get());
}

#[test]
fn slider_number_input_and_overlay_select_emit_expected_values_and_render_scene() {
    let mut rt = Runtime::new();
    let measurer = MonospaceTextMeasurer::default();
    let vp = Constraints::tight(Size::new(300.0, 200.0));

    // 1. Slider pointer drag + keyboard stepping
    let slider_val = Signal::new(20.0_f32);
    let slider_root = rt.mount(
        Slider::new(slider_val, 0.0, 100.0)
            .step(5.0)
            .width(200.0)
            .semantic_key(SemanticKey::new("form/threads").unwrap()),
    );
    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        slider_root,
        (100.0, 6.0),
        PointerButton::Left,
    )))
    .unwrap();
    let mut drag = PointerEvent::down(slider_root, (150.0, 6.0), PointerButton::Left);
    drag.kind = PointerEventKind::Move;
    rt.dispatch_event(Event::Pointer(drag)).unwrap();
    let mut up = PointerEvent::down(slider_root, (150.0, 6.0), PointerButton::Left);
    up.kind = PointerEventKind::Up;
    rt.dispatch_event(Event::Pointer(up)).unwrap();
    rt.update();
    assert!((slider_val.get() - 75.0).abs() < 1e-4);

    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: slider_root,
        key: Key::ArrowRight,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert!((slider_val.get() - 80.0).abs() < 1e-4);

    // 2. NumberInput / SpinButton range clamping and stepping
    let num_val = Signal::new(4.0_f64);
    let num_widget = NumberInput::new(num_val, 0.0, 16.0)
        .step(2.0)
        .semantic_key(SemanticKey::new("form/max-conn").unwrap());
    assert_eq!(num_widget.parse_and_validate("25"), Some(16.0));
    assert_eq!(num_widget.parse_and_validate("not-a-number"), None);
    let num_root = rt.mount(num_widget);
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: num_root,
        key: Key::ArrowUp,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert!((num_val.get() - 6.0).abs() < 1e-6);

    // 3. Select: open overlay, navigate, type-ahead jump, select & close, verify RenderScene
    let choice = Signal::new("en".to_string());
    let open = Signal::new(false);
    let select_root = rt.mount(
        Select::new(
            vec![
                SelectOption::new("en", "English"),
                SelectOption::new("fr", "French"),
                SelectOption::new("zh", "Zhongwen"),
            ],
            choice,
        )
        .open_signal(open)
        .semantic_key(SemanticKey::new("form/lang").unwrap()),
    );

    // Click to open overlay.
    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        select_root,
        (20.0, 10.0),
        PointerButton::Left,
    )))
    .unwrap();
    rt.update();
    assert!(open.get());
    assert_eq!(rt.overlay_stack().len(), 1);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(vp, &measurer);
    let scene = SceneBuilder::build_for_runtime(&rt, &layout).unwrap();
    assert!(scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Text { text, .. } if text == "Zhongwen"
    )));

    // Type-ahead 'z' jumps highlight to "Zhongwen", Enter commits and closes overlay.
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: select_root,
        key: Key::Character("z".to_string()),
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: select_root,
        key: Key::Enter,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(choice.get(), "zh");
    assert!(!open.get());
    assert!(rt.overlay_stack().is_empty());
}

#[test]
fn local_coordinates_key_space_and_number_input_typing_work_in_offset_containers() {
    use ironside_core::component::{BuildContext, Component, WidgetNode};
    use ironside_core::geometry::{Insets, Point};
    use ironside_core::style::{FlexDirection, FlexLayout, LayoutMode, Style};
    use ironside_core::text::TextEditor;
    use ironside_widget::{TextInput, UiTestHarness};

    struct OffsetForm {
        slider_val: Signal<f32>,
        checked: Signal<bool>,
        num_val: Signal<f64>,
        editor: Signal<TextEditor>,
    }

    impl Component for OffsetForm {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::component(
                    Slider::new(self.slider_val, 0.0, 100.0)
                        .step(1.0)
                        .width(200.0),
                ),
                WidgetNode::component(Checkbox::new("Agree", self.checked)),
                WidgetNode::component(NumberInput::new(self.num_val, 0.0, 100.0).step(1.0)),
                WidgetNode::component(TextInput::new(self.editor).width(200.0)),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    gap: 8.0,
                    ..FlexLayout::default()
                })),
                padding: Some(Insets::new(10.0, 10.0, 10.0, 120.0)),
                ..Style::default()
            })
        }
    }

    let slider_val = Signal::new(0.0_f32);
    let checked = Signal::new(false);
    let num_val = Signal::new(5.0_f64);
    let editor = Signal::new(TextEditor::with_text("hello world"));

    let mut h = UiTestHarness::mount(
        OffsetForm {
            slider_val,
            checked,
            num_val,
            editor,
        },
        Size::new(400.0, 240.0),
    );

    // Slider starts at x = 120, width = 200 -> clicking global x = 220 is local x = 100 -> 50%.
    h.click_at(Point::new(220.0, 16.0)).unwrap();
    assert!(
        (slider_val.get() - 50.0).abs() <= 1.0,
        "expected ~50.0 from offset slider, got {}",
        slider_val.get()
    );

    // Focus Checkbox via Tab and toggle with Key::Space (not just Key::Character(" ")).
    h.press_key(Key::Tab, Modifiers::default()).unwrap();
    h.press_key(Key::Space, Modifiers::default()).unwrap();
    assert!(checked.get(), "Key::Space must toggle Checkbox");

    // Focus NumberInput via Tab and type "42" + Enter.
    h.press_key(Key::Tab, Modifiers::default()).unwrap();
    h.press_key(Key::Character("4".into()), Modifiers::default())
        .unwrap();
    h.press_key(Key::Character("2".into()), Modifiers::default())
        .unwrap();
    h.press_key(Key::Enter, Modifiers::default()).unwrap();
    assert!((num_val.get() - 42.0).abs() < 1e-6);

    // Click inside offset TextInput near start (x = 132 -> local x = 12 -> ~0 chars after 10px pad).
    h.click_at(Point::new(132.0, 130.0)).unwrap();
    assert!(
        editor.get().cursor_position <= 2,
        "clicking near left edge of offset TextInput should place caret near start, got {}",
        editor.get().cursor_position
    );
}
