pub mod bridge;
mod memory_bridge;
pub mod registry;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::fmt;

use ironside_core::agent::{ActionRisk, Actor, CapabilityEffect, CapabilityPolicy};
use ironside_core::semantic::SemanticKey;
use semver::{BuildMetadata, Prerelease, Version, VersionReq};

pub use bridge::{
    DEFAULT_MAX_HOST_PAYLOAD_BYTES, HostServices, MAX_DIAGNOSTIC_LOG_ENTRIES, NoopHostBridge,
    PluginHostBridge, PluginLogEntry, PluginLogLevel,
};
pub use memory_bridge::InMemoryHostBridge;
pub use registry::{
    ContributionId, ExtensionPointDefinition, ExtensionPointId, RegisteredContribution,
    RegistryHandle,
};

pub const CAPABILITY_SEMANTIC_READ: &str = "semantic.read";
pub const CAPABILITY_EXTENSION_REGISTER: &str = "extension.register";
/// Built-in capability governing both declaring and revoking `NativeViewIsland` host boundaries.
pub const CAPABILITY_ISLAND_DECLARE: &str = "island.declare";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PluginId(pub u64);

impl PluginId {
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "plugin:{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PluginVersion {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: String,
    pub build: String,
}

impl PluginVersion {
    pub fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
            pre: String::new(),
            build: String::new(),
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::parse_strict(s).ok()
    }

    pub fn parse_strict(s: &str) -> Result<Self, semver::Error> {
        Version::parse(s).map(Self::from_semver)
    }

    pub fn from_semver(version: Version) -> Self {
        Self {
            major: version.major,
            minor: version.minor,
            patch: version.patch,
            pre: version.pre.as_str().to_string(),
            build: version.build.as_str().to_string(),
        }
    }

    pub fn to_semver(&self) -> Version {
        Version {
            major: self.major,
            minor: self.minor,
            patch: self.patch,
            pre: Prerelease::new(&self.pre).unwrap_or(Prerelease::EMPTY),
            build: BuildMetadata::new(&self.build).unwrap_or(BuildMetadata::EMPTY),
        }
    }

    pub fn matches(&self, req: &VersionReq) -> bool {
        req.matches(&self.to_semver())
    }
}

impl fmt::Display for PluginVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_semver())
    }
}

impl PartialOrd for PluginVersion {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PluginVersion {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.to_semver().cmp(&other.to_semver())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginMetadata {
    pub id: PluginId,
    pub plugin_key: String,
    pub name: String,
    pub version: PluginVersion,
    pub api_version: String,
    pub license: String,
    pub description: Option<String>,
    pub author: Option<String>,
}

/// Legacy raw-bytes contribution descriptor retained for backward compatibility.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContributionDescriptor {
    pub extension_point_id: ExtensionPointId,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct PluginContext {
    pub plugin_id: PluginId,
    pub plugin_key: String,
    pub host_api_version: String,
    pub actor: Actor,
    pub capabilities: CapabilityHandle,
}

/// Capability authorization handle sharing the default-deny `CapabilityPolicy` with `AgentKernel`.
///
/// When bound to a load-time `granted_capabilities` ceiling, every check enforces both:
/// 1. The action falls within the plugin's load-time granted capability patterns (preventing privilege escalation).
/// 2. `CapabilityPolicy::evaluate` approves the action live (so runtime policy revocations apply immediately).
#[derive(Debug, Clone, Default)]
pub struct CapabilityHandle {
    actor: Option<Actor>,
    policy: CapabilityPolicy,
    granted_capabilities: Option<BTreeSet<String>>,
}

impl CapabilityHandle {
    pub fn new() -> Self {
        Self {
            actor: None,
            policy: CapabilityPolicy::default_deny(),
            granted_capabilities: None,
        }
    }

    pub fn for_plugin(plugin_id: impl Into<String>, policy: CapabilityPolicy) -> Self {
        Self {
            actor: Some(Actor::plugin(plugin_id)),
            policy,
            granted_capabilities: None,
        }
    }

    pub fn for_plugin_with_grants(
        plugin_id: impl Into<String>,
        policy: CapabilityPolicy,
        granted_capabilities: impl IntoIterator<Item = String>,
    ) -> Self {
        Self {
            actor: Some(Actor::plugin(plugin_id)),
            policy,
            granted_capabilities: Some(granted_capabilities.into_iter().collect()),
        }
    }

    pub fn actor(&self) -> Option<&Actor> {
        self.actor.as_ref()
    }

    pub fn plugin_key(&self) -> Option<&str> {
        self.actor.as_ref().map(|actor| actor.id.as_str())
    }

    pub fn granted_capabilities(&self) -> Option<&BTreeSet<String>> {
        self.granted_capabilities.as_ref()
    }

    pub fn is_capability_granted(&self, action: &str) -> bool {
        let Some(grants) = &self.granted_capabilities else {
            return true;
        };
        grants
            .iter()
            .any(|pattern| match_capability_pattern(pattern, action))
    }

    /// Evaluates authorization for `action`, returning `CapabilityEffect::Deny` if unbound or outside granted capabilities.
    pub fn evaluate(
        &self,
        action: &str,
        risk: ActionRisk,
        target: Option<&SemanticKey>,
    ) -> CapabilityEffect {
        let Some(actor) = &self.actor else {
            return CapabilityEffect::Deny;
        };
        if !self.is_capability_granted(action) {
            return CapabilityEffect::Deny;
        }
        self.policy.evaluate(actor, action, risk, target)
    }

    /// Evaluates authorization to register a contribution on `extension_point`.
    ///
    /// - If `required_capability` is set, evaluates that capability directly.
    /// - Otherwise evaluates `extension.register.<extension_point>`, falling back to
    ///   `extension.register` unless the policy explicitly denies the point-specific capability.
    pub fn evaluate_extension_register(
        &self,
        extension_point: &ExtensionPointId,
        required_capability: Option<&str>,
    ) -> CapabilityEffect {
        let Some(actor) = &self.actor else {
            return CapabilityEffect::Deny;
        };
        if let Some(required) = required_capability {
            return self.evaluate(required, ActionRisk::Write, None);
        }

        let specific = format!(
            "{CAPABILITY_EXTENSION_REGISTER}.{}",
            extension_point.as_str()
        );
        let explicitly_denied = self.policy.rules.iter().any(|rule| {
            rule.effect == CapabilityEffect::Deny
                && rule.matches(actor, &specific, ActionRisk::Write, None)
        });
        if explicitly_denied {
            return CapabilityEffect::Deny;
        }

        let specific_effect = self.evaluate(&specific, ActionRisk::Write, None);
        if specific_effect != CapabilityEffect::Deny {
            return specific_effect;
        }

        self.evaluate(CAPABILITY_EXTENSION_REGISTER, ActionRisk::Write, None)
    }
}

pub(crate) fn match_capability_pattern(pattern: &str, action: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix(".*") {
        return action.starts_with(prefix) && action.as_bytes().get(prefix.len()) == Some(&b'.');
    }
    pattern == action
}

pub trait PluginLifecycle: Send {
    fn on_init(
        &mut self,
        _context: &PluginContext,
        _host: &mut HostServices<'_>,
    ) -> Result<(), String> {
        Ok(())
    }

    fn on_activate(&mut self, _host: &mut HostServices<'_>) -> Result<(), String> {
        Ok(())
    }

    fn on_deactivate(&mut self, _host: &mut HostServices<'_>) -> Result<(), String> {
        Ok(())
    }

    fn on_unload(&mut self) {}
}
