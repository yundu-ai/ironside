use std::sync::mpsc::{self, SyncSender};

use ironside_core::agent::{
    ActionError, DispatchOutcome, Revision, SemanticSubtree, SemanticSummary, SubtreeQuery,
};
use ironside_core::semantic::{NativeIslandData, SemanticKey, SemanticNode};
use serde_json::Value;
use wasmtime::{ResourceLimiter, StoreLimits, StoreLimitsBuilder};

use crate::api::{ContributionId, ExtensionPointId, HostServices, PluginLogLevel};
use crate::error::{HostBridgeError, RegistryError};
use crate::runtime::SandboxLimits;

use super::bindings::{
    action_dispatch, diagnostics, extension_registry, host_error, map_action_error,
    map_dispatch_outcome, map_host_bridge_error, map_log_level, map_node, map_registry_error,
    map_summary, native_island, parse_contribution_id, parse_semantic_role, semantic_read, types,
};

pub(crate) struct SandboxResourceLimiter {
    inner: StoreLimits,
    max_memory_bytes: usize,
    pub(crate) memory_limit_exceeded: bool,
}

impl SandboxResourceLimiter {
    pub(crate) fn new(limits: &SandboxLimits) -> Self {
        let inner = StoreLimitsBuilder::new()
            .memory_size(limits.max_memory_bytes)
            .table_elements(limits.max_table_elements)
            .instances(limits.max_instances)
            .trap_on_grow_failure(true)
            .build();
        Self {
            inner,
            max_memory_bytes: limits.max_memory_bytes,
            memory_limit_exceeded: false,
        }
    }
}

impl ResourceLimiter for SandboxResourceLimiter {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        if desired > self.max_memory_bytes {
            self.memory_limit_exceeded = true;
        }
        self.inner.memory_growing(current, desired, maximum)
    }

    fn memory_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        self.memory_limit_exceeded = true;
        self.inner.memory_grow_failed(error)
    }

    fn table_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        self.inner.table_growing(current, desired, maximum)
    }

    fn table_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        self.inner.table_grow_failed(error)
    }

    fn instances(&self) -> usize {
        self.inner.instances()
    }

    fn tables(&self) -> usize {
        self.inner.tables()
    }

    fn memories(&self) -> usize {
        self.inner.memories()
    }
}

pub(crate) type NodeWithChildren = (SemanticNode, Vec<String>);

pub(crate) enum HostCall {
    ObserveSummary(SyncSender<Result<SemanticSummary, HostBridgeError>>),
    QueryNode {
        key: SemanticKey,
        reply: SyncSender<Result<Option<NodeWithChildren>, HostBridgeError>>,
    },
    QuerySubtree {
        query: SubtreeQuery,
        reply: SyncSender<Result<SemanticSubtree, HostBridgeError>>,
    },
    DispatchAction {
        action: String,
        target: Option<SemanticKey>,
        params: Value,
        expected_revision: Option<Revision>,
        reply: SyncSender<Result<DispatchOutcome, ActionError>>,
    },
    RegisterContribution {
        extension_point: ExtensionPointId,
        data: Value,
        reply: SyncSender<Result<ContributionId, RegistryError>>,
    },
    UnregisterContribution {
        contribution_id: ContributionId,
        reply: SyncSender<Result<(), RegistryError>>,
    },
    ListExtensionPoints(SyncSender<Vec<ExtensionPointId>>),
    DeclareNativeIsland {
        key: SemanticKey,
        island: NativeIslandData,
        reply: SyncSender<Result<(), HostBridgeError>>,
    },
    RevokeNativeIsland {
        key: SemanticKey,
        reply: SyncSender<Result<(), HostBridgeError>>,
    },
    Log {
        level: PluginLogLevel,
        message: String,
        reply: SyncSender<()>,
    },
}

pub(crate) fn dispatch_host_call(host: &mut HostServices<'_>, call: HostCall) {
    match call {
        HostCall::ObserveSummary(reply) => {
            let _ = reply.send(host.observe_summary());
        }
        HostCall::QueryNode { key, reply } => {
            let result = host.query_node(&key).map(|maybe_node| {
                maybe_node.map(|node| {
                    let child_keys = resolve_child_keys(host, &node);
                    (node, child_keys)
                })
            });
            let _ = reply.send(result);
        }
        HostCall::QuerySubtree { query, reply } => {
            let _ = reply.send(host.query_subtree(&query));
        }
        HostCall::DispatchAction {
            action,
            target,
            params,
            expected_revision,
            reply,
        } => {
            let _ = reply.send(host.dispatch_action(action, target, params, expected_revision));
        }
        HostCall::RegisterContribution {
            extension_point,
            data,
            reply,
        } => {
            let _ = reply.send(host.register_contribution(extension_point, data));
        }
        HostCall::UnregisterContribution {
            contribution_id,
            reply,
        } => {
            let _ = reply.send(host.unregister_contribution(contribution_id));
        }
        HostCall::ListExtensionPoints(reply) => {
            let _ = reply.send(host.list_extension_points());
        }
        HostCall::DeclareNativeIsland { key, island, reply } => {
            let _ = reply.send(host.declare_native_island(key, island));
        }
        HostCall::RevokeNativeIsland { key, reply } => {
            let _ = reply.send(host.revoke_native_island(&key));
        }
        HostCall::Log {
            level,
            message,
            reply,
        } => {
            host.log(level, message);
            let _ = reply.send(());
        }
    }
}

