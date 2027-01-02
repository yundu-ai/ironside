//! WHATWG HTML §6.6 Focus management (`tabindex`, `focus`/`blur`/`focusin`/`focusout`,
//! `inert` subtrees, modal focus trap, RTL horizontal navigation), §4.10 Form controls &
//! validation, and IME text-context snapshots against real Ironside production APIs.

use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, ImeEvent, ImeEventKind, Key, Modifiers,
    OverlaySpec, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::semantic::SemanticKey;
use ironside_core::style::LayoutDirection;
use ironside_core::text::TextEditor;
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::{Signal, signal};
use ironside_testing::{Locator, TestHarness};
use ironside_widget::{
    Button, Checkbox, FormFieldState, FormState, NumberInput, Select, SelectOption, Slider, Switch,
    TextInput, ValidationRule, col,
};

struct FocusNode {
    name: &'static str,
    focusable: bool,
    tab_index: Option<i32>,
    inert: bool,
    prevent_tab: bool,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for FocusNode {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(self.focusable);
        ctx.set_tab_index(self.tab_index);
        ctx.set_inert(self.inert);
        let name = self.name;
        let prevent_tab = self.prevent_tab;
        let log = self.log.clone();
        ctx.on_event(move |ev| match ev {
            Event::Focus(fe) => {
                log.borrow_mut()
                    .push(format!("{name}:focus:{}", fe.focused));
                EventPropagation::Continue
            }
            Event::FocusIn(_) => {
                log.borrow_mut().push(format!("{name}:focusin"));
                EventPropagation::Continue
            }
            Event::FocusOut(_) => {
                log.borrow_mut().push(format!("{name}:focusout"));
                EventPropagation::Continue
            }
            Event::Keyboard(kb) if matches!(kb.key, Key::Tab) && prevent_tab => {
                log.borrow_mut().push(format!("{name}:tab-prevented"));
                EventPropagation::PreventDefault
            }
            _ => EventPropagation::Continue,
        });
        WidgetNode::text(self.name)
    }
}

struct TabIndexTree {
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for TabIndexTree {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(FocusNode {
                name: "zero-a",
                focusable: true,
                tab_index: Some(0),
                inert: false,
                prevent_tab: false,
                log: self.log.clone(),
            }),
            WidgetNode::component(FocusNode {
                name: "neg",
                focusable: false,
                tab_index: Some(-1),
                inert: false,
                prevent_tab: false,
                log: self.log.clone(),
            }),
            WidgetNode::component(FocusNode {
                name: "pos-2",
                focusable: false,
                tab_index: Some(2),
                inert: false,
                prevent_tab: false,
                log: self.log.clone(),
            }),
            WidgetNode::component(FocusNode {
                name: "inert-node",
                focusable: true,
                tab_index: Some(1),
                inert: true,
                prevent_tab: false,
                log: self.log.clone(),
            }),
            WidgetNode::component(FocusNode {
                name: "pos-1",
                focusable: false,
                tab_index: Some(1),
                inert: false,
                prevent_tab: false,
                log: self.log.clone(),
            }),
            WidgetNode::component(FocusNode {
                name: "zero-b",
                focusable: true,
                tab_index: None,
                inert: false,
                prevent_tab: false,
                log: self.log.clone(),
            }),
        ])
    }
}

