use ironside_core::a11y::{
    AccessibilityPreferences, ForcedColorPalette, HIGH_CONTRAST_FOCUS_RING_LP,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::style::{Color, FlexLayout, LayoutMode, Style};
use ironside_core::theme::ThemeTokens;
use ironside_engine::layout::{
    Constraints, LayoutTree, MonospaceTextMeasurer, ScaledTextMeasurer, SceneBuilder,
};
use ironside_engine::runtime::Runtime;

struct DynamicTypeScreen;

impl Component for DynamicTypeScreen {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let glass_card = WidgetNode::container(vec![
            WidgetNode::text("Dynamic Type Heading").with_style(Style::empty().font_size(16.0)),
            WidgetNode::text("Body text adapts cleanly at 200% scale.")
                .with_style(Style::empty().font_size(14.0)),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                gap: 6.0,
                ..FlexLayout::column()
            })),
            background_color: Some(Color::rgba(30, 41, 59, 180)),
            backdrop_blur: Some(18.0),
            padding: Some(ironside_core::geometry::Insets::all(12.0)),
            ..Style::default()
        });

        WidgetNode::container(vec![glass_card]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(360.0),
            ..Style::default()
        })
    }
}

#[test]
fn dynamic_type_2x_grows_containers_without_clipping_or_overlap() {
    let base_measurer = MonospaceTextMeasurer::default();
    let mut rt = Runtime::new();
    let root = rt.mount(DynamicTypeScreen);

    // Measure at 1.0x
    let mut layout_1x = LayoutTree::new();
    layout_1x.sync_widget_tree(rt.widget_tree().unwrap());
    layout_1x.compute(Constraints::bounded(360.0, 800.0), &base_measurer);
    let h_1x = layout_1x.geometry(root).unwrap().rect.height;

    // Switch to 2.0x Dynamic Type
    let prefs = AccessibilityPreferences {
        font_scale: 2.0,
        ..AccessibilityPreferences::default()
    };
    rt.set_accessibility_preferences(prefs);
    let scaled_measurer = ScaledTextMeasurer::new(&base_measurer, prefs.clamped_font_scale());
    let mut layout_2x = LayoutTree::new();
    layout_2x.sync_widget_tree(rt.widget_tree().unwrap());
    layout_2x.compute(Constraints::bounded(360.0, 800.0), &scaled_measurer);
    let h_2x = layout_2x.geometry(root).unwrap().rect.height;

    assert!(
        h_2x > h_1x * 1.4,
        "2.0x Dynamic Type must expand elastic container height (1x={h_1x}, 2x={h_2x})"
    );

    let card_id = rt.widget_tree().unwrap().get(root).unwrap().children()[0];
    let text_ids = rt.widget_tree().unwrap().get(card_id).unwrap().children();
    let g0 = layout_2x.geometry(text_ids[0]).unwrap().rect;
    let g1 = layout_2x.geometry(text_ids[1]).unwrap().rect;
    assert!(
        g0.y + g0.height <= g1.y + 0.01,
        "scaled sibling texts must not overlap at 2.0x"
    );

    let scene = SceneBuilder::build_for_runtime_with_measurer(&rt, &layout_2x, &scaled_measurer)
        .expect("scene built");
    let text_sizes: Vec<f32> = scene
        .draw_calls
        .iter()
        .filter_map(|dc| match dc {
            DrawCall::Text { font_size, .. } => Some(*font_size),
            _ => None,
        })
        .collect();
    assert_eq!(text_sizes, vec![32.0, 28.0]);
}

#[test]
fn reduced_transparency_downgrades_blur_and_high_contrast_enforces_2lp_focus_ring() {
    let mut rt = Runtime::new();
    let root = rt.mount(DynamicTypeScreen);
    rt.set_focus(Some(root)).unwrap();
    rt.set_accessibility_preferences(AccessibilityPreferences {
        font_scale: 1.0,
        high_contrast: true,
        forced_colors: Some(ForcedColorPalette::high_contrast_black()),
        reduced_motion: true,
        reduced_transparency: true,
        screen_reader_active: true,
    });

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(
        Constraints::tight(Size::new(360.0, 200.0)),
        &MonospaceTextMeasurer::default(),
    );

    let scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("scene built");
    // Reduced transparency strips backdrop_blur layers and upgrades translucent panel alpha to 255.
    assert!(
        scene.draw_calls.iter().all(
            |dc| !matches!(dc, DrawCall::PushLayer { backdrop_blur, .. } if *backdrop_blur > 0.0)
        ),
        "reduced_transparency must disable backdrop_blur layers"
    );
    let has_opaque_panel = scene.draw_calls.iter().any(|dc| {
        matches!(
            dc,
            DrawCall::Rectangle { color, .. } if color.r == 30 && color.g == 41 && color.b == 59 && color.a == 255
        )
    });
    assert!(
        has_opaque_panel,
        "translucent blurred background must be upgraded to solid opaque fill"
    );

    // Focused node gets >= 2.0 lp high-contrast border.
    let has_hc_focus_border = scene.draw_calls.iter().any(|dc| {
        matches!(
            dc,
            DrawCall::Rectangle { border: Some(b), .. } if b.width >= HIGH_CONTRAST_FOCUS_RING_LP
        )
    });
    assert!(
        has_hc_focus_border,
        "high-contrast mode must enforce >= 2.0 lp focus ring border"
    );

    // ThemeTokens forced-colors resolution produces exact host palette colors.
    let resolved = ThemeTokens::dark().with_accessibility(rt.accessibility_preferences(), true);
    assert_eq!(resolved.surface_canvas, Color::rgb(0, 0, 0));
    assert_eq!(resolved.text_primary, Color::rgb(255, 255, 255));
}
