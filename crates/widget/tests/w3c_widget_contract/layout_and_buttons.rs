use ironside_core::component::{
    BuildContext, Component, Key, Modifiers, PointerButton, PointerEvent, PointerEventKind,
    WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::style::{
    Border, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, LayoutMode, StateStyle, Style,
};
use ironside_reactivity::{Signal, signal};
use ironside_widget::test_seam::UiTestHarness;
use ironside_widget::{
    Button, ButtonVariant, DatePicker, FormRow, FormSection, NumberInput, SimpleDate,
    current_theme_tokens,
};

use crate::{find_widget_by_text, parent_of};

struct ToolbarRow {
    num: Signal<f64>,
}

impl Component for ToolbarRow {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(Button::new("Neutral")),
            WidgetNode::component(Button::primary("Save")),
            WidgetNode::component(Button::destructive("Delete")),
            WidgetNode::component(NumberInput::new(self.num, 0.0, 999.0)),
            WidgetNode::text("Sibling"),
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

#[test]
fn button_variants_match_w3c_defaults_and_state_transitions_cause_zero_layout_shift() {
    let num = signal(32.0_f64);
    let mut h = UiTestHarness::mount(ToolbarRow { num }, Size::new(640.0, 120.0));
    let tokens = current_theme_tokens();

    let neutral_text = find_widget_by_text(&h, "Neutral");
    let neutral_btn = parent_of(&h, neutral_text);
    let primary_btn = parent_of(&h, find_widget_by_text(&h, "Save"));
    let destructive_btn = parent_of(&h, find_widget_by_text(&h, "Delete"));
    let sibling_text = find_widget_by_text(&h, "Sibling");

    let tree = h.runtime().widget_tree().expect("tree");
    let neutral_style = tree
        .get(neutral_btn)
        .expect("neutral")
        .style()
        .expect("style");
    assert_eq!(neutral_style.background_color, Some(tokens.surface_control));
    assert_eq!(neutral_style.color, Some(tokens.text_primary));
    assert_eq!(neutral_style.flex_shrink, Some(0.0));

    let primary_style = tree
        .get(primary_btn)
        .expect("primary")
        .style()
        .expect("style");
    assert_eq!(primary_style.background_color, Some(tokens.accent_primary));
    assert_eq!(primary_style.color, Some(tokens.text_on_accent));

    let destructive_style = tree
        .get(destructive_btn)
        .expect("destructive")
        .style()
        .expect("style");
    assert_eq!(
        destructive_style.background_color,
        Some(tokens.status_danger)
    );
    assert_eq!(destructive_style.color, Some(tokens.text_on_accent));
    assert_eq!(ButtonVariant::default(), ButtonVariant::Default);

    let baseline_btn = h.layout().geometry(neutral_btn).expect("btn geom").rect;
    let baseline_primary = h.layout().geometry(primary_btn).expect("primary geom").rect;
    let baseline_sibling = h
        .layout()
        .geometry(sibling_text)
        .expect("sibling geom")
        .rect;

    // 1. Focus transition via Tab.
    h.press_key(Key::Tab, Modifiers::default()).unwrap();
    assert_eq!(
        h.layout().geometry(neutral_btn).unwrap().rect,
        baseline_btn,
        "focus must not shift target Button rect"
    );
    assert_eq!(
        h.layout().geometry(primary_btn).unwrap().rect,
        baseline_primary,
        "focus must not shift sibling Primary Button rect"
    );
    assert_eq!(
        h.layout().geometry(sibling_text).unwrap().rect,
        baseline_sibling,
        "focus must not shift sibling text rect"
    );

    // 2. Hover transition.
    let center = (
        baseline_btn.x + baseline_btn.width * 0.5,
        baseline_btn.y + baseline_btn.height * 0.5,
    );
    let mut hover = PointerEvent::down(neutral_btn, center, PointerButton::Left);
    hover.kind = PointerEventKind::Move;
    h.runtime_mut()
        .dispatch_pointer(Some(neutral_btn), hover)
        .unwrap();
    h.update();
    assert_eq!(
        h.layout().geometry(neutral_btn).unwrap().rect,
        baseline_btn,
        "hover must not shift target Button rect"
    );
    assert_eq!(
        h.layout().geometry(sibling_text).unwrap().rect,
        baseline_sibling,
        "hover must not shift sibling rect"
    );

    // 3. Active (pointer down) and release (pointer up) transitions.
    let down = PointerEvent::down(neutral_btn, center, PointerButton::Left);
    h.runtime_mut()
        .dispatch_pointer(Some(neutral_btn), down)
        .unwrap();
    h.update();
    assert_eq!(
        h.layout().geometry(neutral_btn).unwrap().rect,
        baseline_btn,
        "pressed state must not shift target Button rect"
    );
    assert_eq!(
        h.layout().geometry(sibling_text).unwrap().rect,
        baseline_sibling,
        "pressed state must not shift sibling rect"
    );

    let mut up = PointerEvent::down(neutral_btn, center, PointerButton::Left);
    up.kind = PointerEventKind::Up;
    h.runtime_mut()
        .dispatch_pointer(Some(neutral_btn), up)
        .unwrap();
    h.update();
    assert_eq!(
        h.layout().geometry(sibling_text).unwrap().rect,
        baseline_sibling,
        "pointer up must not shift sibling rect"
    );
}

struct NarrowContainerStress {
    num: Signal<f64>,
}

impl Component for NarrowContainerStress {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("Long competing toolbar title").with_style(Style {
                flex_grow: Some(1.0),
                min_width: Some(0.0),
                ..Style::default()
            }),
            WidgetNode::component(NumberInput::new(self.num, 0.0, 999.0)),
            WidgetNode::component(Button::new("Apply")),
        ])
        .with_style(Style {
            width: Some(180.0),
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                cross_align: FlexAlign::Center,
                gap: 6.0,
                ..FlexLayout::default()
            })),
            ..Style::default()
        })
    }
}

