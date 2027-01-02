//! Display metadata, `ScreenOrientation`, `HapticFeedbackKind`, and `PlatformCapabilities`.

use serde::{Deserialize, Serialize};

use crate::geometry::Size;
use crate::viewport::TargetPlatform;

/// Logical screen orientation derived from viewport `(width, height)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ScreenOrientation {
    #[default]
    Portrait,
    Landscape,
}

impl ScreenOrientation {
    /// Derives orientation from logical dimensions (`width > height => Landscape`, else `Portrait`).
    pub fn from_dimensions(width: f32, height: f32) -> Self {
        if width > height {
            Self::Landscape
        } else {
            Self::Portrait
        }
    }

    /// Encodes orientation for C-FFI (`0=Portrait, 1=Landscape`).
    pub const fn to_code(self) -> i32 {
        match self {
            Self::Portrait => 0,
            Self::Landscape => 1,
        }
    }
}

/// Physical and logical display properties for a single monitor or mobile screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DisplayInfo {
    pub id: String,
    pub name: String,
    pub physical_size: Size,
    pub logical_size: Size,
    pub scale_factor: f32,
    pub refresh_rate_hz: f32,
    pub orientation: ScreenOrientation,
    pub is_primary: bool,
    pub hdr_capable: bool,
}

impl DisplayInfo {
    /// Creates a primary display descriptor from logical size, scale factor, and refresh rate.
    pub fn primary(logical_size: Size, scale_factor: f32, refresh_rate_hz: f32) -> Self {
        let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        let hz = if refresh_rate_hz.is_finite() && refresh_rate_hz > 0.0 {
            refresh_rate_hz
        } else {
            60.0
        };
        Self {
            id: "primary".to_string(),
            name: "Primary Display".to_string(),
            physical_size: Size::new(logical_size.width * scale, logical_size.height * scale),
            logical_size,
            scale_factor: scale,
            refresh_rate_hz: hz,
            orientation: ScreenOrientation::from_dimensions(
                logical_size.width,
                logical_size.height,
            ),
            is_primary: true,
            hdr_capable: false,
        }
    }
}

/// Platform-independent tactile haptic feedback category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum HapticFeedbackKind {
    Light,
    Medium,
    Heavy,
    Selection,
    Success,
    Warning,
    Error,
}

impl HapticFeedbackKind {
    /// Decodes a C-FFI haptic kind code (`0=Light, 1=Medium, 2=Heavy, 3=Selection, 4=Success,
    /// 5=Warning, 6=Error`).
    pub const fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::Light),
            1 => Some(Self::Medium),
            2 => Some(Self::Heavy),
            3 => Some(Self::Selection),
            4 => Some(Self::Success),
            5 => Some(Self::Warning),
            6 => Some(Self::Error),
            _ => None,
        }
    }

    /// Encodes a haptic kind for C-FFI (`0..=6`).
    pub const fn to_code(self) -> i32 {
        match self {
            Self::Light => 0,
            Self::Medium => 1,
            Self::Heavy => 2,
            Self::Selection => 3,
            Self::Success => 4,
            Self::Warning => 5,
            Self::Error => 6,
        }
    }
}

/// Runtime platform capability matrix queried by applications and adaptive widgets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PlatformCapabilities {
    pub multi_window: bool,
    pub system_bars: bool,
    pub edge_to_edge: bool,
    pub display_cutout: bool,
    pub soft_keyboard: bool,
    pub haptics: bool,
    pub biometrics: bool,
    pub native_view_island: bool,
    pub system_tray: bool,
    pub global_hotkeys: bool,
    pub hardware_zero_copy_media: bool,
}

impl PlatformCapabilities {
    /// Returns the baseline capability matrix for a given [`TargetPlatform`].
    pub const fn for_platform(platform: TargetPlatform) -> Self {
        match platform {
            TargetPlatform::MacOS => Self {
                multi_window: true,
                system_bars: false,
                edge_to_edge: false,
                display_cutout: true,
                soft_keyboard: false,
                haptics: true,
                biometrics: true,
                native_view_island: true,
                system_tray: true,
                global_hotkeys: true,
                hardware_zero_copy_media: true,
            },
            TargetPlatform::Windows | TargetPlatform::Linux => Self {
                multi_window: true,
                system_bars: false,
                edge_to_edge: false,
                display_cutout: false,
                soft_keyboard: false,
                haptics: false,
                biometrics: false,
                native_view_island: true,
                system_tray: true,
                global_hotkeys: true,
                hardware_zero_copy_media: false,
            },
            TargetPlatform::Ios => Self {
                multi_window: true,
                system_bars: true,
                edge_to_edge: true,
                display_cutout: true,
                soft_keyboard: true,
                haptics: true,
                biometrics: true,
                native_view_island: true,
                system_tray: false,
                global_hotkeys: false,
                hardware_zero_copy_media: true,
            },
            TargetPlatform::Android | TargetPlatform::HarmonyOS => Self {
                multi_window: true,
                system_bars: true,
                edge_to_edge: true,
                display_cutout: true,
                soft_keyboard: true,
                haptics: true,
                biometrics: true,
                native_view_island: true,
                system_tray: false,
                global_hotkeys: false,
                hardware_zero_copy_media: false,
            },
            TargetPlatform::Terminal | TargetPlatform::Headless => Self {
                multi_window: false,
                system_bars: false,
                edge_to_edge: false,
                display_cutout: false,
                soft_keyboard: false,
                haptics: false,
                biometrics: false,
                native_view_island: false,
                system_tray: false,
                global_hotkeys: false,
                hardware_zero_copy_media: false,
            },
        }
    }
}
