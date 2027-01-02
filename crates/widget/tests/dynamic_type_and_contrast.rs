use ironside_core::a11y::{
    AccessibilityPreferences, ForcedColorPalette, HIGH_CONTRAST_FOCUS_RING_LP,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::i18n::{
    BuiltinLocaleFormatter, DateParts, DateTimeParts, ListStyle, LocaleFormatter, LocaleId,
    RelativeTimeUnit,
};
use ironside_core::style::{FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_core::text::TextEditor;
use ironside_engine::layout::{LayoutTree, ScaledTextMeasurer, TextLayoutMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::signal;
use ironside_widget::theme::{
    current_accessibility_preferences, current_theme_tokens, set_accessibility_preferences,
    set_theme_mode,
};
use ironside_widget::{Button, Checkbox, Select, SelectOption, Switch, TextInput, ThemeMode};

struct ElasticControlsPage {
    checked: ironside_reactivity::Signal<bool>,
    toggled: ironside_reactivity::Signal<bool>,
    selected: ironside_reactivity::Signal<String>,
    editor: ironside_reactivity::Signal<TextEditor>,
}

impl Component for ElasticControlsPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(Button::new("Save Changes")),
            WidgetNode::component(Checkbox::new("Enable alerts", self.checked)),
            WidgetNode::component(Switch::new("Dark mode", self.toggled)),
            WidgetNode::component(TextInput::new(self.editor).placeholder("Name")),
            WidgetNode::component(Select::new(
                vec![
                    SelectOption::new("a", "Option Alpha"),
                    SelectOption::new("b", "Option Beta"),
                ],
                self.selected,
            )),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 8.0,
                ..FlexLayout::default()
            })),
            width: Some(360.0),
            ..Style::empty()
        })
    }
}

#[test]
fn dynamic_type_2x_grows_standard_controls_without_clipping_or_sibling_overlap() {
    set_theme_mode(ThemeMode::Dark);
    set_accessibility_preferences(AccessibilityPreferences::default());

    let make_page = || ElasticControlsPage {
        checked: signal(true),
        toggled: signal(false),
        selected: signal("a".to_string()),
        editor: signal(TextEditor::new()),
    };

    let mut rt_1x = Runtime::new();
    rt_1x.mount(make_page());
    let mut lay_1x = LayoutTree::new();
    lay_1x.sync_widget_tree(rt_1x.widget_tree().unwrap());
    let base_measurer = TextLayoutMeasurer::active();
    lay_1x.compute(Size::new(400.0, 600.0), &base_measurer);
    let root_1x = rt_1x.widget_tree().unwrap().root();
    let btn_1x_h = lay_1x.geometry(root_1x.children()[0]).unwrap().rect.height;

    set_accessibility_preferences(AccessibilityPreferences {
        font_scale: 2.0,
        high_contrast: true,
        forced_colors: Some(ForcedColorPalette::high_contrast_black()),
        reduced_motion: true,
        reduced_transparency: true,
        screen_reader_active: false,
    });
    assert_eq!(
        current_accessibility_preferences().clamped_font_scale(),
        2.0
    );
    assert!(current_accessibility_preferences().focus_ring_width() >= HIGH_CONTRAST_FOCUS_RING_LP);
    assert!(current_accessibility_preferences().should_disable_blur());
    let hc_tokens = current_theme_tokens();
    assert_eq!(
        hc_tokens.surface_canvas,
        ForcedColorPalette::high_contrast_black().canvas
    );

    let mut rt_2x = Runtime::new();
    rt_2x.mount(make_page());
    let mut lay_2x = LayoutTree::new();
    lay_2x.sync_widget_tree(rt_2x.widget_tree().unwrap());
    let scaled_measurer = ScaledTextMeasurer::new(&base_measurer, 2.0);
    lay_2x.compute(Size::new(400.0, 800.0), &scaled_measurer);
    let children_2x = rt_2x.widget_tree().unwrap().root().children().to_vec();
    let btn_2x_h = lay_2x.geometry(children_2x[0]).unwrap().rect.height;
    assert!(
        btn_2x_h > btn_1x_h * 1.4,
        "2.0x Dynamic Type button height ({btn_2x_h}) must grow substantially over 1.0x ({btn_1x_h})"
    );

    // Verify strict non-overlapping vertical layout at 2.0x font scale.
    let mut prev_bottom = -1.0_f32;
    for child in children_2x {
        let r = lay_2x.geometry(child).unwrap().rect;
        assert!(r.height > 0.0 && r.width > 0.0);
        assert!(
            r.y + 0.5 >= prev_bottom,
            "sibling overlap detected at 2.0x Dynamic Type: y={} < prev_bottom={prev_bottom}",
            r.y
        );
        prev_bottom = r.y + r.height;
    }

    set_accessibility_preferences(AccessibilityPreferences::default());
}

#[test]
fn locale_formatter_formats_decimal_currency_percent_date_relative_and_list_across_locales() {
    let fmt = BuiltinLocaleFormatter::new();
    let en = LocaleId::new("en-US");
    let de = LocaleId::new("de-DE");
    let zh = LocaleId::new("zh-CN");
    let ar = LocaleId::new("ar-SA");

    assert_eq!(fmt.format_decimal(&en, 12345.67, 2), "12,345.67");
    assert_eq!(fmt.format_decimal(&de, 12345.67, 2), "12.345,67");
    assert!(fmt.format_currency(&en, 99.5, "USD").contains('$'));
    assert!(fmt.format_currency(&de, 99.5, "EUR").contains('€'));
    assert!(fmt.format_currency(&zh, 99.5, "CNY").contains('¥'));
    assert!(fmt.format_percent(&en, 0.256, 1).contains("25.6"));
    assert!(!fmt.format_percent(&ar, 0.5, 0).is_empty());

    let d = DateParts {
        year: 2026,
        month: 12,
        day: 27,
    };
    assert!(fmt.format_date(&en, d).contains("2026"));
    assert!(fmt.format_date(&zh, d).contains("2026"));
    let dt = DateTimeParts {
        date: d,
        hour: 9,
        minute: 5,
        second: 0,
    };
    assert!(fmt.format_datetime(&en, dt).contains("09:05"));
    assert!(
        !fmt.format_relative_time(&en, -3, RelativeTimeUnit::Minute)
            .is_empty()
    );
    assert!(
        !fmt.format_relative_time(&zh, 2, RelativeTimeUnit::Day)
            .is_empty()
    );
    let joined = fmt.format_list(&en, &["Apple", "Banana", "Cherry"], ListStyle::And);
    assert!(joined.contains("Apple") && joined.contains("Cherry"));
}
