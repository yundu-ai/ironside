//! Unified `WindowInsets`, `SafeAreaInsets`, and `KeyboardInsets` contracts across
//! iOS, Android, HarmonyOS, and desktop platforms.

use serde::{Deserialize, Serialize};

use crate::geometry::Insets;

const ZERO_INSETS: Insets = Insets {
    top: 0.0,
    right: 0.0,
    bottom: 0.0,
    left: 0.0,
};

#[inline]
fn sanitize_non_negative(value: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

#[inline]
fn sanitize_insets(insets: Insets) -> Insets {
    Insets::new(
        sanitize_non_negative(insets.top),
        sanitize_non_negative(insets.right),
        sanitize_non_negative(insets.bottom),
        sanitize_non_negative(insets.left),
    )
}

#[inline]
fn max_insets(a: Insets, b: Insets) -> Insets {
    Insets::new(
        a.top.max(b.top),
        a.right.max(b.right),
        a.bottom.max(b.bottom),
        a.left.max(b.left),
    )
}

/// Safe-area insets in logical pixels (status bar, notch/cutout, home indicator, navigation bar).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SafeAreaInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl SafeAreaInsets {
    /// Zero safe-area insets.
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0, 0.0);

    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// Clamps NaN/negative values to `0.0`.
    pub fn sanitized(self) -> Self {
        Self {
            top: sanitize_non_negative(self.top),
            right: sanitize_non_negative(self.right),
            bottom: sanitize_non_negative(self.bottom),
            left: sanitize_non_negative(self.left),
        }
    }

    /// Converts into [`Insets`].
    pub const fn to_insets(self) -> Insets {
        Insets {
            top: self.top,
            right: self.right,
            bottom: self.bottom,
            left: self.left,
        }
    }

    /// Total horizontal safe-area inset (`left + right`).
    pub fn horizontal(self) -> f32 {
        self.left + self.right
    }

    /// Total vertical safe-area inset (`top + bottom`).
    pub fn vertical(self) -> f32 {
        self.top + self.bottom
    }
}

impl From<Insets> for SafeAreaInsets {
    fn from(v: Insets) -> Self {
        Self::new(v.top, v.right, v.bottom, v.left)
    }
}

impl From<SafeAreaInsets> for Insets {
    fn from(v: SafeAreaInsets) -> Self {
        v.to_insets()
    }
}

/// Soft-keyboard (IME) inset occupancy and transition metadata.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct KeyboardInsets {
    /// Logical edge insets occupied by the soft keyboard (typically `bottom`).
    pub insets: Insets,
    /// Whether the soft keyboard is currently visible or animating in.
    pub visible: bool,
    /// Normalized animation progress in `[0.0, 1.0]`.
    pub animation_progress: f32,
    /// Platform keyboard transition duration in milliseconds (0 when instant/unknown).
    pub animation_duration_ms: u32,
}

impl KeyboardInsets {
    /// Hidden soft keyboard with zero insets.
    pub const HIDDEN: Self = Self {
        insets: ZERO_INSETS,
        visible: false,
        animation_progress: 0.0,
        animation_duration_ms: 0,
    };

    /// Creates a visible bottom keyboard inset with the given logical height.
    pub fn bottom(height: f32) -> Self {
        let h = sanitize_non_negative(height);
        Self {
            insets: Insets::new(0.0, 0.0, h, 0.0),
            visible: h > 0.0,
            animation_progress: if h > 0.0 { 1.0 } else { 0.0 },
            animation_duration_ms: 0,
        }
    }

    /// Returns the sanitized bottom keyboard height in logical pixels.
    pub fn height(&self) -> f32 {
        sanitize_non_negative(self.insets.bottom)
    }

    /// Clamps invalid numeric values.
    pub fn sanitized(self) -> Self {
        let insets = sanitize_insets(self.insets);
        let progress = if self.animation_progress.is_finite() {
            self.animation_progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            insets,
            visible: self.visible && (insets.bottom > 0.0 || insets.top > 0.0),
            animation_progress: progress,
            animation_duration_ms: self.animation_duration_ms,
        }
    }
}

/// Complete decomposition of system window edge insets across mobile and desktop platforms.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WindowInsets {
    /// System status bar occupancy (top on phones/tablets).
    pub status_bar: Insets,
    /// Android / HarmonyOS system navigation bar occupancy.
    pub navigation_bar: Insets,
    /// iOS / HarmonyOS bottom home gesture indicator bar occupancy.
    pub home_indicator: Insets,
    /// Hardware display cutout (notch, Dynamic Island, punch-hole camera).
    pub display_cutout: Insets,
    /// System edge-swipe gesture exclusion zones.
    pub system_gestures: Insets,
    /// Soft keyboard (IME) occupancy and animation state.
    pub keyboard: KeyboardInsets,
    /// Desktop custom title-bar / window caption occupancy.
    pub caption_bar: Insets,
}

impl WindowInsets {
    /// Zero window insets on all edges.
    pub const ZERO: Self = Self {
        status_bar: ZERO_INSETS,
        navigation_bar: ZERO_INSETS,
        home_indicator: ZERO_INSETS,
        display_cutout: ZERO_INSETS,
        system_gestures: ZERO_INSETS,
        keyboard: KeyboardInsets::HIDDEN,
        caption_bar: ZERO_INSETS,
    };

    /// Builds a [`WindowInsets`] from legacy aggregate [`SafeAreaInsets`].
    pub fn from_safe_area(safe: SafeAreaInsets) -> Self {
        let s = safe.sanitized();
        Self {
            status_bar: Insets::new(s.top, 0.0, 0.0, 0.0),
            home_indicator: Insets::new(0.0, 0.0, s.bottom, 0.0),
            display_cutout: Insets::new(0.0, s.right, 0.0, s.left),
            ..Self::ZERO
        }
    }

    /// Sanitizes every inset component against NaN or negative values.
    pub fn sanitized(self) -> Self {
        Self {
            status_bar: sanitize_insets(self.status_bar),
            navigation_bar: sanitize_insets(self.navigation_bar),
            home_indicator: sanitize_insets(self.home_indicator),
            display_cutout: sanitize_insets(self.display_cutout),
            system_gestures: sanitize_insets(self.system_gestures),
            keyboard: self.keyboard.sanitized(),
            caption_bar: sanitize_insets(self.caption_bar),
        }
    }

    /// Computes aggregate [`SafeAreaInsets`] as the per-edge maximum of status bar,
    /// navigation bar, home indicator, display cutout, and desktop caption bar.
    pub fn safe_area(&self) -> SafeAreaInsets {
        let s = self.sanitized();
        let agg = max_insets(
            max_insets(s.status_bar, s.navigation_bar),
            max_insets(
                max_insets(s.home_indicator, s.display_cutout),
                s.caption_bar,
            ),
        );
        SafeAreaInsets::from(agg)
    }

    /// Computes effective content avoidance insets, combining [`Self::safe_area`] with
    /// active [`KeyboardInsets`].
    pub fn effective_content_insets(&self) -> Insets {
        let s = self.sanitized();
        max_insets(s.safe_area().to_insets(), s.keyboard.insets)
    }
}
