//! Pure, zero-SDK DTOs for secure storage, dynamic permissions, and biometrics (ADR-0035).

use std::fmt;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// 1. SecureStorage
// ---------------------------------------------------------------------------

/// Scoped key identifying a credential stored in OS secure storage.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SecureStorageKey {
    pub service: String,
    pub account: String,
}

impl SecureStorageKey {
    pub fn new(service: impl Into<String>, account: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            account: account.into(),
        }
    }

    /// Returns `true` when both `service` and `account` are non-empty and free of NUL/control chars.
    pub fn is_valid(&self) -> bool {
        is_valid_identifier(&self.service) && is_valid_identifier(&self.account)
    }
}

/// Credential payload written into OS secure storage.
///
/// `Debug` output intentionally redacts secret bytes to prevent accidental log leakage.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SecureStorageEntry {
    pub service: String,
    pub account: String,
    pub secret: Vec<u8>,
}

impl SecureStorageEntry {
    pub fn new(
        service: impl Into<String>,
        account: impl Into<String>,
        secret: impl Into<Vec<u8>>,
    ) -> Self {
        Self {
            service: service.into(),
            account: account.into(),
            secret: secret.into(),
        }
    }

    pub fn from_utf8(
        service: impl Into<String>,
        account: impl Into<String>,
        secret: impl AsRef<str>,
    ) -> Self {
        Self::new(service, account, secret.as_ref().as_bytes().to_vec())
    }

    pub fn key(&self) -> SecureStorageKey {
        SecureStorageKey::new(self.service.clone(), self.account.clone())
    }

    pub fn is_valid(&self) -> bool {
        is_valid_identifier(&self.service) && is_valid_identifier(&self.account)
    }
}

impl fmt::Debug for SecureStorageEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecureStorageEntry")
            .field("service", &self.service)
            .field("account", &self.account)
            .field("secret", &format!("<redacted {} bytes>", self.secret.len()))
            .finish()
    }
}

// ---------------------------------------------------------------------------
// 2. Permissions
// ---------------------------------------------------------------------------

/// Cross-platform OS runtime permission categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum OsPermission {
    Camera,
    Photos,
    Notifications,
    Microphone,
    LocationWhenInUse,
    LocationAlways,
    Contacts,
    Files,
    Bluetooth,
    Biometrics,
}

/// Deterministic state machine for OS permission authorization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PermissionStatus {
    Granted,
    Limited,
    NotDetermined,
    Denied,
    Restricted,
    PermanentlyDenied,
    Unsupported,
}

impl PermissionStatus {
    pub const fn is_usable(self) -> bool {
        matches!(self, Self::Granted | Self::Limited)
    }
}

/// Request to prompt the user for an OS permission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PermissionRequest {
    pub permission: OsPermission,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
}

impl PermissionRequest {
    pub fn new(permission: OsPermission) -> Self {
        Self {
            permission,
            rationale: None,
        }
    }

    pub fn with_rationale(mut self, rationale: impl Into<String>) -> Self {
        self.rationale = Some(rationale.into());
        self
    }
}

// ---------------------------------------------------------------------------
// 3. Biometrics
// ---------------------------------------------------------------------------

/// Biometric authenticator modality supported by the host OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BiometricKind {
    None,
    Fingerprint,
    Face,
    Iris,
    DeviceCredential,
    Multiple,
}

/// Availability probe result for host biometric hardware and enrollment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct BiometricAvailability {
    pub available: bool,
    pub enrolled: bool,
    pub kind: BiometricKind,
    pub fallback_available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl BiometricAvailability {
    pub fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            available: false,
            enrolled: false,
            kind: BiometricKind::None,
            fallback_available: false,
            reason: Some(reason.into()),
        }
    }
}

/// Request to perform OS user presence / biometric verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct BiometricAuthRequest {
    pub reason: String,
    #[serde(default)]
    pub allow_device_credential_fallback: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel_label: Option<String>,
}

impl BiometricAuthRequest {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            allow_device_credential_fallback: false,
            cancel_label: None,
        }
    }

    pub fn with_device_credential_fallback(mut self, allow: bool) -> Self {
        self.allow_device_credential_fallback = allow;
        self
    }

    pub fn with_cancel_label(mut self, label: impl Into<String>) -> Self {
        self.cancel_label = Some(label.into());
        self
    }
}

/// Result returned when biometric verification completes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct BiometricAuthResult {
    pub authenticated: bool,
    pub used_kind: BiometricKind,
}

fn is_valid_identifier(s: &str) -> bool {
    !s.is_empty() && !s.chars().any(char::is_control)
}