#[test]
fn narrow_container_never_crushes_number_input_or_button_labels() {
    let num = signal(32.0_f64);
    let h = UiTestHarness::mount(NarrowContainerStress { num }, Size::new(180.0, 120.0));

    let num_text = find_widget_by_text(&h, "32");
    let num_rect = h.layout().geometry(num_text).expect("number rect").rect;
    assert!(
        num_rect.width >= 36.0,
        "NumberInput value slot must preserve min_width >= 36.0, got {:.2}",
        num_rect.width
    );
    assert!(
        num_rect.height <= 30.0,
        "NumberInput value '32' must stay single-line, got height {:.2}",
        num_rect.height
    );

    let btn_text = find_widget_by_text(&h, "Apply");
    let btn_id = parent_of(&h, btn_text);
    let btn_rect = h.layout().geometry(btn_id).expect("btn rect").rect;
    let btn_text_rect = h.layout().geometry(btn_text).expect("btn text rect").rect;
    assert!(
        btn_text_rect.height <= 30.0,
        "Button label 'Apply' must not crush into vertical stack, btn_rect={btn_rect:?}, btn_text_rect={btn_text_rect:?}"
    );
}

#[test]
fn button_style_override_covers_background_border_and_state_styles() {
    let custom_bg = Color::rgb(12, 34, 56);
    let custom_hover = Color::rgb(78, 90, 12);
    let custom_border = Color::rgb(200, 100, 50);
    let custom_fg = Color::rgb(240, 241, 242);

    struct StyledButtonHost {
        custom_bg: Color,
        custom_hover: Color,
        custom_border: Color,
        custom_fg: Color,
    }
    impl Component for StyledButtonHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::component(Button::new("Custom").style(Style {
                background_color: Some(self.custom_bg),
                color: Some(self.custom_fg),
                border: Some(Border {
                    width: 2.0,
                    color: self.custom_border,
                    style: BorderStyle::Solid,
                }),
                states: Some(Box::new(StateStyle {
                    hovered: Style {
                        background_color: Some(self.custom_hover),
                        ..Style::empty()
                    },
                    ..StateStyle::default()
                })),
                ..Style::default()
            }))
        }
    }

    let h = UiTestHarness::mount(
        StyledButtonHost {
            custom_bg,
            custom_hover,
            custom_border,
            custom_fg,
        },
        Size::new(240.0, 80.0),
    );
    let tree = h.runtime().widget_tree().unwrap();
    let label_id = find_widget_by_text(&h, "Custom");
    let btn_id = parent_of(&h, label_id);
    let btn_style = tree.get(btn_id).unwrap().style().unwrap();
    let label_style = tree.get(label_id).unwrap().style().unwrap();

    assert_eq!(btn_style.background_color, Some(custom_bg));
    assert_eq!(
        btn_style.border.map(|b| (b.width, b.color)),
        Some((2.0, custom_border))
    );
    assert_eq!(
        btn_style
            .states
            .as_ref()
            .and_then(|s| s.hovered.background_color),
        Some(custom_hover)
    );
    assert_eq!(label_style.color, Some(custom_fg));
}