/// WHATWG HTML §6.6 Focus & `tabindex` & §6.8 `inert`:
/// Positive `tabindex` precedes `0`/default in ascending `(tab_index, preorder)` order;
/// `tabindex < 0` is programmatically focusable (`set_focus`) but skipped by Tab;
/// `inert` nodes cannot be focused; blur/focusout always precedes focus/focusin.
#[test]
fn html_focus_tabindex_order_inert_and_event_sequence() {
    let log = Rc::new(RefCell::new(Vec::<String>::new()));
    let mut rt = Runtime::new();
    rt.mount(TabIndexTree { log: log.clone() });

    let children = rt.widget_tree().unwrap().root().children().to_vec();
    let (zero_a, neg, pos_2, inert_node, pos_1, zero_b) = (
        children[0],
        children[1],
        children[2],
        children[3],
        children[4],
        children[5],
    );

    assert!(
        rt.is_focusable(neg),
        "tabindex=-1 must be programmatically focusable"
    );
    assert!(rt.is_inert(inert_node));
    assert!(!rt.is_focusable(inert_node));

    // Sequential Tab order: pos-1 -> pos-2 -> zero-a -> zero-b -> wraps to pos-1.
    assert_eq!(rt.focus_next(), Some(pos_1));
    assert_eq!(rt.focus_next(), Some(pos_2));
    assert_eq!(rt.focus_next(), Some(zero_a));
    assert_eq!(rt.focus_next(), Some(zero_b));
    assert_eq!(rt.focus_next(), Some(pos_1));
    // Shift+Tab wraps backwards to zero-b.
    assert_eq!(rt.focus_prev(), Some(zero_b));

    // Programmatic focus on inert node is ignored (keeps current focus).
    rt.set_focus(Some(inert_node)).unwrap();
    assert_eq!(rt.focused_widget(), Some(zero_b));

    // Programmatic focus on tabindex=-1 succeeds and fires blur/focusout before focus/focusin.
    log.borrow_mut().clear();
    rt.set_focus(Some(neg)).unwrap();
    assert_eq!(rt.focused_widget(), Some(neg));
    assert_eq!(
        *log.borrow(),
        vec![
            "zero-b:focus:false",
            "zero-b:focusout",
            "neg:focus:true",
            "neg:focusin",
        ]
    );
}

struct ModalHost {
    open: Signal<bool>,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for ModalHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut children = vec![WidgetNode::component(FocusNode {
            name: "outside",
            focusable: true,
            tab_index: None,
            inert: false,
            prevent_tab: false,
            log: self.log.clone(),
        })];
        if self.open.get() {
            children.push(WidgetNode::overlay(
                OverlaySpec::modal(),
                WidgetNode::container(vec![
                    WidgetNode::component(FocusNode {
                        name: "modal-a",
                        focusable: true,
                        tab_index: None,
                        inert: false,
                        prevent_tab: false,
                        log: self.log.clone(),
                    }),
                    WidgetNode::component(FocusNode {
                        name: "modal-b",
                        focusable: true,
                        tab_index: None,
                        inert: false,
                        prevent_tab: false,
                        log: self.log.clone(),
                    }),
                ]),
            ));
        }
        WidgetNode::container(children)
    }
}

/// WHATWG HTML §6.6 Modal focus trapping & restoration + `Tab` `preventDefault`:
/// Opening a modal overlay traps Tab cycling inside the modal, blocks external `set_focus`,
/// and restores prior focus when the modal closes.
#[test]
fn html_modal_focus_trap_restoration_and_tab_prevent_default() {
    let open = signal(false);
    let log = Rc::new(RefCell::new(Vec::<String>::new()));
    let mut rt = Runtime::new();
    rt.mount(ModalHost {
        open,
        log: log.clone(),
    });

    let outside_id = rt.widget_tree().unwrap().root().children()[0];
    rt.set_focus(Some(outside_id)).unwrap();
    assert_eq!(rt.focused_widget(), Some(outside_id));

    // Open modal overlay -> focus automatically moves into modal-a.
    open.set(true);
    rt.update();
    assert!(rt.has_modal_overlay());
    let modal_id = rt.top_modal_overlay().expect("modal overlay active");
    let modal_container = rt.get_widget(modal_id).unwrap().children()[0];
    let modal_children = rt.get_widget(modal_container).unwrap().children().to_vec();
    let (modal_a, modal_b) = (modal_children[0], modal_children[1]);
    assert_eq!(rt.focused_widget(), Some(modal_a));

    // Tab cycles only between modal-a and modal-b; external set_focus is rejected.
    assert_eq!(rt.focus_next(), Some(modal_b));
    assert_eq!(rt.focus_next(), Some(modal_a));
    rt.set_focus(Some(outside_id)).unwrap();
    assert_eq!(rt.focused_widget(), Some(modal_a));

    // Closing modal restores saved focus back to outside_id.
    open.set(false);
    rt.update();
    assert!(!rt.has_modal_overlay());
    assert_eq!(rt.focused_widget(), Some(outside_id));

    // Keyboard Tab with PreventDefault suppresses default focus cycling.
    let log2 = Rc::new(RefCell::new(Vec::new()));
    let mut rt2 = Runtime::new();
    rt2.mount(FocusNode {
        name: "blocker",
        focusable: true,
        tab_index: None,
        inert: false,
        prevent_tab: true,
        log: log2.clone(),
    });
    let blocker_id = rt2.widget_tree().unwrap().root_id();
    rt2.set_focus(Some(blocker_id)).unwrap();
    assert!(
        rt2.dispatch_keyboard(Key::Tab, Modifiers::default())
            .unwrap()
    );
    assert_eq!(rt2.focused_widget(), Some(blocker_id));
    assert!(log2.borrow().iter().any(|e| e == "blocker:tab-prevented"));
}