fn resolve_child_keys(host: &HostServices<'_>, node: &SemanticNode) -> Vec<String> {
    if node.children.is_empty() {
        return Vec::new();
    }
    let query = SubtreeQuery {
        root_key: Some(node.key.clone()),
        roles: None,
        offset: 0,
        limit: None,
    };
    let Ok(subtree) = host.query_subtree(&query) else {
        return Vec::new();
    };
    node.children
        .iter()
        .filter_map(|child_id| {
            subtree
                .nodes
                .iter()
                .find(|candidate| candidate.id == *child_id)
                .map(|candidate| candidate.key.to_string())
        })
        .collect()
}

pub(crate) struct PluginStoreState {
    pub(crate) max_host_payload_bytes: usize,
    pub(crate) limiter: SandboxResourceLimiter,
    pub(crate) host_tx: Option<SyncSender<HostCall>>,
}

impl PluginStoreState {
    pub(crate) fn new(limits: &SandboxLimits) -> Self {
        Self {
            max_host_payload_bytes: limits.max_host_payload_bytes,
            limiter: SandboxResourceLimiter::new(limits),
            host_tx: None,
        }
    }

    fn check_payload_len(&self, len: usize, field: &str) -> Result<(), types::HostError> {
        if len > self.max_host_payload_bytes {
            return Err(host_error(
                types::HostErrorCode::PayloadTooLarge,
                format!(
                    "{field} exceeds max host payload size ({len} > {} bytes)",
                    self.max_host_payload_bytes
                ),
            ));
        }
        Ok(())
    }

    fn call_host<R>(
        &self,
        build: impl FnOnce(SyncSender<R>) -> HostCall,
    ) -> Result<R, types::HostError> {
        let Some(tx) = &self.host_tx else {
            return Err(host_error(
                types::HostErrorCode::HostUnavailable,
                "host services are not attached to this call",
            ));
        };
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        tx.send(build(reply_tx)).map_err(|_| {
            host_error(
                types::HostErrorCode::HostUnavailable,
                "host call channel closed",
            )
        })?;
        reply_rx.recv().map_err(|_| {
            host_error(
                types::HostErrorCode::HostUnavailable,
                "host call reply channel closed",
            )
        })
    }
}

impl types::Host for PluginStoreState {}

impl semantic_read::Host for PluginStoreState {
    fn observe_summary(&mut self) -> Result<types::SemanticSummaryView, types::HostError> {
        let summary = self
            .call_host(HostCall::ObserveSummary)?
            .map_err(map_host_bridge_error)?;
        map_summary(summary, self.max_host_payload_bytes)
    }

    fn get_node(
        &mut self,
        key: String,
    ) -> Result<Option<types::SemanticNodeView>, types::HostError> {
        self.check_payload_len(key.len(), "semantic key")?;
        let parsed_key = SemanticKey::new(key).map_err(|err| {
            host_error(
                types::HostErrorCode::InvalidArgument,
                format!("invalid semantic key: {err}"),
            )
        })?;
        let maybe_node = self
            .call_host(|reply| HostCall::QueryNode {
                key: parsed_key,
                reply,
            })?
            .map_err(map_host_bridge_error)?;
        Ok(maybe_node.map(|(node, child_keys)| map_node(node, child_keys)))
    }

    fn query_subtree(
        &mut self,
        root_key: Option<String>,
        roles: Option<Vec<String>>,
        offset: u32,
        limit: Option<u32>,
    ) -> Result<String, types::HostError> {
        let parsed_root = match root_key {
            Some(raw) => {
                self.check_payload_len(raw.len(), "root_key")?;
                Some(SemanticKey::new(raw).map_err(|err| {
                    host_error(
                        types::HostErrorCode::InvalidArgument,
                        format!("invalid root_key: {err}"),
                    )
                })?)
            }
            None => None,
        };
        let parsed_roles = match roles {
            Some(list) => {
                let mut parsed = Vec::with_capacity(list.len());
                for raw in list {
                    self.check_payload_len(raw.len(), "role")?;
                    parsed.push(parse_semantic_role(&raw)?);
                }
                Some(parsed)
            }
            None => None,
        };
        let query = SubtreeQuery {
            root_key: parsed_root,
            roles: parsed_roles,
            offset: offset as usize,
            limit: limit.map(|v| v as usize),
        };
        let subtree = self
            .call_host(|reply| HostCall::QuerySubtree { query, reply })?
            .map_err(map_host_bridge_error)?;
        let json = serde_json::to_string(&subtree).map_err(|err| {
            host_error(
                types::HostErrorCode::Internal,
                format!("failed to serialize semantic subtree: {err}"),
            )
        })?;
        self.check_payload_len(json.len(), "subtree response")?;
        Ok(json)
    }
}

