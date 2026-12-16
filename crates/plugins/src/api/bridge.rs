use std::collections::BTreeSet;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, CapabilityEffect,
    DispatchOutcome, Revision, SemanticSubtree, SemanticSummary, SubtreeQuery,
};
use ironside_core::semantic::{NativeIslandData, SemanticKey, SemanticNode};
use serde_json::Value;

use crate::error::{HostBridgeError, RegistryError};

use super::{
    CAPABILITY_ISLAND_DECLARE, CAPABILITY_SEMANTIC_READ, CapabilityHandle, ContributionId,
    ExtensionPointId, PluginId, RegistryHandle,
};

pub const DEFAULT_MAX_HOST_PAYLOAD_BYTES: usize = 256 * 1024;
/// Maximum number of diagnostic log entries retained per plugin.
pub const MAX_DIAGNOSTIC_LOG_ENTRIES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluginLogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginLogEntry {
    pub plugin_key: String,
    pub level: PluginLogLevel,
    pub message: String,
}

/// Object-safe host bridge backed solely by `ironside-core` types.
///
/// Keeps `ironside-plugins` decoupled from `ironside-kernel`; upper layers can
/// adapt a concrete `AgentKernel` behind this trait.
pub trait PluginHostBridge: Send {
    fn observe_summary(&self) -> Result<SemanticSummary, HostBridgeError>;
    fn query_node(&self, key: &SemanticKey) -> Result<Option<SemanticNode>, HostBridgeError>;
    fn query_subtree(&self, query: &SubtreeQuery) -> Result<SemanticSubtree, HostBridgeError>;
    fn describe_action(&self, action: &str) -> Option<ActionDescriptor>;
    fn dispatch_action(&mut self, request: ActionRequest) -> Result<DispatchOutcome, ActionError>;
    fn declare_native_island(
        &mut self,
        plugin_id: &str,
        key: &SemanticKey,
        island: NativeIslandData,
    ) -> Result<(), HostBridgeError>;
    fn revoke_native_island(
        &mut self,
        plugin_id: &str,
        key: &SemanticKey,
    ) -> Result<(), HostBridgeError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopHostBridge;

impl PluginHostBridge for NoopHostBridge {
    fn observe_summary(&self) -> Result<SemanticSummary, HostBridgeError> {
        Err(HostBridgeError::Unavailable(
            "no host bridge attached".to_string(),
        ))
    }

    fn query_node(&self, _key: &SemanticKey) -> Result<Option<SemanticNode>, HostBridgeError> {
        Err(HostBridgeError::Unavailable(
            "no host bridge attached".to_string(),
        ))
    }

    fn query_subtree(&self, _query: &SubtreeQuery) -> Result<SemanticSubtree, HostBridgeError> {
        Err(HostBridgeError::Unavailable(
            "no host bridge attached".to_string(),
        ))
    }

    fn describe_action(&self, _action: &str) -> Option<ActionDescriptor> {
        None
    }

    fn dispatch_action(&mut self, request: ActionRequest) -> Result<DispatchOutcome, ActionError> {
        Err(ActionError::UnknownAction {
            action: request.action,
        })
    }

    fn declare_native_island(
        &mut self,
        _plugin_id: &str,
        _key: &SemanticKey,
        _island: NativeIslandData,
    ) -> Result<(), HostBridgeError> {
        Err(HostBridgeError::Unavailable(
            "no host bridge attached".to_string(),
        ))
    }

    fn revoke_native_island(
        &mut self,
        _plugin_id: &str,
        _key: &SemanticKey,
    ) -> Result<(), HostBridgeError> {
        Ok(())
    }
}

/// Scoped host facade passed to plugin lifecycle calls.
///
/// Shared by static and WASM plugins to enforce trusted plugin identity binding,
/// dual default-deny capability checks, payload size limits, and native island tracking.
pub struct HostServices<'a> {
    plugin_id: PluginId,
    plugin_key: &'a str,
    capabilities: &'a CapabilityHandle,
    registry: &'a mut RegistryHandle,
    bridge: &'a mut dyn PluginHostBridge,
    declared_islands: &'a mut BTreeSet<SemanticKey>,
    diagnostic_logs: &'a mut Vec<PluginLogEntry>,
    max_host_payload_bytes: usize,
}

