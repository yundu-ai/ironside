//! Pure-data design tokens and theme mode definitions for runtime theme switching (ADR-006, issue 33).

use crate::style::Color;

/// User-selected theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
    System,
}

/// Operating-system color scheme reported by the host platform when [`ThemeMode::System`] is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
    /// Built-in dark design token palette.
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
            accent_primary: Color::rgb(59, 130, 246),
            accent_hover: Color::rgb(37, 99, 235),
            accent_active: Color::rgb(29, 78, 216),
            status_success: Color::rgb(34, 197, 94),
            status_warning: Color::rgb(245, 158, 11),
            status_danger: Color::rgb(239, 68, 68),
            disabled_bg: Color::rgb(71, 85, 105),
        }
    }

    /// Built-in light design token palette.
    pub const fn light() -> Self {
        Self {
            surface_canvas: Color::rgb(248, 250, 252),
            surface_panel: Color::rgb(255, 255, 255),
            surface_control: Color::rgb(226, 232, 240),
            surface_popup: Color::rgb(255, 255, 255),
            text_primary: Color::rgb(15, 23, 42),
            text_muted: Color::rgb(100, 116, 139),
            text_title: Color::rgb(2, 6, 23),
            text_on_accent: Color::rgb(255, 255, 255),
            border_normal: Color::rgb(148, 163, 184),
            border_focus: Color::rgb(37, 99, 235),
            accent_primary: Color::rgb(37, 99, 235),
            accent_hover: Color::rgb(29, 78, 216),
            accent_active: Color::rgb(30, 64, 175),
            status_success: Color::rgb(22, 163, 74),
            status_warning: Color::rgb(217, 119, 6),
            status_danger: Color::rgb(220, 38, 38),
            disabled_bg: Color::rgb(203, 213, 225),
        }
    }

    /// Resolves the active palette for `mode` and host `system` scheme.
    pub const fn for_mode(mode: ThemeMode, system: SystemColorScheme) -> Self {
        match mode {
            ThemeMode::Light => Self::light(),
            ThemeMode::Dark => Self::dark(),
            ThemeMode::System => match system {
                SystemColorScheme::Light => Self::light(),
                SystemColorScheme::Dark => Self::dark(),
            },
        }
    }
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self::dark()
    }
}
