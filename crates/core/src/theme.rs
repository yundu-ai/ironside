//! Pure-data design tokens and theme mode definitions for runtime theme switching (ADR-006, issue 33).

use serde::{Deserialize, Serialize};

use crate::style::Color;

/// User-selected theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
    System,
}

/// Operating-system color scheme reported by the host platform when [`ThemeMode::System`] is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SystemColorScheme {
    Light,
    #[default]
    Dark,
}

/// Semantic color design tokens consumed by controls and `semantic_surface` renderers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeTokens {
    pub surface_canvas: Color,
    pub surface_panel: Color,
    pub surface_control: Color,
    pub surface_popup: Color,
    pub text_primary: Color,
    pub text_muted: Color,
    pub text_title: Color,
    pub text_on_accent: Color,
    pub border_normal: Color,
    pub border_focus: Color,
    pub accent_primary: Color,
    pub accent_hover: Color,
    pub accent_active: Color,
    pub status_success: Color,
    pub status_warning: Color,
    pub status_danger: Color,
    pub disabled_bg: Color,
}

impl ThemeTokens {
    /// Built-in dark design token palette (WCAG 2.2 AA compliant contrast across text and controls).
    pub const fn dark() -> Self {
        Self {
            surface_canvas: Color::rgb(15, 23, 42),
            surface_panel: Color::rgb(24, 34, 52),
            surface_control: Color::rgb(30, 41, 59),
            surface_popup: Color::rgb(15, 23, 42),
            text_primary: Color::rgb(241, 245, 249),
            text_muted: Color::rgb(148, 163, 184),
            text_title: Color::rgb(248, 250, 252),
            text_on_accent: Color::rgb(255, 255, 255),
            border_normal: Color::rgb(100, 116, 139),
            border_focus: Color::rgb(96, 165, 250),
            accent_primary: Color::rgb(37, 99, 235),
            accent_hover: Color::rgb(29, 78, 216),
            accent_active: Color::rgb(30, 64, 175),
            status_success: Color::rgb(21, 128, 61),
            status_warning: Color::rgb(180, 83, 9),
            status_danger: Color::rgb(185, 28, 28),
            disabled_bg: Color::rgb(71, 85, 105),
        }
    }

    /// Built-in light design token palette (WCAG 2.2 AA compliant contrast across text and controls).
    pub const fn light() -> Self {
        Self {
            surface_canvas: Color::rgb(248, 250, 252),
            surface_panel: Color::rgb(255, 255, 255),
            surface_control: Color::rgb(226, 232, 240),
            surface_popup: Color::rgb(255, 255, 255),
            text_primary: Color::rgb(15, 23, 42),
            text_muted: Color::rgb(71, 85, 105),
            text_title: Color::rgb(2, 6, 23),
            text_on_accent: Color::rgb(255, 255, 255),
            border_normal: Color::rgb(100, 116, 139),
            border_focus: Color::rgb(37, 99, 235),
            accent_primary: Color::rgb(37, 99, 235),
            accent_hover: Color::rgb(29, 78, 216),
            accent_active: Color::rgb(30, 64, 175),
            status_success: Color::rgb(21, 128, 61),
            status_warning: Color::rgb(180, 83, 9),
            status_danger: Color::rgb(185, 28, 28),
            disabled_bg: Color::rgb(203, 213, 225),
        }
    }

    /// Built-in high-contrast dark palette (WCAG AAA contrast & vivid focus rings, ADR-0040 §2).
    pub const fn high_contrast_dark() -> Self {
        Self {
            surface_canvas: Color::rgb(0, 0, 0),
            surface_panel: Color::rgb(10, 10, 10),
            surface_control: Color::rgb(18, 18, 18),
            surface_popup: Color::rgb(0, 0, 0),
            text_primary: Color::rgb(255, 255, 255),
            text_muted: Color::rgb(226, 232, 240),
            text_title: Color::rgb(255, 255, 255),
            text_on_accent: Color::rgb(0, 0, 0),
            border_normal: Color::rgb(255, 255, 255),
            border_focus: Color::rgb(255, 230, 0),
            accent_primary: Color::rgb(56, 229, 255),
            accent_hover: Color::rgb(125, 243, 255),
            accent_active: Color::rgb(255, 230, 0),
            status_success: Color::rgb(74, 255, 128),
            status_warning: Color::rgb(255, 230, 0),
            status_danger: Color::rgb(255, 102, 102),
            disabled_bg: Color::rgb(64, 64, 64),
        }
    }

