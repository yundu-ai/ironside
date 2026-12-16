use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use ironside_core::agent::CapabilityEffect;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::RegistryError;
use crate::manifest::is_valid_identifier;

use super::{CAPABILITY_EXTENSION_REGISTER, CapabilityHandle, PluginId};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ExtensionPointId(Cow<'static, str>);

impl ExtensionPointId {
    /// Constructs a static `ExtensionPointId` in const contexts without syntax validation.
    pub const fn new(id: &'static str) -> Self {
        Self(Cow::Borrowed(id))
    }

    pub fn from_owned(id: impl Into<String>) -> Result<Self, RegistryError> {
        let raw = id.into();
        validate_extension_point_id(&raw)?;
        Ok(Self(Cow::Owned(raw)))
    }

    pub fn parse(id: &str) -> Result<Self, RegistryError> {
        Self::from_owned(id.to_string())
    }

    pub fn as_str(&self) -> &str {
        self.0.as_ref()
    }
}

impl AsRef<str> for ExtensionPointId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for ExtensionPointId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

fn validate_extension_point_id(raw: &str) -> Result<(), RegistryError> {
    if !is_valid_identifier(raw) {
        return Err(RegistryError::InvalidExtensionPointId {
            raw: raw.to_string(),
            reason: "must contain only lowercase ASCII alphanumerics separated by single `.`, `_`, or `-`".into(),
        });
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionPointDefinition {
    pub id: ExtensionPointId,
    pub description: String,
    pub required_capability: Option<String>,
    pub max_contributions_per_plugin: Option<usize>,
    pub allow_multiple: bool,
}

impl ExtensionPointDefinition {
    pub fn new(id: ExtensionPointId, description: impl Into<String>) -> Self {
        Self {
            id,
            description: description.into(),
            required_capability: None,
            max_contributions_per_plugin: None,
            allow_multiple: true,
        }
    }

    pub fn with_required_capability(mut self, capability: impl Into<String>) -> Self {
        self.required_capability = Some(capability.into());
        self
    }

    pub fn with_max_contributions_per_plugin(mut self, limit: usize) -> Self {
        self.max_contributions_per_plugin = Some(limit);
        self
    }

    pub fn with_allow_multiple(mut self, allow_multiple: bool) -> Self {
        self.allow_multiple = allow_multiple;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContributionId(pub u64);

impl ContributionId {
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for ContributionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "contribution:{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RegisteredContribution {
    pub id: ContributionId,
    pub plugin_id: PluginId,
    pub plugin_key: String,
    pub extension_point_id: ExtensionPointId,
    pub data: Value,
}

/// Host extension point registry enforcing explicit point definitions, capability checks,
/// per-plugin quotas, and plugin-scoped reclamation.
#[derive(Debug, Clone)]
pub struct RegistryHandle {
    definitions: BTreeMap<ExtensionPointId, ExtensionPointDefinition>,
    contributions: BTreeMap<ContributionId, RegisteredContribution>,
    by_extension_point: BTreeMap<ExtensionPointId, Vec<ContributionId>>,
    by_plugin: BTreeMap<PluginId, Vec<ContributionId>>,
    next_contribution_id: u64,
}

impl Default for RegistryHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl RegistryHandle {
    pub fn new() -> Self {
        Self {
            definitions: BTreeMap::new(),
            contributions: BTreeMap::new(),
            by_extension_point: BTreeMap::new(),
            by_plugin: BTreeMap::new(),
            next_contribution_id: 1,
        }
    }

    pub fn define_extension_point(
        &mut self,
        definition: ExtensionPointDefinition,
    ) -> Result<(), RegistryError> {
        validate_extension_point_id(definition.id.as_str())?;
        if self.definitions.contains_key(&definition.id) {
            return Err(RegistryError::ExtensionPointAlreadyDefined(
                definition.id.to_string(),
            ));
        }
        self.definitions.insert(definition.id.clone(), definition);
        Ok(())
    }

    pub fn extension_point(&self, id: &ExtensionPointId) -> Option<&ExtensionPointDefinition> {
        self.definitions.get(id)
    }

    /// Returns all defined extension point IDs in deterministic lexicographical order.
    pub fn list_extension_points(&self) -> Vec<ExtensionPointId> {
        self.definitions.keys().cloned().collect()
    }

    /// Registers a contribution after enforcing capability authorization, multiplicity, and per-plugin quota limits.
    pub fn register_contribution(
        &mut self,
        plugin_id: PluginId,
        capabilities: &CapabilityHandle,
        extension_point_id: ExtensionPointId,
        data: Value,
    ) -> Result<ContributionId, RegistryError> {
        let Some(definition) = self.definitions.get(&extension_point_id) else {
            return Err(RegistryError::ExtensionPointNotFound(
                extension_point_id.to_string(),
            ));
        };

        let required_label = definition
            .required_capability
            .clone()
            .unwrap_or_else(|| format!("{CAPABILITY_EXTENSION_REGISTER}.{extension_point_id}"));
        let plugin_key = capabilities
            .plugin_key()
            .ok_or_else(|| RegistryError::PermissionDenied {
                plugin_key: "<unbound>".to_string(),
                extension_point: extension_point_id.to_string(),
                required_capability: required_label.clone(),
            })?
            .to_string();

        let effect = capabilities.evaluate_extension_register(
            &extension_point_id,
            definition.required_capability.as_deref(),
        );
        if effect != CapabilityEffect::Allow {
            return Err(RegistryError::PermissionDenied {
                plugin_key,
                extension_point: extension_point_id.to_string(),
                required_capability: required_label,
            });
        }

        let existing_for_point = self
            .by_extension_point
            .get(&extension_point_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if !definition.allow_multiple && !existing_for_point.is_empty() {
            return Err(RegistryError::SingleContributionOnly {
                extension_point: extension_point_id.to_string(),
            });
        }

        if let Some(limit) = definition.max_contributions_per_plugin {
            let count_for_plugin = existing_for_point
                .iter()
                .filter_map(|id| self.contributions.get(id))
                .filter(|entry| entry.plugin_id == plugin_id)
                .count();
            if count_for_plugin >= limit {
                return Err(RegistryError::QuotaExceeded {
                    plugin_key,
                    extension_point: extension_point_id.to_string(),
                    limit,
                });
            }
        }

        let id = ContributionId::new(self.next_contribution_id);
        self.next_contribution_id += 1;

        let entry = RegisteredContribution {
            id,
            plugin_id,
            plugin_key,
            extension_point_id: extension_point_id.clone(),
            data,
        };
        self.contributions.insert(id, entry);
        self.by_extension_point
            .entry(extension_point_id)
            .or_default()
            .push(id);
        self.by_plugin.entry(plugin_id).or_default().push(id);
        Ok(id)
    }

    /// Unregisters a contribution owned by `plugin_id`, rejecting cross-plugin removals with `NotContributionOwner`.
    pub fn unregister_contribution(
        &mut self,
        plugin_id: PluginId,
        plugin_key: &str,
        contribution_id: ContributionId,
    ) -> Result<RegisteredContribution, RegistryError> {
        let Some(existing) = self.contributions.get(&contribution_id) else {
            return Err(RegistryError::ContributionNotFound(contribution_id.value()));
        };
        if existing.plugin_id != plugin_id {
            return Err(RegistryError::NotContributionOwner {
                contribution_id: contribution_id.value(),
                plugin_key: plugin_key.to_string(),
            });
        }

        let removed = self
            .contributions
            .remove(&contribution_id)
            .expect("contribution existence verified above");

        if let Some(ids) = self.by_extension_point.get_mut(&removed.extension_point_id) {
            ids.retain(|id| *id != contribution_id);
            if ids.is_empty() {
                self.by_extension_point.remove(&removed.extension_point_id);
            }
        }
        if let Some(ids) = self.by_plugin.get_mut(&plugin_id) {
            ids.retain(|id| *id != contribution_id);
            if ids.is_empty() {
                self.by_plugin.remove(&plugin_id);
            }
        }
        Ok(removed)
    }

    pub fn get_contribution(&self, id: ContributionId) -> Option<&RegisteredContribution> {
        self.contributions.get(&id)
    }

    /// Returns all contributions registered for `id` in deterministic registration order.
    pub fn contributions_for_point(&self, id: &ExtensionPointId) -> Vec<&RegisteredContribution> {
        self.by_extension_point
            .get(id)
            .into_iter()
            .flatten()
            .filter_map(|cid| self.contributions.get(cid))
            .collect()
    }

    pub fn contributions_for_plugin(&self, plugin_id: PluginId) -> Vec<&RegisteredContribution> {
        self.by_plugin
            .get(&plugin_id)
            .into_iter()
            .flatten()
            .filter_map(|cid| self.contributions.get(cid))
            .collect()
    }

    pub fn contribution_count(&self) -> usize {
        self.contributions.len()
    }

    /// Idempotently revokes all contributions owned by `plugin_id` and returns the number removed.
    pub fn revoke_all_for_plugin(&mut self, plugin_id: PluginId) -> usize {
        let Some(ids) = self.by_plugin.remove(&plugin_id) else {
            return 0;
        };
        let mut revoked = 0;
        for cid in ids {
            if let Some(removed) = self.contributions.remove(&cid) {
                revoked += 1;
                if let Some(point_ids) =
                    self.by_extension_point.get_mut(&removed.extension_point_id)
                {
                    point_ids.retain(|id| *id != cid);
                    if point_ids.is_empty() {
                        self.by_extension_point.remove(&removed.extension_point_id);
                    }
                }
            }
        }
        revoked
    }
}
