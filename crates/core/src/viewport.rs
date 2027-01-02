//! Six-platform adaptive viewport breakpoints (`ViewportClass`) and primary input modality
//! (`InputModality`) environment signals (ADR-0039 §1).

use std::cell::Cell;

use serde::{Deserialize, Serialize};

use crate::geometry::Size;

/// Runtime target platform layout context (ADR-0042 / ADR-0043).
///
/// Distinct from compile-time `#[cfg(target_os = "...")]` native SDK isolation: pure visual and
/// navigation layout adaptation (e.g. yielding bottom chrome to a native iOS tab bar) reads
/// `TargetPlatform` at runtime so a desktop host running `Live Preview` can render 1:1 layouts
/// for iOS, Android, or HarmonyOS devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TargetPlatform {
    MacOS,
    Windows,
    Linux,
    Ios,
    Android,
    HarmonyOS,
    Terminal,
    Headless,
}

impl TargetPlatform {
    /// Returns the compile-time host platform default.
    pub const fn current() -> Self {
        #[cfg(target_os = "ios")]
        {
            Self::Ios
        }
        #[cfg(target_os = "android")]
        {
            Self::Android
        }
        #[cfg(target_env = "ohos")]
        {
            Self::HarmonyOS
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOS
        }
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
        {
            Self::Linux
        }
        #[cfg(not(any(
            target_os = "ios",
            target_os = "android",
            target_env = "ohos",
            target_os = "macos",
            target_os = "windows",
            target_os = "linux"
        )))]
        {
            Self::Headless
        }
    }

    /// Parses a platform string (such as `ViewportMetrics::platform`) into [`TargetPlatform`].
    pub fn from_str_lossy(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "ios" | "ipados" | "iphoneos" => Self::Ios,
            "android" => Self::Android,
            "harmonyos" | "ohos" | "openharmony" => Self::HarmonyOS,
            "macos" | "darwin" => Self::MacOS,
            "windows" | "win32" => Self::Windows,
            "linux" => Self::Linux,
            "terminal" | "tui" => Self::Terminal,
            "headless" => Self::Headless,
            _ => Self::current(),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MacOS => "macos",
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::Ios => "ios",
            Self::Android => "android",
            Self::HarmonyOS => "harmonyos",
            Self::Terminal => "terminal",
            Self::Headless => "headless",
        }
    }

    pub const fn is_ios(self) -> bool {
        matches!(self, Self::Ios)
    }

    pub const fn is_mobile(self) -> bool {
        matches!(self, Self::Ios | Self::Android | Self::HarmonyOS)
    }

    pub const fn is_desktop(self) -> bool {
        matches!(self, Self::MacOS | Self::Windows | Self::Linux)
    }
}

impl Default for TargetPlatform {
    fn default() -> Self {
        Self::current()
    }
}

thread_local! {
    static ACTIVE_TARGET_PLATFORM: Cell<Option<TargetPlatform>> = const { Cell::new(None) };
}

/// Returns the active runtime [`TargetPlatform`] for the current UI thread, falling back to
/// [`TargetPlatform::current()`] when no override is active.
pub fn current_target_platform() -> TargetPlatform {
    ACTIVE_TARGET_PLATFORM.with(|slot| slot.get().unwrap_or_else(TargetPlatform::current))
}

/// Overrides the current thread's runtime [`TargetPlatform`] (or clears it with `None`).
pub fn set_target_platform(platform: Option<TargetPlatform>) {
    ACTIVE_TARGET_PLATFORM.with(|slot| slot.set(platform));
}

/// Runs `f` with `platform` active as the thread's runtime [`TargetPlatform`], restoring the
/// previous override unconditionally on exit or unwind.
pub fn with_target_platform<R>(platform: TargetPlatform, f: impl FnOnce() -> R) -> R {
    struct RestoreGuard(Option<TargetPlatform>);
    impl Drop for RestoreGuard {
        fn drop(&mut self) {
            ACTIVE_TARGET_PLATFORM.with(|slot| slot.set(self.0));
        }
    }
    let prev = ACTIVE_TARGET_PLATFORM.with(|slot| slot.replace(Some(platform)));
    let _guard = RestoreGuard(prev);
    f()
}