    /// Built-in high-contrast light palette (WCAG AAA contrast & vivid focus rings, ADR-0040 §2).
    pub const fn high_contrast_light() -> Self {
        Self {
            surface_canvas: Color::rgb(255, 255, 255),
            surface_panel: Color::rgb(255, 255, 255),
            surface_control: Color::rgb(245, 245, 245),
            surface_popup: Color::rgb(255, 255, 255),
            text_primary: Color::rgb(0, 0, 0),
            text_muted: Color::rgb(24, 24, 27),
            text_title: Color::rgb(0, 0, 0),
            text_on_accent: Color::rgb(255, 255, 255),
            border_normal: Color::rgb(0, 0, 0),
            border_focus: Color::rgb(0, 0, 180),
            accent_primary: Color::rgb(0, 0, 180),
            accent_hover: Color::rgb(0, 0, 140),
            accent_active: Color::rgb(0, 0, 100),
            status_success: Color::rgb(0, 100, 0),
            status_warning: Color::rgb(140, 80, 0),
            status_danger: Color::rgb(180, 0, 0),
            disabled_bg: Color::rgb(200, 200, 200),
        }
    }

    /// Builds a palette directly from an OS `forced-colors` theme.
    pub const fn from_forced_colors(fc: crate::a11y::ForcedColorPalette) -> Self {
        Self {
            surface_canvas: fc.canvas,
            surface_panel: fc.canvas,
            surface_control: fc.button_face,
            surface_popup: fc.canvas,
            text_primary: fc.text,
            text_muted: fc.text,
            text_title: fc.text,
            text_on_accent: fc.highlight_text,
            border_normal: fc.border,
            border_focus: fc.highlight,
            accent_primary: fc.highlight,
            accent_hover: fc.link,
            accent_active: fc.highlight,
            status_success: fc.highlight,
            status_warning: fc.link,
            status_danger: fc.highlight,
            disabled_bg: fc.button_face,
        }
    }

    /// Applies host [`AccessibilityPreferences`] (forced-colors and high-contrast overrides).
    pub const fn with_accessibility(
        self,
        prefs: crate::a11y::AccessibilityPreferences,
        is_dark: bool,
    ) -> Self {
        if let Some(fc) = prefs.forced_colors {
            Self::from_forced_colors(fc)
        } else if prefs.high_contrast {
            if is_dark {
                Self::high_contrast_dark()
            } else {
                Self::high_contrast_light()
            }
        } else {
            self
        }
    }

    /// Resolves the active palette for `mode` and host `system` scheme.
    pub const fn for_mode(mode: ThemeMode, system: SystemColorScheme) -> Self {
        ThemePalette::builtin().for_mode(mode, system)
    }
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self::dark()
    }
}

/// Paired light and dark [`ThemeTokens`] resolved dynamically across `Light`, `Dark`, and `System`
/// theme modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub light: ThemeTokens,
    pub dark: ThemeTokens,
}

impl ThemePalette {
    pub const fn new(light: ThemeTokens, dark: ThemeTokens) -> Self {
        Self { light, dark }
    }

    pub const fn builtin() -> Self {
        Self {
            light: ThemeTokens::light(),
            dark: ThemeTokens::dark(),
        }
    }

    pub const fn for_mode(&self, mode: ThemeMode, system: SystemColorScheme) -> ThemeTokens {
        match mode {
            ThemeMode::Light => self.light,
            ThemeMode::Dark => self.dark,
            ThemeMode::System => match system {
                SystemColorScheme::Light => self.light,
                SystemColorScheme::Dark => self.dark,
            },
        }
    }
}

impl Default for ThemePalette {
    fn default() -> Self {
        Self::builtin()
    }
}