impl action_dispatch::Host for PluginStoreState {
    fn dispatch(
        &mut self,
        call: types::ActionCall,
    ) -> Result<types::ActionResult, types::HostError> {
        self.check_payload_len(call.action.len(), "action name")?;
        self.check_payload_len(call.params_json.len(), "params_json")?;
        if let Some(target) = &call.target {
            self.check_payload_len(target.len(), "target key")?;
        }
        if call.action.trim().is_empty() {
            return Err(host_error(
                types::HostErrorCode::InvalidArgument,
                "action name must not be empty",
            ));
        }

        let target = match call.target {
            Some(raw) => Some(SemanticKey::new(raw).map_err(|err| {
                host_error(
                    types::HostErrorCode::InvalidArgument,
                    format!("invalid target semantic key: {err}"),
                )
            })?),
            None => None,
        };
        let params: Value = serde_json::from_str(&call.params_json).map_err(|err| {
            host_error(
                types::HostErrorCode::InvalidArgument,
                format!("invalid params_json: {err}"),
            )
        })?;
        let expected_revision = call.expected_revision.map(Revision::new);

        let outcome = self
            .call_host(|reply| HostCall::DispatchAction {
                action: call.action,
                target,
                params,
                expected_revision,
                reply,
            })?
            .map_err(map_action_error)?;
        map_dispatch_outcome(outcome, self.max_host_payload_bytes)
    }
}

impl extension_registry::Host for PluginStoreState {
    fn register_contribution(
        &mut self,
        spec: types::ContributionSpec,
    ) -> Result<String, types::HostError> {
        self.check_payload_len(spec.extension_point.len(), "extension_point")?;
        self.check_payload_len(spec.data_json.len(), "data_json")?;
        let extension_point =
            ExtensionPointId::from_owned(spec.extension_point).map_err(map_registry_error)?;
        let data: Value = serde_json::from_str(&spec.data_json).map_err(|err| {
            host_error(
                types::HostErrorCode::InvalidArgument,
                format!("invalid contribution data_json: {err}"),
            )
        })?;
        let id = self
            .call_host(|reply| HostCall::RegisterContribution {
                extension_point,
                data,
                reply,
            })?
            .map_err(map_registry_error)?;
        Ok(id.to_string())
    }

    fn unregister_contribution(&mut self, contribution_id: String) -> Result<(), types::HostError> {
        self.check_payload_len(contribution_id.len(), "contribution_id")?;
        let parsed = parse_contribution_id(&contribution_id)?;
        self.call_host(|reply| HostCall::UnregisterContribution {
            contribution_id: parsed,
            reply,
        })?
        .map_err(map_registry_error)
    }

    fn list_extension_points(&mut self) -> Result<Vec<String>, types::HostError> {
        let points = self.call_host(HostCall::ListExtensionPoints)?;
        Ok(points.into_iter().map(|id| id.to_string()).collect())
    }
}

impl native_island::Host for PluginStoreState {
    fn declare_island(&mut self, spec: types::NativeIslandSpec) -> Result<(), types::HostError> {
        self.check_payload_len(spec.key.len(), "island key")?;
        self.check_payload_len(spec.host_kind.len(), "host_kind")?;
        if let Some(title) = &spec.title {
            self.check_payload_len(title.len(), "island title")?;
        }
        if spec.host_kind.trim().is_empty() {
            return Err(host_error(
                types::HostErrorCode::InvalidArgument,
                "native island host_kind must not be empty",
            ));
        }
        let key = SemanticKey::new(spec.key).map_err(|err| {
            host_error(
                types::HostErrorCode::InvalidArgument,
                format!("invalid native island key: {err}"),
            )
        })?;
        let island = NativeIslandData {
            host_kind: spec.host_kind,
            provider_plugin_id: None,
            title: spec.title,
            interactive: spec.interactive,
        };
        self.call_host(|reply| HostCall::DeclareNativeIsland { key, island, reply })?
            .map_err(map_host_bridge_error)
    }

    fn revoke_island(&mut self, key: String) -> Result<(), types::HostError> {
        self.check_payload_len(key.len(), "island key")?;
        let parsed = SemanticKey::new(key).map_err(|err| {
            host_error(
                types::HostErrorCode::InvalidArgument,
                format!("invalid native island key: {err}"),
            )
        })?;
        self.call_host(|reply| HostCall::RevokeNativeIsland { key: parsed, reply })?
            .map_err(map_host_bridge_error)
    }
}

impl diagnostics::Host for PluginStoreState {
    fn log(&mut self, level: types::LogLevel, message: String) {
        let mapped_level = map_log_level(level);
        let _ = self.call_host(|reply| HostCall::Log {
            level: mapped_level,
            message,
            reply,
        });
    }
}