/// Compact phone / narrow split-window upper bound (exclusive) in logical pixels.
pub const VIEWPORT_COMPACT_MAX_LP: f32 = 600.0;
/// Medium tablet portrait / half-screen upper bound (exclusive) in logical pixels.
pub const VIEWPORT_MEDIUM_MAX_LP: f32 = 840.0;
/// Expanded tablet landscape / standard desktop upper bound (exclusive) in logical pixels.
pub const VIEWPORT_EXPANDED_MAX_LP: f32 = 1280.0;
/// Minimum interactive hit target dimension in logical pixels under touch modality (iOS HIG / WCAG).
pub const TOUCH_MIN_TARGET_LP: f32 = 44.0;

/// Four-tier adaptive responsive breakpoint classification derived from logical viewport width.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ViewportClass {
    /// `< 600 lp` (phones, narrow compact splits).
    Compact,
    /// `600 lp .. 840 lp` (tablets in portrait, foldables, desktop half-split).
    Medium,
    /// `840 lp .. 1280 lp` (tablets in landscape, standard laptops).
    #[default]
    Expanded,
    /// `>= 1280 lp` (wide desktops, multi-pane workstations).
    Large,
}

impl ViewportClass {
    /// Classifies a logical viewport width into its canonical [`ViewportClass`].
    pub fn from_width(width_lp: f32) -> Self {
        if !width_lp.is_finite() || width_lp < VIEWPORT_COMPACT_MAX_LP {
            Self::Compact
        } else if width_lp < VIEWPORT_MEDIUM_MAX_LP {
            Self::Medium
        } else if width_lp < VIEWPORT_EXPANDED_MAX_LP {
            Self::Expanded
        } else {
            Self::Large
        }
    }

    pub const fn is_compact(self) -> bool {
        matches!(self, Self::Compact)
    }

    pub const fn shows_navigation_rail(self) -> bool {
        matches!(self, Self::Medium)
    }

    pub const fn shows_sidebar(self) -> bool {
        matches!(self, Self::Expanded | Self::Large)
    }
}

/// Primary interaction modality reported by the host platform or inferred from recent input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum InputModality {
    Touch,
    #[default]
    Pointer,
    Keyboard,
}

impl InputModality {
    /// Minimum recommended interactive control size along each axis in logical pixels.
    pub const fn min_interactive_target_lp(self) -> f32 {
        match self {
            Self::Touch => TOUCH_MIN_TARGET_LP,
            Self::Pointer | Self::Keyboard => 28.0,
        }
    }

    /// Returns `true` when hover-only affordances must be avoided and touch targets enforced.
    pub const fn is_touch(self) -> bool {
        matches!(self, Self::Touch)
    }
}

/// Combined read-only responsive environment snapshot exposed to adaptive controls.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ViewportEnvironment {
    pub viewport_size: Size<f32>,
    pub viewport_class: ViewportClass,
    pub input_modality: InputModality,
}

impl Default for ViewportEnvironment {
    fn default() -> Self {
        Self::from_size(Size::new(1024.0, 768.0), InputModality::Pointer)
    }
}

impl ViewportEnvironment {
    pub fn from_size(viewport_size: Size<f32>, input_modality: InputModality) -> Self {
        Self {
            viewport_size,
            viewport_class: ViewportClass::from_width(viewport_size.width),
            input_modality,
        }
    }

    pub const fn min_interactive_target_lp(self) -> f32 {
        self.input_modality.min_interactive_target_lp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_class_boundaries_and_touch_modality_invariants_hold() {
        assert_eq!(ViewportClass::from_width(390.0), ViewportClass::Compact);
        assert_eq!(ViewportClass::from_width(599.9), ViewportClass::Compact);
        assert_eq!(ViewportClass::from_width(600.0), ViewportClass::Medium);
        assert_eq!(ViewportClass::from_width(839.9), ViewportClass::Medium);
        assert_eq!(ViewportClass::from_width(840.0), ViewportClass::Expanded);
        assert_eq!(ViewportClass::from_width(1279.9), ViewportClass::Expanded);
        assert_eq!(ViewportClass::from_width(1280.0), ViewportClass::Large);

        assert_eq!(InputModality::Touch.min_interactive_target_lp(), 44.0);
        assert!(InputModality::Touch.is_touch());
        assert!(!InputModality::Pointer.is_touch());
    }
}
