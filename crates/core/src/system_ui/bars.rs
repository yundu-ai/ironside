//! System bars (`StatusBar` / `NavigationBar` / `HomeIndicator`), `EdgeToEdge`,
//! desktop `WindowDecorations` / `TitleBar`, and `SystemAppearance` contracts.

use serde::{Deserialize, Serialize};

use crate::geometry::Insets;
use crate::style::Color;
use crate::theme::SystemColorScheme;

/// Foreground icon/text contrast style for system status and navigation bars.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SystemBarStyle {
    /// Follow the active [`SystemColorScheme`].
    #[default]
    Auto,
    /// Light icons/text intended for dark backgrounds.
    LightContent,
    /// Dark icons/text intended for light backgrounds.
    DarkContent,
}

/// Edge-to-edge layout policy controlling how app content flows under system bars.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EdgeToEdgeMode {
    /// Keep app content inset away from system bars.
    #[default]
    Disabled,
    /// Allow app content to draw behind translucent system bars while reporting `WindowInsets`.
    Enabled,
    /// Full-screen immersive mode hiding transient system bars until edge swipe.
    Immersive,
}

/// Unified declarative configuration for mobile and tablet system bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SystemBarsConfig {
    pub status_bar_visible: bool,
    pub status_bar_style: SystemBarStyle,
    pub navigation_bar_visible: bool,
    pub navigation_bar_style: SystemBarStyle,
    pub home_indicator_auto_hidden: bool,
    pub edge_to_edge: EdgeToEdgeMode,
}

impl Default for SystemBarsConfig {
    fn default() -> Self {
        Self {
            status_bar_visible: true,
            status_bar_style: SystemBarStyle::Auto,
            navigation_bar_visible: true,
            navigation_bar_style: SystemBarStyle::Auto,
            home_indicator_auto_hidden: false,
            edge_to_edge: EdgeToEdgeMode::Disabled,
        }
    }
}

impl SystemBarsConfig {
    /// Preset for modern edge-to-edge apps drawing under translucent system chrome.
    pub const fn edge_to_edge() -> Self {
        Self {
            status_bar_visible: true,
            status_bar_style: SystemBarStyle::Auto,
            navigation_bar_visible: true,
            navigation_bar_style: SystemBarStyle::Auto,
            home_indicator_auto_hidden: false,
            edge_to_edge: EdgeToEdgeMode::Enabled,
        }
    }

    /// Preset for full-screen immersive media / canvas experiences.
    pub const fn immersive() -> Self {
        Self {
            status_bar_visible: false,
            status_bar_style: SystemBarStyle::LightContent,
            navigation_bar_visible: false,
            navigation_bar_style: SystemBarStyle::LightContent,
            home_indicator_auto_hidden: true,
            edge_to_edge: EdgeToEdgeMode::Immersive,
        }
    }
}

/// Desktop window title-bar integration mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TitleBarMode {
    /// Standard OS-drawn window title bar.
    #[default]
    Standard,
    /// Extend client content into the title-bar area while keeping native traffic-light / caption buttons.
    ExtendedContent,
    /// Hide the OS title bar completely (frameless / custom chrome).
    Hidden,
}

/// Desktop window border, caption bar, and drag-strip configuration.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WindowDecorations {
    pub visible: bool,
    pub title_bar: TitleBarMode,
    pub title_bar_height: f32,
    pub draggable_strip_height: f32,
    /// Reserved inset occupied by native window control buttons (e.g. macOS traffic lights).
    pub system_buttons_inset: Insets,
}

impl Default for WindowDecorations {
    fn default() -> Self {
        Self {
            visible: true,
            title_bar: TitleBarMode::Standard,
            title_bar_height: 28.0,
            draggable_strip_height: 28.0,
            system_buttons_inset: Insets::new(0.0, 0.0, 0.0, 0.0),
        }
    }
}

/// Unified OS visual appearance snapshot (color scheme, accent, contrast, motion, font scale).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SystemAppearance {
    pub color_scheme: SystemColorScheme,
    pub accent_color: Option<Color>,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    pub reduced_transparency: bool,
    pub font_scale: f32,
}

impl Default for SystemAppearance {
    fn default() -> Self {
        Self {
            color_scheme: SystemColorScheme::Light,
            accent_color: None,
            high_contrast: false,
            reduced_motion: false,
            reduced_transparency: false,
            font_scale: 1.0,
        }
    }
}
