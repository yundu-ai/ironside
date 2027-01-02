use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::style::Color;
use ironside_reactivity::Signal;
use ironside_widget::{
    Checkbox, SystemColorScheme, ThemeMode, ThemePalette, ThemeTokens, UiTestHarness,
    clear_custom_theme_palette, set_custom_theme, set_custom_theme_palette,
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

#[test]
fn custom_theme_palette_switches_with_light_dark_and_system_color_scheme() {
    let mut forest_light = ThemeTokens::light();
    forest_light.surface_control = Color::rgb(235, 244, 236);
    let mut forest_dark = ThemeTokens::dark();
    forest_dark.surface_control = Color::rgb(22, 42, 30);

    set_custom_theme_palette(ThemePalette::new(forest_light, forest_dark));
    set_theme_mode(ThemeMode::Dark);

    let checked = Signal::new(false);
    let mut harness =
        UiTestHarness::mount(Checkbox::new("Forest", checked), Size::new(240.0, 60.0));
    assert!(rect_colors(&harness).contains(&forest_dark.surface_control));

    // Switching mode preserves the registered custom palette.
    set_theme_mode(ThemeMode::Light);
    harness.update();
    assert!(rect_colors(&harness).contains(&forest_light.surface_control));

    // System mode follows host SystemColorScheme within the custom palette.
    set_system_color_scheme(SystemColorScheme::Dark);
    set_theme_mode(ThemeMode::System);
    harness.update();
    assert!(rect_colors(&harness).contains(&forest_dark.surface_control));

    set_system_color_scheme(SystemColorScheme::Light);
    harness.update();
    assert!(rect_colors(&harness).contains(&forest_light.surface_control));

    // Explicit single-palette override takes precedence, then clears back to custom palette.
    let mut override_tokens = forest_dark;
    override_tokens.surface_control = Color::rgb(99, 88, 77);
    set_custom_theme(override_tokens);
    harness.update();
    assert!(rect_colors(&harness).contains(&override_tokens.surface_control));

    set_theme_mode(ThemeMode::Dark);
    harness.update();
    assert!(rect_colors(&harness).contains(&forest_dark.surface_control));

    // Clearing the custom palette falls back to built-in tokens.
    clear_custom_theme_palette();
    harness.update();
    assert!(rect_colors(&harness).contains(&ThemeTokens::dark().surface_control));
}