/// WHATWG HTML §6.6 / CSS Logical direction:
/// `Runtime::horizontal_arrow_step` mirrors `ArrowLeft`/`ArrowRight` in RTL vs LTR.
#[test]
fn html_horizontal_focus_direction_ltr_and_rtl() {
    let cases = [
        (Key::ArrowRight, LayoutDirection::Ltr, Some(1)),
        (Key::ArrowLeft, LayoutDirection::Ltr, Some(-1)),
        (Key::ArrowRight, LayoutDirection::Rtl, Some(-1)),
        (Key::ArrowLeft, LayoutDirection::Rtl, Some(1)),
        (Key::ArrowUp, LayoutDirection::Ltr, None),
        (Key::Enter, LayoutDirection::Rtl, None),
    ];
    for (key, dir, expected) in cases {
        assert_eq!(Runtime::horizontal_arrow_step(&key, dir), expected);
    }
}

struct FormControlsFixture {
    clicks: Signal<usize>,
    checked: Signal<bool>,
    switched: Signal<bool>,
    editor: Signal<TextEditor>,
    number: Signal<f64>,
    selected: Signal<String>,
    slider: Signal<f32>,
}

impl Component for FormControlsFixture {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let clicks = self.clicks;
        col([
            WidgetNode::component(
                Button::new("Disabled Submit")
                    .disabled(true)
                    .semantic_key(SemanticKey::new("html/disabled_btn").unwrap())
                    .on_click(move || clicks.update(|v| *v += 1)),
            ),
            WidgetNode::component(
                Button::new("Active Submit")
                    .semantic_key(SemanticKey::new("html/active_btn").unwrap())
                    .on_click(move || clicks.update(|v| *v += 1)),
            ),
            WidgetNode::component(
                Checkbox::new("Disabled Check", self.checked)
                    .disabled(true)
                    .semantic_key(SemanticKey::new("html/disabled_chk").unwrap()),
            ),
            WidgetNode::component(
                Switch::new("Notifications", self.switched)
                    .semantic_key(SemanticKey::new("html/switch").unwrap()),
            ),
            WidgetNode::component(
                TextInput::new(self.editor)
                    .placeholder("Username")
                    .semantic_key(SemanticKey::new("html/user").unwrap()),
            ),
            WidgetNode::component(
                NumberInput::new(self.number, 0.0, 100.0)
                    .step(5.0)
                    .semantic_key(SemanticKey::new("html/qty").unwrap()),
            ),
            WidgetNode::component(
                Select::new(
                    vec![
                        SelectOption::new("us", "United States"),
                        SelectOption::new("jp", "Japan"),
                    ],
                    self.selected,
                )
                .semantic_key(SemanticKey::new("html/country").unwrap()),
            ),
            WidgetNode::component(
                Slider::new(self.slider, 0.0, 100.0)
                    .step(10.0)
                    .semantic_key(SemanticKey::new("html/volume").unwrap()),
            ),
        ])
    }
}

