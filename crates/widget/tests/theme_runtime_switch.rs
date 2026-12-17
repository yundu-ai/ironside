use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::style::Color;
use ironside_reactivity::Signal;
use ironside_widget::{
    Checkbox, SystemColorScheme, ThemeMode, ThemeTokens, UiTestHarness, set_custom_theme,
    set_system_color_scheme, set_theme_mode,
};

fn rect_colors(harness: &UiTestHarness) -> Vec<Color> {
    harness
        .scene()
        .draw_calls
        .into_iter()
        .filter_map(|dc| match dc {
            DrawCall::Rectangle { color, .. } => Some(color),
            _ => None,
        })
        .collect()
}

fn text_colors(harness: &UiTestHarness) -> Vec<Color> {
    harness
        .scene()
        .draw_calls
        .into_iter()
        .filter_map(|dc| match dc {
            DrawCall::Text { color, .. } => Some(color),
            _ => None,
        })
        .collect()
}

#[test]
fn runtime_theme_switch_updates_render_scene_colors_for_dark_light_system_and_custom() {
    set_theme_mode(ThemeMode::Dark);
    let checked = Signal::new(false);
    let mut harness =
        UiTestHarness::mount(Checkbox::new("Enable TLS", checked), Size::new(240.0, 60.0));

    // 1. Dark theme tokens
    assert!(rect_colors(&harness).contains(&ThemeTokens::dark().surface_control));
    assert!(text_colors(&harness).contains(&ThemeTokens::dark().text_primary));

    // 2. Switch to Light theme -> reactive rebuild updates RenderScene colors immediately.
    set_theme_mode(ThemeMode::Light);
    harness.update();
    assert!(rect_colors(&harness).contains(&ThemeTokens::light().surface_control));
    assert!(text_colors(&harness).contains(&ThemeTokens::light().text_primary));

    // 3. System mode follows host SystemColorScheme dynamically.
    set_system_color_scheme(SystemColorScheme::Dark);
    set_theme_mode(ThemeMode::System);
    harness.update();
    assert!(rect_colors(&harness).contains(&ThemeTokens::dark().surface_control));

    set_system_color_scheme(SystemColorScheme::Light);
    harness.update();
    assert!(rect_colors(&harness).contains(&ThemeTokens::light().surface_control));

    // 4. Custom theme tokens override palette immediately.
    let mut custom = ThemeTokens::dark();
    custom.surface_control = Color::rgb(12, 34, 56);
    set_custom_theme(custom);
    harness.update();
    assert!(rect_colors(&harness).contains(&Color::rgb(12, 34, 56)));

    // Restore default dark mode for subsequent tests.
    set_theme_mode(ThemeMode::Dark);
}
