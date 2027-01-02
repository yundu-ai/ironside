//! Six-platform accessibility and visual preference contracts (ADR-0040 §2).
//!
//! Pure data definitions shared across all six native platforms, Terminal, and headless test
//! harnesses without any OS SDK dependencies.

use serde::{Deserialize, Serialize};

use crate::style::Color;

/// Lower clamp bound for system Dynamic Type / font scaling.
pub const FONT_SCALE_MIN: f32 = 0.8;
/// Upper clamp bound for system Dynamic Type / font scaling.
pub const FONT_SCALE_MAX: f32 = 2.0;
/// Minimum focus indicator width in logical pixels under high-contrast / forced-colors modes.
pub const HIGH_CONTRAST_FOCUS_RING_LP: f32 = 2.0;

/// Host-supplied system palette active under Windows `forced-colors` or equivalent OS modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ForcedColorPalette {
    pub canvas: Color,
    pub text: Color,
    pub link: Color,
    pub button_face: Color,
    pub button_text: Color,
    pub highlight: Color,
    pub highlight_text: Color,
    pub border: Color,
}

impl ForcedColorPalette {
    /// Canonical Windows High Contrast Black preset.
    pub const fn high_contrast_black() -> Self {
        Self {
            canvas: Color::rgb(0, 0, 0),
            text: Color::rgb(255, 255, 255),
            link: Color::rgb(255, 255, 0),
            button_face: Color::rgb(0, 0, 0),
            button_text: Color::rgb(255, 255, 255),
            highlight: Color::rgb(26, 235, 255),
            highlight_text: Color::rgb(0, 0, 0),
            border: Color::rgb(255, 255, 255),
        }
    }

    /// Canonical Windows High Contrast White preset.
    pub const fn high_contrast_white() -> Self {
        Self {
            canvas: Color::rgb(255, 255, 255),
            text: Color::rgb(0, 0, 0),
            link: Color::rgb(0, 0, 159),
            button_face: Color::rgb(255, 255, 255),
            button_text: Color::rgb(0, 0, 0),
            highlight: Color::rgb(55, 0, 110),
            highlight_text: Color::rgb(255, 255, 255),
            border: Color::rgb(0, 0, 0),
        }
    }
}

/// Six-platform unified accessibility preferences injected by the host OS (ADR-0040 §2).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AccessibilityPreferences {
    /// Dynamic Type / system font scaling factor (`0.8..=2.0`, default `1.0`).
    pub font_scale: f32,
    /// Host OS high-contrast mode is enabled.
    pub high_contrast: bool,
    /// Explicit system forced-colors palette (e.g. Windows High Contrast themes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forced_colors: Option<ForcedColorPalette>,
    /// Host OS prefers reduced motion.
    pub reduced_motion: bool,
    /// Host OS prefers reduced transparency (downgrades frosted blur to high-contrast solid fills).
    pub reduced_transparency: bool,
    /// Screen reader (VoiceOver / TalkBack / NVDA / Orca / HarmonyOS ScreenReader) is active.
    /// Gates real-time incremental accessibility tree construction for zero idle overhead.
    pub screen_reader_active: bool,
}

impl Default for AccessibilityPreferences {
    fn default() -> Self {
        Self {
            font_scale: 1.0,
            high_contrast: false,
            forced_colors: None,
            reduced_motion: false,
            reduced_transparency: false,
            screen_reader_active: false,
        }
    }
}

impl AccessibilityPreferences {
    /// Returns `font_scale` sanitized and clamped to `[0.8, 2.0]`.
    pub fn clamped_font_scale(self) -> f32 {
        if self.font_scale.is_finite() {
            self.font_scale.clamp(FONT_SCALE_MIN, FONT_SCALE_MAX)
        } else {
            1.0
        }
    }

    /// Scales a base font size in logical pixels, optionally honoring a per-control maximum cap.
    pub fn scale_font_size(self, base_lp: f32, max_cap_lp: Option<f32>) -> f32 {
        let base = if base_lp.is_finite() && base_lp > 0.0 {
            base_lp
        } else {
            14.0
        };
        let scaled = base * self.clamped_font_scale();
        match max_cap_lp {
            Some(cap) if cap.is_finite() && cap > 0.0 => scaled.min(cap.max(base)),
            _ => scaled,
        }
    }

    /// Returns `true` when frosted backdrop blur should be downgraded to solid high-contrast fills.
    pub const fn should_disable_blur(self) -> bool {
        self.reduced_transparency || self.high_contrast || self.forced_colors.is_some()
    }

    /// Returns `true` when elevated contrast tokens and bold focus indicators should be applied.
    pub const fn is_high_contrast_active(self) -> bool {
        self.high_contrast || self.forced_colors.is_some()
    }

    /// Minimum focus indicator border thickness in logical pixels.
    pub const fn focus_ring_width(self) -> f32 {
        if self.is_high_contrast_active() {
            HIGH_CONTRAST_FOCUS_RING_LP
        } else {
            1.5
        }
    }
}
