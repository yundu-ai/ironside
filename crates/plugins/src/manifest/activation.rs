//! Declarative plugin activation events and lazy-activation manifest envelope (ADR-0043 §3.3).

use std::fmt;
use std::ops::{Deref, DerefMut};

use serde::{Deserialize, Serialize};

use crate::error::ManifestValidationError;

use super::{PluginManifest, PluginManifestTomlExt};

/// Declarative condition controlling when a lazily registered plugin is instantiated and activated.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "target", rename_all = "snake_case")]
pub enum ActivationEvent {
    /// Activate eagerly during application startup.
    OnStartup,
    /// Activate lazily when the specified extension point is first rendered or queried.
    OnExtensionPoint(String),
    /// Activate lazily when the specified semantic action is first dispatched.
    OnAction(String),
    /// Activate lazily when the specified user/palette command is first triggered.
    OnCommand(String),
}

impl ActivationEvent {
    /// Returns `true` for [`ActivationEvent::OnStartup`].
    pub fn is_startup(&self) -> bool {
        matches!(self, Self::OnStartup)
    }

    /// Returns the target identifier for non-startup events.
    pub fn target(&self) -> Option<&str> {
        match self {
            Self::OnStartup => None,
            Self::OnExtensionPoint(name) | Self::OnAction(name) | Self::OnCommand(name) => {
                Some(name.as_str())
            }
        }
    }

    /// Parses compact CLI/spec strings (`"on_startup"`, `"on_extension_point:<id>"`,
    /// `"on_action:<name>"`, `"on_command:<name>"`).
    pub fn parse_spec(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed == "on_startup" {
            return Some(Self::OnStartup);
        }
        let (kind, target) = trimmed.split_once(':')?;
        if target.is_empty() {
            return None;
        }
        match kind {
            "on_extension_point" => Some(Self::OnExtensionPoint(target.to_string())),
            "on_action" => Some(Self::OnAction(target.to_string())),
            "on_command" => Some(Self::OnCommand(target.to_string())),
            _ => None,
        }
    }
}

impl fmt::Display for ActivationEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OnStartup => write!(f, "on_startup"),
            Self::OnExtensionPoint(id) => write!(f, "on_extension_point:{id}"),
            Self::OnAction(name) => write!(f, "on_action:{name}"),
            Self::OnCommand(name) => write!(f, "on_command:{name}"),
        }
    }
}

/// Backward-compatible plugin manifest envelope extending [`PluginManifest`] with declarative
/// `activation_events`.
///
/// Existing manifests omitting `activation_events` deserialize with an empty list and preserve
/// eager cold-start compatibility unless explicitly registered via `register_lazy*`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LazyPluginManifest {
    #[serde(flatten)]
    pub manifest: PluginManifest,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub activation_events: Vec<ActivationEvent>,
}

impl LazyPluginManifest {
    pub fn new(manifest: PluginManifest) -> Self {
        Self {
            manifest,
            activation_events: Vec::new(),
        }
    }

    pub fn with_activation_events(mut self, events: Vec<ActivationEvent>) -> Self {
        self.activation_events = events;
        self
    }

    pub fn with_activation_event(mut self, event: ActivationEvent) -> Self {
        self.activation_events.push(event);
        self
    }

    /// Returns `true` when the manifest should activate eagerly at cold startup: either no
    /// `activation_events` were declared (legacy compatibility) or [`ActivationEvent::OnStartup`]
    /// is explicitly listed.
    pub fn should_activate_eagerly(&self) -> bool {
        self.activation_events.is_empty()
            || self
                .activation_events
                .iter()
                .any(ActivationEvent::is_startup)
    }

    /// Returns `true` if any declared activation event equals `event`.
    pub fn matches_event(&self, event: &ActivationEvent) -> bool {
        self.activation_events.iter().any(|ev| ev == event)
    }
}

impl From<PluginManifest> for LazyPluginManifest {
    fn from(manifest: PluginManifest) -> Self {
        Self::new(manifest)
    }
}

impl Deref for LazyPluginManifest {
    type Target = PluginManifest;

    fn deref(&self) -> &Self::Target {
        &self.manifest
    }
}

impl DerefMut for LazyPluginManifest {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.manifest
    }
}

impl PluginManifestTomlExt for LazyPluginManifest {
    fn from_toml(raw: &str) -> Result<Self, ManifestValidationError> {
        toml::from_str(raw).map_err(|err| ManifestValidationError::TomlParse {
            reason: err.to_string(),
        })
    }

    fn to_toml(&self) -> Result<String, ManifestValidationError> {
        toml::to_string_pretty(self).map_err(|err| ManifestValidationError::TomlSerialize {
            reason: err.to_string(),
        })
    }
}