#[test]
fn responsive_form_section_uses_grid_auto_fit_with_zero_min_width() {
    struct ResponsiveFormHost;
    impl Component for ResponsiveFormHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::component(
                FormSection::new()
                    .responsive_columns(160.0)
                    .row(FormRow::new("First", |_| WidgetNode::text("A")))
                    .row(FormRow::new("Second", |_| WidgetNode::text("B"))),
            )
        }
    }

    let h = UiTestHarness::mount(ResponsiveFormHost, Size::new(400.0, 200.0));
    let first_id = find_widget_by_text(&h, "First");
    let second_id = find_widget_by_text(&h, "Second");
    let y_wide_1 = h.layout().geometry(first_id).unwrap().rect.y;
    let y_wide_2 = h.layout().geometry(second_id).unwrap().rect.y;
    assert_eq!(
        y_wide_1, y_wide_2,
        "400px viewport with 160px auto-fit tracks must place two FormRows side by side"
    );

    let h_narrow = UiTestHarness::mount(ResponsiveFormHost, Size::new(200.0, 200.0));
    let first_narrow = find_widget_by_text(&h_narrow, "First");
    let second_narrow = find_widget_by_text(&h_narrow, "Second");
    let y_narrow_1 = h_narrow.layout().geometry(first_narrow).unwrap().rect.y;
    let y_narrow_2 = h_narrow.layout().geometry(second_narrow).unwrap().rect.y;
    assert!(
        y_narrow_2 > y_narrow_1,
        "200px viewport with 160px auto-fit tracks must wrap second FormRow onto next row"
    );
}

#[test]
fn date_picker_calendar_day_focus_keeps_zero_layout_shift() {
    struct PickerHost {
        date: Signal<SimpleDate>,
        open: Signal<bool>,
    }
    impl Component for PickerHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::component(
                DatePicker::new(self.date)
                    .open_signal(self.open)
                    .width(200.0),
            )
        }
    }

    let mut h = UiTestHarness::mount(
        PickerHost {
            date: signal(SimpleDate::new(2027, 1, 15)),
            open: signal(true),
        },
        Size::new(360.0, 360.0),
    );

    let day_15_btn = parent_of(&h, find_widget_by_text(&h, "15"));
    let day_16_btn = parent_of(&h, find_widget_by_text(&h, "16"));
    let baseline_16 = h.layout().geometry(day_16_btn).unwrap().rect;

    let _ = h.runtime_mut().set_focus(Some(day_15_btn));
    h.update();
    assert_eq!(
        h.layout().geometry(day_16_btn).unwrap().rect,
        baseline_16,
        "focusing CalendarDayButton must keep constant border width and zero sibling shift"
    );

    let _ = h.runtime_mut().set_focus(Some(day_16_btn));
    h.update();
    assert_eq!(
        h.layout().geometry(day_16_btn).unwrap().rect,
        baseline_16,
        "focusing target CalendarDayButton itself must preserve identical Rect"
    );
}
