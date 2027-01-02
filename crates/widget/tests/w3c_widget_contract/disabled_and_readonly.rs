use ironside_core::component::{
    BuildContext, Component, Event, ImeEvent, ImeEventKind, Key, KeyboardEvent, Modifiers,
    PointerEventKind, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::semantic::SemanticKey;
use ironside_core::text::TextEditor;
use ironside_reactivity::{Signal, signal};
use ironside_widget::test_seam::UiTestHarness;
use ironside_widget::{
    ComboBox, DatePicker, NumberInput, RadioGroup, RadioOption, Select, SelectOption, SimpleDate,
    Slider, TextInput,
};

use crate::{pointer_ev, primary_modifiers};

#[test]
fn form_controls_disabled_and_readonly_enforce_focus_input_and_semantics() {
    struct DisabledAndReadonlyHost {
        ti_dis: Signal<TextEditor>,
        ti_ro: Signal<TextEditor>,
        num_dis: Signal<f64>,
        num_ro: Signal<f64>,
        slider_dis: Signal<f32>,
        select_dis: Signal<String>,
        select_open: Signal<bool>,
        radio_dis: Signal<String>,
        combo_dis: Signal<String>,
        combo_open: Signal<bool>,
        date_dis: Signal<SimpleDate>,
        date_open: Signal<bool>,
    }
    impl Component for DisabledAndReadonlyHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![
                WidgetNode::component(
                    TextInput::new(self.ti_dis)
                        .disabled(true)
                        .semantic_key(SemanticKey::new("form/ti_dis").unwrap()),
                ),
                WidgetNode::component(
                    TextInput::new(self.ti_ro)
                        .readonly(true)
                        .semantic_key(SemanticKey::new("form/ti_ro").unwrap()),
                ),
                WidgetNode::component(
                    NumberInput::new(self.num_dis, 0.0, 100.0)
                        .disabled(true)
                        .semantic_key(SemanticKey::new("form/num_dis").unwrap()),
                ),
                WidgetNode::component(
                    NumberInput::new(self.num_ro, 0.0, 100.0)
                        .readonly(true)
                        .semantic_key(SemanticKey::new("form/num_ro").unwrap()),
                ),
                WidgetNode::component(
                    Slider::new(self.slider_dis, 0.0, 100.0)
                        .disabled(true)
                        .semantic_key(SemanticKey::new("form/slider_dis").unwrap()),
                ),
                WidgetNode::component(
                    Select::new(
                        vec![SelectOption::new("a", "A"), SelectOption::new("b", "B")],
                        self.select_dis,
                    )
                    .open_signal(self.select_open)
                    .disabled(true)
                    .semantic_key(SemanticKey::new("form/select_dis").unwrap()),
                ),
                WidgetNode::component(
                    RadioGroup::new(
                        vec![RadioOption::new("x", "X"), RadioOption::new("y", "Y")],
                        self.radio_dis,
                    )
                    .disabled(true)
                    .semantic_key(SemanticKey::new("form/radio_dis").unwrap()),
                ),
                WidgetNode::component(
                    ComboBox::new(
                        vec![SelectOption::new("1", "One"), SelectOption::new("2", "Two")],
                        self.combo_dis,
                    )
                    .open_signal(self.combo_open)
                    .disabled(true)
                    .semantic_key(SemanticKey::new("form/combo_dis").unwrap()),
                ),
                WidgetNode::component(
                    DatePicker::new(self.date_dis)
                        .open_signal(self.date_open)
                        .disabled(true)
                        .semantic_key(SemanticKey::new("form/date_dis").unwrap()),
                ),
            ])
        }
    }

    let ti_dis = signal(TextEditor::with_text("locked"));
    let ti_ro = signal(TextEditor::with_text("readonly-val"));
    let num_dis = signal(10.0_f64);
    let num_ro = signal(20.0_f64);
    let slider_dis = signal(30.0_f32);
    let select_dis = signal("a".to_string());
    let select_open = signal(false);
    let radio_dis = signal("x".to_string());
    let combo_dis = signal("1".to_string());
    let combo_open = signal(false);
    let date_dis = signal(SimpleDate::new(2027, 1, 10));
    let date_open = signal(false);

    let mut h = UiTestHarness::mount(
        DisabledAndReadonlyHost {
            ti_dis,
            ti_ro,
            num_dis,
            num_ro,
            slider_dis,
            select_dis,
            select_open,
            radio_dis,
            combo_dis,
            combo_open,
            date_dis,
            date_open,
        },
        Size::new(400.0, 600.0),
    );

    let root_children = h
        .runtime()
        .widget_tree()
        .unwrap()
        .get(h.root_id())
        .unwrap()
        .children()
        .to_vec();
    let [
        ti_dis_id,
        ti_ro_id,
        num_dis_id,
        num_ro_id,
        slider_dis_id,
        select_dis_id,
        radio_dis_id,
        combo_dis_id,
        date_dis_id,
    ] = root_children[..9]
    else {
        panic!("expected 9 form controls");
    };

    // Disabled controls must not be focusable.
    for id in [
        ti_dis_id,
        num_dis_id,
        slider_dis_id,
        select_dis_id,
        radio_dis_id,
        combo_dis_id,
        date_dis_id,
    ] {
        assert!(
            !h.runtime().is_focusable(id),
            "disabled control {id:?} must not be focusable"
        );
    }
    let combo_input_id = h
        .runtime()
        .widget_tree()
        .unwrap()
        .get(combo_dis_id)
        .unwrap()
        .children()[0];
    assert!(
        !h.runtime().is_focusable(combo_input_id),
        "disabled ComboBox inner TextInput must not be focusable"
    );
    let radio_items = h
        .runtime()
        .widget_tree()
        .unwrap()
        .get(radio_dis_id)
        .unwrap()
        .children()
        .to_vec();
    for item in &radio_items {
        assert!(
            !h.runtime().is_focusable(*item),
            "disabled RadioGroup items must not be focusable"
        );
    }

    // Readonly controls MUST remain focusable.
    assert!(h.runtime().is_focusable(ti_ro_id));
    assert!(h.runtime().is_focusable(num_ro_id));

    // Verify disabled controls ignore input events.
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: ti_dis_id,
            key: Key::Character("Z".into()),
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    assert_eq!(ti_dis.get().text, "locked");

    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: num_dis_id,
            key: Key::ArrowUp,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    assert_eq!(num_dis.get(), 10.0);

    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: slider_dis_id,
            key: Key::ArrowRight,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    assert_eq!(slider_dis.get(), 30.0);

    h.runtime_mut()
        .dispatch_event(pointer_ev(select_dis_id, PointerEventKind::Down))
        .unwrap();
    assert!(!select_open.get());

    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: radio_dis_id,
            key: Key::ArrowDown,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    assert_eq!(radio_dis.get(), "x");

    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: combo_dis_id,
            key: Key::ArrowDown,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    assert!(!combo_open.get());

    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: date_dis_id,
            key: Key::Space,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    assert!(!date_open.get());

    // Readonly TextInput allows SelectAll + Copy, but ignores typing / Backspace / IME.
    let prim = primary_modifiers();
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: ti_ro_id,
            key: Key::Character("a".into()),
            modifiers: prim,
        }))
        .unwrap();
    assert_eq!(ti_ro.get().selected_text(), Some("readonly-val"));
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: ti_ro_id,
            key: Key::Character("X".into()),
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: ti_ro_id,
            key: Key::Backspace,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    h.runtime_mut()
        .dispatch_event(Event::Ime(ImeEvent {
            widget_id: ti_ro_id,
            kind: ImeEventKind::Commit("ime".into()),
        }))
        .unwrap();
    assert_eq!(ti_ro.get().text, "readonly-val");

    // Readonly NumberInput ignores stepping and digit typing.
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: num_ro_id,
            key: Key::ArrowUp,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    h.runtime_mut()
        .dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: num_ro_id,
            key: Key::Character("9".into()),
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    assert_eq!(num_ro.get(), 20.0);

    // SemanticTree propagation checks.
    let sem = h.semantic_tree().expect("semantic tree");
    for key in [
        "form/ti_dis",
        "form/num_dis",
        "form/slider_dis",
        "form/select_dis",
        "form/radio_dis",
        "form/combo_dis",
        "form/date_dis",
    ] {
        let node = sem
            .get_by_key(&SemanticKey::new(key).unwrap())
            .unwrap_or_else(|| panic!("missing semantic node {key}"));
        assert!(node.state.disabled, "{key} must report state.disabled=true");
    }
    for key in ["form/ti_ro", "form/num_ro"] {
        let node = sem.get_by_key(&SemanticKey::new(key).unwrap()).unwrap();
        assert!(
            !node.state.disabled,
            "{key} must report state.disabled=false"
        );
        assert!(node.state.readonly, "{key} must report state.readonly=true");
    }
}
