//! Pure, zero-SDK DTOs for notifications, share/picker, deep links, clipboard, and device state.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// 4. Notifications
// ---------------------------------------------------------------------------

/// Interactive action button attached to a local OS notification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct OsNotificationAction {
    pub id: String,
    pub label: String,
}

/// Local notification delivery payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct OsNotificationRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<u32>,
    #[serde(default = "default_true")]
    pub sound: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default)]
    pub silent: bool,
    #[serde(default)]
    pub require_interaction: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<OsNotificationAction>,
}

const fn default_true() -> bool {
    true
}

impl OsNotificationRequest {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            id: None,
            title: title.into(),
            subtitle: None,
            body: body.into(),
            badge: None,
            sound: true,
            tag: None,
            icon: None,
            silent: false,
            require_interaction: false,
            actions: Vec::new(),
        }
    }

    /// Returns `true` when notification sound should be played (`sound && !silent`).
    pub const fn effective_sound(&self) -> bool {
        self.sound && !self.silent
    }

    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn with_badge(mut self, badge: u32) -> Self {
        self.badge = Some(badge);
        self
    }

    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tag = Some(tag.into());
        self
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_silent(mut self, silent: bool) -> Self {
        self.silent = silent;
        self
    }

    pub fn with_require_interaction(mut self, require_interaction: bool) -> Self {
        self.require_interaction = require_interaction;
        self
    }
}

/// Delivery receipt for a scheduled or presented local notification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct OsNotificationReceipt {
    pub id: String,
    pub delivered: bool,
}

/// Push registration token provided by the host OS notification service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PushTokenResponse {
    pub token: String,
    pub provider: String,
}

// ---------------------------------------------------------------------------
// 5. ShareAndPicker
// ---------------------------------------------------------------------------

/// Outbound system share sheet payload.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ShareRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub file_paths: Vec<String>,
}

impl ShareRequest {
    pub fn is_empty(&self) -> bool {
        self.text.as_deref().is_none_or(str::is_empty)
            && self.url.as_deref().is_none_or(str::is_empty)
            && self.file_paths.is_empty()
    }
}

/// Outcome of presenting the host share sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ShareResult {
    pub completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_activity: Option<String>,
}

/// File extension filter specification for file pickers and save dialogs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FileFilterSpec {
    pub label: String,
    pub extensions: Vec<String>,
}

/// Request to open a system file or directory picker.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FilePickerRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub multiple: bool,
    #[serde(default)]
    pub directory: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<FileFilterSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_directory: Option<String>,
}

/// Media category filter for photo/video pickers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Image,
    Video,
    #[default]
    Any,
}

/// Request to open a system photo or video picker.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MediaPickerRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub kind: MediaKind,
    #[serde(default)]
    pub multiple: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_items: Option<u32>,
}

/// Request to open a system save-file dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SaveFileRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<FileFilterSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_directory: Option<String>,
}

/// File or media reference returned by a system picker or save dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PickedItem {
    pub path_or_uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
}

// ---------------------------------------------------------------------------
// 6. DeepLink
// ---------------------------------------------------------------------------

/// Deep-link or universal-link activation record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DeepLinkRecord {
    pub url: String,
    pub scheme: String,
    #[serde(default)]
    pub is_universal: bool,
}

/// Request to register a custom URL scheme with the host OS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SchemeRegistrationRequest {
    pub scheme: String,
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
}

// ---------------------------------------------------------------------------
// 7. Clipboard (Multimodal)
// ---------------------------------------------------------------------------

/// Format selector for reading multimodal OS clipboard contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ClipboardFormat {
    Text,
    Html,
    ImageRgba,
    Files,
}

/// RGBA8 image payload exchanged via OS clipboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ClipboardImagePayload {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl ClipboardImagePayload {
    pub fn is_valid(&self) -> bool {
        let Some(expected) = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|px| px.checked_mul(4))
        else {
            return false;
        };
        expected > 0 && self.rgba.len() == expected
    }
}

/// Multimodal clipboard payload supporting text, HTML, RGBA8 images, and file paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipboardPayload {
    Text {
        text: String,
    },
    Html {
        html: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        alt_text: Option<String>,
    },
    Image(ClipboardImagePayload),
    Files {
        paths: Vec<String>,
    },
}

impl ClipboardPayload {
    pub const fn format(&self) -> ClipboardFormat {
        match self {
            Self::Text { .. } => ClipboardFormat::Text,
            Self::Html { .. } => ClipboardFormat::Html,
            Self::Image(_) => ClipboardFormat::ImageRgba,
            Self::Files { .. } => ClipboardFormat::Files,
        }
    }
}

// ---------------------------------------------------------------------------
// 8. DeviceState
// ---------------------------------------------------------------------------

/// Active OS network transport class.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum NetworkConnectivity {
    Offline,
    Wifi,
    Cellular,
    Ethernet,
    #[default]
    Unknown,
}

/// Host power supply source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PowerSource {
    Battery,
    Ac,
    Usb,
    #[default]
    Unknown,
}

/// Host thermal pressure tier (mirrors Apple/Android/HarmonyOS thermal severity levels).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ThermalState {
    #[default]
    Nominal,
    Fair,
    Serious,
    Critical,
}

/// Point-in-time snapshot of network, battery, low-power mode, and thermal throttling state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DeviceStateSnapshot {
    pub network: NetworkConnectivity,
    pub network_metered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery_level_percent: Option<u8>,
    pub charging: bool,
    pub power_source: PowerSource,
    pub low_power_mode: bool,
    pub thermal_state: ThermalState,
}

impl Default for DeviceStateSnapshot {
    fn default() -> Self {
        Self {
            network: NetworkConnectivity::Wifi,
            network_metered: false,
            battery_level_percent: Some(100),
            charging: true,
            power_source: PowerSource::Ac,
            low_power_mode: false,
            thermal_state: ThermalState::Nominal,
        }
    }
}

impl DeviceStateSnapshot {
    /// Returns `true` when the device is under power or thermal pressure and should throttle work.
    pub fn should_throttle(&self) -> bool {
        self.low_power_mode
            || self.thermal_state >= ThermalState::Serious
            || self
                .battery_level_percent
                .is_some_and(|pct| pct <= 15 && !self.charging)
    }
}
