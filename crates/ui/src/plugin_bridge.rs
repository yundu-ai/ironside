//! Thin host bridge adapting [`AgentKernel`] to [`PluginHostBridge`].

use std::collections::BTreeMap;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, DispatchOutcome, SemanticSubtree,
    SemanticSummary, SubtreeQuery,
};
use ironside_core::semantic::{NativeIslandData, SemanticKey, SemanticNode};
use ironside_kernel::{AgentKernel, InMemoryKernelStore, KernelApp, KernelStore};
use ironside_plugins::api::PluginHostBridge;
use ironside_plugins::error::HostBridgeError;

/// Adapts a mutable [`AgentKernel`] reference into a [`PluginHostBridge`].
///
/// Delegates semantic queries and action dispatch directly to the kernel's
/// 6-step deterministic pipeline while maintaining plugin-scoped
/// `NativeViewIsland` declarations keyed by `(plugin_id, SemanticKey)`.
pub struct KernelPluginBridge<'a, A: KernelApp, St: KernelStore = InMemoryKernelStore> {
    kernel: &'a mut AgentKernel<A, St>,
    declared_islands: BTreeMap<(String, SemanticKey), NativeIslandData>,
}

impl<'a, A: KernelApp, St: KernelStore> KernelPluginBridge<'a, A, St> {
    /// Creates a bridge around `kernel` with an empty native island registry.
    pub fn new(kernel: &'a mut AgentKernel<A, St>) -> Self {
        Self {
            kernel,
            declared_islands: BTreeMap::new(),
        }
    }

    pub fn kernel(&self) -> &AgentKernel<A, St> {
        self.kernel
    }

    pub fn kernel_mut(&mut self) -> &mut AgentKernel<A, St> {
        self.kernel
    }

    /// Returns all currently declared native view islands indexed by `(plugin_id, SemanticKey)`.
    pub fn declared_islands(&self) -> &BTreeMap<(String, SemanticKey), NativeIslandData> {
        &self.declared_islands
    }

    /// Looks up the native view island declared by `plugin_id` at `key`.
    pub fn declared_island(&self, plugin_id: &str, key: &SemanticKey) -> Option<&NativeIslandData> {
        self.declared_islands
            .iter()
            .find_map(|((owner, island_key), data)| {
                (owner == plugin_id && island_key == key).then_some(data)
            })
    }

    /// Returns all native view islands currently declared by `plugin_id`.
    pub fn declared_islands_for_plugin(
        &self,
        plugin_id: &str,
    ) -> Vec<(&SemanticKey, &NativeIslandData)> {
        self.declared_islands
            .iter()
            .filter_map(|((owner, key), data)| (owner == plugin_id).then_some((key, data)))
            .collect()
    }
}

impl<A, St> PluginHostBridge for KernelPluginBridge<'_, A, St>
where
    A: KernelApp + Send,
    St: KernelStore + Send,
{
    fn observe_summary(&self) -> Result<SemanticSummary, HostBridgeError> {
        Ok(self.kernel.observe_summary())
    }

    fn query_node(&self, key: &SemanticKey) -> Result<Option<SemanticNode>, HostBridgeError> {
        Ok(self.kernel.semantic_tree().get_by_key(key).cloned())
    }

    fn query_subtree(&self, query: &SubtreeQuery) -> Result<SemanticSubtree, HostBridgeError> {
        self.kernel.query_subtree(query).map_err(|err| match err {
            ActionError::TargetNotFound { target } => {
                HostBridgeError::NotFound(format!("semantic key `{target}` not found"))
            }
            ActionError::PermissionDenied { reason, .. } => {
                HostBridgeError::PermissionDenied(reason)
            }
            ActionError::InvalidParams { reason } => HostBridgeError::InvalidArgument(reason),
            other => HostBridgeError::Internal(other.to_string()),
        })
    }

    fn describe_action(&self, action: &str) -> Option<ActionDescriptor> {
        self.kernel
            .actions()
            .into_iter()
            .find(|descriptor| descriptor.name == action)
    }

    fn dispatch_action(&mut self, request: ActionRequest) -> Result<DispatchOutcome, ActionError> {
        self.kernel.dispatch(request)
    }

    fn declare_native_island(
        &mut self,
        plugin_id: &str,
        key: &SemanticKey,
        mut island: NativeIslandData,
    ) -> Result<(), HostBridgeError> {
        if plugin_id.trim().is_empty() {
            return Err(HostBridgeError::InvalidArgument(
                "plugin_id must not be empty".to_string(),
            ));
        }
        if island.host_kind.trim().is_empty() {
            return Err(HostBridgeError::InvalidArgument(
                "native island host_kind must not be empty".to_string(),
            ));
        }
        island.provider_plugin_id = Some(plugin_id.to_string());
        self.declared_islands
            .insert((plugin_id.to_string(), key.clone()), island);
        Ok(())
    }

    fn revoke_native_island(
        &mut self,
        plugin_id: &str,
        key: &SemanticKey,
    ) -> Result<(), HostBridgeError> {
        self.declared_islands
            .remove(&(plugin_id.to_string(), key.clone()));
        Ok(())
    }
}