impl<'a> HostServices<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        plugin_id: PluginId,
        plugin_key: &'a str,
        capabilities: &'a CapabilityHandle,
        registry: &'a mut RegistryHandle,
        bridge: &'a mut dyn PluginHostBridge,
        declared_islands: &'a mut BTreeSet<SemanticKey>,
        diagnostic_logs: &'a mut Vec<PluginLogEntry>,
        max_host_payload_bytes: usize,
    ) -> Self {
        Self {
            plugin_id,
            plugin_key,
            capabilities,
            registry,
            bridge,
            declared_islands,
            diagnostic_logs,
            max_host_payload_bytes,
        }
    }

    pub fn plugin_id(&self) -> PluginId {
        self.plugin_id
    }

    pub fn plugin_key(&self) -> &str {
        self.plugin_key
    }

    pub fn max_host_payload_bytes(&self) -> usize {
        self.max_host_payload_bytes
    }

    pub fn check_payload_size(&self, payload_len: usize) -> Result<(), HostBridgeError> {
        if payload_len > self.max_host_payload_bytes {
            return Err(HostBridgeError::PayloadTooLarge {
                actual: payload_len,
                max: self.max_host_payload_bytes,
            });
        }
        Ok(())
    }

    /// Returns a semantic tree summary; requires `semantic.read`.
    pub fn observe_summary(&self) -> Result<SemanticSummary, HostBridgeError> {
        if self
            .capabilities
            .evaluate(CAPABILITY_SEMANTIC_READ, ActionRisk::Read, None)
            != CapabilityEffect::Allow
        {
            return Err(HostBridgeError::PermissionDenied(format!(
                "plugin `{}` lacks `{CAPABILITY_SEMANTIC_READ}` capability",
                self.plugin_key
            )));
        }
        self.bridge.observe_summary()
    }

    /// Queries a single semantic node, evaluating `semantic.read` against `key`.
    pub fn query_node(&self, key: &SemanticKey) -> Result<Option<SemanticNode>, HostBridgeError> {
        if self
            .capabilities
            .evaluate(CAPABILITY_SEMANTIC_READ, ActionRisk::Read, Some(key))
            != CapabilityEffect::Allow
        {
            return Err(HostBridgeError::PermissionDenied(format!(
                "plugin `{}` denied `{CAPABILITY_SEMANTIC_READ}` on `{key}`",
                self.plugin_key
            )));
        }
        self.bridge.query_node(key)
    }

    /// Queries a semantic subtree, evaluating `semantic.read` against `query.root_key`.
    pub fn query_subtree(&self, query: &SubtreeQuery) -> Result<SemanticSubtree, HostBridgeError> {
        if self.capabilities.evaluate(
            CAPABILITY_SEMANTIC_READ,
            ActionRisk::Read,
            query.root_key.as_ref(),
        ) != CapabilityEffect::Allow
        {
            return Err(HostBridgeError::PermissionDenied(format!(
                "plugin `{}` denied `{CAPABILITY_SEMANTIC_READ}` for subtree query",
                self.plugin_key
            )));
        }
        self.bridge.query_subtree(query)
    }

    /// Dispatches an action bound to the trusted `Actor::plugin(plugin_key)`.
    ///
    /// Forwards requests to `PluginHostBridge::dispatch_action` on `Allow` or
    /// `RequireApproval` (delegating approval handling to the bridge) and rejects `Deny`.
    pub fn dispatch_action(
        &mut self,
        action: impl Into<String>,
        target: Option<SemanticKey>,
        params: Value,
        expected_revision: Option<Revision>,
    ) -> Result<DispatchOutcome, ActionError> {
        let action_name = action.into();
        let actor = Actor::plugin(self.plugin_key);
        let risk = self
            .bridge
            .describe_action(&action_name)
            .map(|descriptor| descriptor.risk)
            .unwrap_or(ActionRisk::Write);

        let effect = self
            .capabilities
            .evaluate(&action_name, risk, target.as_ref());
        if effect == CapabilityEffect::Deny {
            return Err(ActionError::PermissionDenied {
                actor,
                action: action_name,
                reason: "denied by plugin runtime capability policy".to_string(),
            });
        }

        let mut request = ActionRequest::new(actor, action_name, params);
        if let Some(target_key) = target {
            request = request.with_target(target_key);
        }
        if let Some(revision) = expected_revision {
            request = request.with_expected_revision(revision);
        }
        self.bridge.dispatch_action(request)
    }

    pub fn register_contribution(
        &mut self,
        extension_point_id: ExtensionPointId,
        data: Value,
    ) -> Result<ContributionId, RegistryError> {
        self.registry.register_contribution(
            self.plugin_id,
            self.capabilities,
            extension_point_id,
            data,
        )
    }

    pub fn unregister_contribution(
        &mut self,
        contribution_id: ContributionId,
    ) -> Result<(), RegistryError> {
        self.registry
            .unregister_contribution(self.plugin_id, self.plugin_key, contribution_id)
            .map(|_| ())
    }

    pub fn list_extension_points(&self) -> Vec<ExtensionPointId> {
        self.registry.list_extension_points()
    }

    /// Declares a `NativeViewIsland` boundary after checking `island.declare` against `key`.
    ///
    /// Overwrites `island.provider_plugin_id` with this plugin's trusted key and tracks
    /// `key` for automatic reclamation on deactivation, unload, or failure.
    pub fn declare_native_island(
        &mut self,
        key: SemanticKey,
        mut island: NativeIslandData,
    ) -> Result<(), HostBridgeError> {
        if self
            .capabilities
            .evaluate(CAPABILITY_ISLAND_DECLARE, ActionRisk::Write, Some(&key))
            != CapabilityEffect::Allow
        {
            return Err(HostBridgeError::PermissionDenied(format!(
                "plugin `{}` denied `{CAPABILITY_ISLAND_DECLARE}` on `{key}`",
                self.plugin_key
            )));
        }
        island.provider_plugin_id = Some(self.plugin_key.to_string());
        self.bridge
            .declare_native_island(self.plugin_key, &key, island)?;
        self.declared_islands.insert(key);
        Ok(())
    }

    /// Revokes a `NativeViewIsland` boundary after checking `island.declare` against `key`.
    pub fn revoke_native_island(&mut self, key: &SemanticKey) -> Result<(), HostBridgeError> {
        if self
            .capabilities
            .evaluate(CAPABILITY_ISLAND_DECLARE, ActionRisk::Write, Some(key))
            != CapabilityEffect::Allow
        {
            return Err(HostBridgeError::PermissionDenied(format!(
                "plugin `{}` denied `{CAPABILITY_ISLAND_DECLARE}` on `{key}`",
                self.plugin_key
            )));
        }
        self.bridge.revoke_native_island(self.plugin_key, key)?;
        self.declared_islands.remove(key);
        Ok(())
    }

    /// Appends a diagnostic log entry, truncating `message` to `max_host_payload_bytes`
    /// and evicting the oldest entry once `MAX_DIAGNOSTIC_LOG_ENTRIES` is reached.
    pub fn log(&mut self, level: PluginLogLevel, mut message: String) {
        if message.len() > self.max_host_payload_bytes {
            let mut end = self.max_host_payload_bytes;
            while end > 0 && !message.is_char_boundary(end) {
                end -= 1;
            }
            message.truncate(end);
        }
        if self.diagnostic_logs.len() >= MAX_DIAGNOSTIC_LOG_ENTRIES {
            self.diagnostic_logs.remove(0);
        }
        self.diagnostic_logs.push(PluginLogEntry {
            plugin_key: self.plugin_key.to_string(),
            level,
            message,
        });
    }
}
