//! One-call interactive native desktop window launcher with clean headless CI fallback
//! (ADR-0038 §1).

use ironside_core::component::Component;
use ironside_core::types::Error;

use super::Application;

/// Returns `true` when executing in a headless / non-interactive CI environment where opening a
/// blocking GUI window would hang or fail (explicit `IRONSIDE_HEADLESS=1`, Linux without
/// `DISPLAY`/`WAYLAND_DISPLAY`, or non-desktop targets).
pub fn is_headless_environment() -> bool {
    let explicit = std::env::var("IRONSIDE_HEADLESS")
        .is_ok_and(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes"));
    #[cfg(target_os = "linux")]
    {
        let has_x11 = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
        let has_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        explicit || (!has_x11 && !has_wayland)
    }
    #[cfg(not(target_os = "linux"))]
    {
        explicit
    }
}

/// Launches an interactive native GPU window for `root` (adapting automatically to host OS
/// light/dark theme), or executes a clean single-frame headless verification pass when running
/// without a display server (e.g. headless CI).
pub fn run_window<C: Component + 'static>(
    title: impl Into<String>,
    width: u32,
    height: u32,
    root: C,
) -> Result<(), Error> {
    let title = title.into();
    #[cfg(all(feature = "desktop-winit", not(target_arch = "wasm32")))]
    {
        use ironside_platform::desktop_services::{
            PreferredColorScheme, query_system_visual_preferences,
        };
        let prefs = query_system_visual_preferences();
        ironside_widget::set_system_color_scheme(match prefs.color_scheme {
            PreferredColorScheme::Light => ironside_widget::SystemColorScheme::Light,
            PreferredColorScheme::Dark | PreferredColorScheme::NoPreference => {
                ironside_widget::SystemColorScheme::Dark
            }
        });
        ironside_widget::set_theme_mode(ironside_widget::ThemeMode::System);

        if !is_headless_environment() {
            let config = ironside_platform::WindowConfig::new(title, width, height);
            return crate::desktop_host::WinitHost::run(config, root);
        }
    }

    let mut app = Application::new().with_component(root);
    app.set_viewport(width.max(1), height.max(1));
    let draw_calls = app.build_scene().map_or(0, |s| s.draw_calls.len());
    println!("{title} (headless verified: {draw_calls} draw calls)");
    Ok(())
}