/// WHATWG HTML §4.10 Forms & validation:
/// Disabled `Button`/`Checkbox` reject interaction; `NumberInput::parse_and_validate`,
/// `ValidationRule`, `FormFieldState`, and `FormState` enforce real constraint checks.
#[test]
fn html_form_controls_disabled_number_and_form_state_validation() {
    let clicks = signal(0_usize);
    let checked = signal(false);
    let switched = signal(false);
    let editor = signal(TextEditor::new());
    let number = signal(25.0_f64);
    let selected = signal("us".to_string());
    let slider = signal(50.0_f32);

    let mut harness = TestHarness::mount(FormControlsFixture {
        clicks,
        checked,
        switched,
        editor,
        number,
        selected,
        slider,
    });

    // Disabled button/checkbox must not activate; active button must activate.
    let _ = harness.click(Locator::key("html/disabled_btn"));
    assert_eq!(clicks.get(), 0);
    let _ = harness.click(Locator::key("html/disabled_chk"));
    assert!(!checked.get());
    harness
        .click(Locator::key("html/active_btn"))
        .expect("click active button");
    assert_eq!(clicks.get(), 1);

    // Table-driven NumberInput::parse_and_validate checks (clamping, step snapping, invalid text).
    let num_ctrl = NumberInput::new(number, 0.0, 100.0).step(5.0);
    let num_cases = [
        ("25", Some(25.0)),
        ("  27.4  ", Some(25.0)),
        ("27.6", Some(30.0)),
        ("-10", Some(0.0)),
        ("150", Some(100.0)),
        ("NaN", None),
        ("inf", None),
        ("abc", None),
        ("", None),
    ];
    for (raw, expected) in num_cases {
        assert_eq!(num_ctrl.parse_and_validate(raw), expected, "raw={raw:?}");
    }

    // FormState + FormFieldState + ValidationRule table-driven checks.
    let form = FormState::new();
    let email = form.register(
        "email",
        FormFieldState::with_rules(
            "",
            vec![
                ValidationRule::Required,
                ValidationRule::MinLength(5),
                ValidationRule::MaxLength(32),
                ValidationRule::Contains("@".into()),
                ValidationRule::custom(|v| {
                    if v.ends_with(".invalid") {
                        Err("Reserved TLD".into())
                    } else {
                        Ok(())
                    }
                }),
            ],
        ),
    );
    assert!(!form.validate_all());
    assert!(email.error.get().is_some());

    for (candidate, should_pass) in [
        ("   ", false),
        ("a@b", false),
        ("user_without_at", false),
        ("user@example.invalid", false),
        ("user@example.com", true),
    ] {
        email.set_value(candidate);
        assert_eq!(email.is_valid(), should_pass, "candidate={candidate:?}");
    }
    assert!(form.validate_all());
    form.reset();
    assert_eq!(email.value.get(), "");
    assert!(!email.touched.get());
    assert!(email.error.get().is_none());
}

/// WHATWG HTML §6.6 / IME composition:
/// `TextInput` mounted in `Runtime` produces a valid `ImeSnapshot` with UTF-16 cursor offsets
/// and accepts `Event::Ime(ImeEventKind::{Enabled, Preedit, Commit, Disabled})`.
#[test]
fn html_ime_composition_and_snapshot_utf16_offsets() {
    let editor = signal(TextEditor::with_text("Hi😀"));
    let mut rt = Runtime::new();
    rt.mount(TextInput::new(editor).semantic_key(SemanticKey::new("html/ime").unwrap()));

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(300.0, 60.0), &MonospaceTextMeasurer::new());

    let focus_id = rt.focus_next().expect("TextInput must be focusable");
    assert_eq!(rt.focused_widget(), Some(focus_id));

    let snap = rt
        .ime_snapshot(&layout, &MonospaceTextMeasurer::new())
        .expect("focused TextInput must produce ImeSnapshot");
    assert_eq!(snap.widget_id, focus_id);
    // "Hi😀" is 4 UTF-16 code units (2 ASCII + 2 surrogate pair).
    assert_eq!(snap.cursor_utf16_offset(), 4);

    // Dispatch IME lifecycle events cleanly to the focused input.
    for kind in [
        ImeEventKind::Enabled,
        ImeEventKind::Preedit {
            text: "ni".into(),
            cursor: Some((0, 2)),
        },
        ImeEventKind::Commit("你".into()),
        ImeEventKind::Disabled,
    ] {
        rt.dispatch_event(Event::Ime(ImeEvent {
            widget_id: focus_id,
            kind,
        }))
        .unwrap();
    }
    assert_eq!(editor.get().text, "Hi😀你");
}
