use ironside_core::agent::{ActionError, DispatchOutcome, SemanticSummary};
use ironside_core::semantic::{SemanticNode, SemanticRole};
use serde_json::Value;

use crate::api::{ContributionId, PluginContext, PluginLogLevel};
use crate::error::{HostBridgeError, RegistryError};

pub(crate) mod raw {
    wasmtime::component::bindgen!({
        path: "wit",
        world: "ironside-plugin",
    });
}

pub(crate) use raw::IronsidePlugin;
pub(crate) use raw::ironside::plugin::{
    action_dispatch, diagnostics, extension_registry, native_island, semantic_read, types,
};

pub(crate) fn host_error(
    code: types::HostErrorCode,
    message: impl Into<String>,
) -> types::HostError {
    types::HostError {
        code,
        message: message.into(),
    }
}

pub(crate) fn map_log_level(level: types::LogLevel) -> PluginLogLevel {
    match level {
        types::LogLevel::Trace => PluginLogLevel::Trace,
        types::LogLevel::Debug => PluginLogLevel::Debug,
        types::LogLevel::Info => PluginLogLevel::Info,
        types::LogLevel::Warn => PluginLogLevel::Warn,
        types::LogLevel::Error => PluginLogLevel::Error,
    }
}

pub(crate) fn map_plugin_context(context: &PluginContext) -> types::PluginContext {
    let granted_capabilities = context
        .capabilities
        .granted_capabilities()
        .map(|grants| grants.iter().cloned().collect())
        .unwrap_or_default();
    types::PluginContext {
        plugin_id: context.plugin_key.clone(),
        host_api_version: context.host_api_version.clone(),
        granted_capabilities,
    }
}

pub(crate) fn map_host_bridge_error(err: HostBridgeError) -> types::HostError {
    let code = match &err {
        HostBridgeError::PermissionDenied(_) => types::HostErrorCode::PermissionDenied,
        HostBridgeError::InvalidArgument(_) => types::HostErrorCode::InvalidArgument,
        HostBridgeError::NotFound(_) => types::HostErrorCode::NotFound,
        HostBridgeError::PayloadTooLarge { .. } => types::HostErrorCode::PayloadTooLarge,
        HostBridgeError::Unavailable(_) => types::HostErrorCode::HostUnavailable,
        HostBridgeError::Internal(_) => types::HostErrorCode::Internal,
    };
    host_error(code, err.to_string())
}

pub(crate) fn map_action_error(err: ActionError) -> types::HostError {
    let code = match &err {
        ActionError::PermissionDenied { .. } => types::HostErrorCode::PermissionDenied,
        ActionError::UnknownAction { .. }
        | ActionError::TargetNotFound { .. }
        | ActionError::ApprovalNotFound { .. } => types::HostErrorCode::NotFound,
        ActionError::InvalidParams { .. }
        | ActionError::ApprovalNotPending { .. }
        | ActionError::ApprovalStale { .. } => types::HostErrorCode::InvalidArgument,
        ActionError::RevisionConflict { .. } => types::HostErrorCode::RevisionConflict,
        ActionError::LeaseConflict { .. } => types::HostErrorCode::LeaseConflict,
        ActionError::ExecutionFailed { .. }
        | ActionError::InvalidSemanticTree { .. }
        | ActionError::StorageFailed { .. } => types::HostErrorCode::Internal,
    };
    host_error(code, err.to_string())
}

pub(crate) fn map_registry_error(err: RegistryError) -> types::HostError {
    let code = match &err {
        RegistryError::ExtensionPointNotFound(_) => types::HostErrorCode::ExtensionPointNotFound,
        RegistryError::PermissionDenied { .. } | RegistryError::NotContributionOwner { .. } => {
            types::HostErrorCode::PermissionDenied
        }
        RegistryError::ContributionNotFound(_) => types::HostErrorCode::NotFound,
        RegistryError::InvalidExtensionPointId { .. }
        | RegistryError::ExtensionPointAlreadyDefined(_)
        | RegistryError::QuotaExceeded { .. }
        | RegistryError::SingleContributionOnly { .. } => types::HostErrorCode::InvalidArgument,
    };
    host_error(code, err.to_string())
}

pub(crate) fn map_summary(
    summary: SemanticSummary,
    max_bytes: usize,
) -> Result<types::SemanticSummaryView, types::HostError> {
    let summary_json = serde_json::to_string(&summary).map_err(|err| {
        host_error(
            types::HostErrorCode::Internal,
            format!("failed to serialize semantic summary: {err}"),
        )
    })?;
    if summary_json.len() > max_bytes {
        return Err(host_error(
            types::HostErrorCode::PayloadTooLarge,
            format!(
                "serialized summary exceeds max payload size ({} > {max_bytes} bytes)",
                summary_json.len()
            ),
        ));
    }
    Ok(types::SemanticSummaryView {
        revision: summary.revision.value(),
        total_nodes: u32::try_from(summary.total_nodes).unwrap_or(u32::MAX),
        pending_approvals: u32::try_from(summary.pending_approvals).unwrap_or(u32::MAX),
        summary_json,
    })
}

pub(crate) fn map_node(node: SemanticNode, child_keys: Vec<String>) -> types::SemanticNodeView {
    let fallback_summary = node.fallback_summary();
    let role = serialize_semantic_role(node.role);
    let actions = node.actions.into_iter().map(|a| a.action).collect();
    types::SemanticNodeView {
        key: node.key.to_string(),
        role,
        label: node.label,
        value: node.value,
        description: node.description,
        fallback_summary,
        actions,
        child_keys,
    }
}

pub(crate) fn serialize_semantic_role(role: SemanticRole) -> String {
    serde_json::to_value(role)
        .ok()
        .and_then(|value| value.as_str().map(ToOwned::to_owned))
        .unwrap_or_else(|| format!("{role:?}").to_lowercase())
}

pub(crate) fn parse_semantic_role(raw: &str) -> Result<SemanticRole, types::HostError> {
    serde_json::from_value(Value::String(raw.to_string())).map_err(|err| {
        host_error(
            types::HostErrorCode::InvalidArgument,
            format!("invalid semantic role `{raw}`: {err}"),
        )
    })
}

pub(crate) fn map_dispatch_outcome(
    outcome: DispatchOutcome,
    max_bytes: usize,
) -> Result<types::ActionResult, types::HostError> {
    match outcome {
        DispatchOutcome::Applied(applied) => {
            let output_json = serde_json::to_string(&applied.output).map_err(|err| {
                host_error(
                    types::HostErrorCode::Internal,
                    format!("failed to serialize action output: {err}"),
                )
            })?;
            if output_json.len() > max_bytes {
                return Err(host_error(
                    types::HostErrorCode::PayloadTooLarge,
                    format!(
                        "action output exceeds max payload size ({} > {max_bytes} bytes)",
                        output_json.len()
                    ),
                ));
            }
            Ok(types::ActionResult::Applied(types::ActionApplied {
                revision: applied.revision.value(),
                output_json,
            }))
        }
        DispatchOutcome::PendingApproval(record) => Ok(types::ActionResult::PendingApproval(
            types::PendingApprovalInfo {
                approval_id: record.id.value(),
                impact_summary: record.impact_summary,
            },
        )),
    }
}

pub(crate) fn parse_contribution_id(raw: &str) -> Result<ContributionId, types::HostError> {
    let digits = raw.strip_prefix("contribution:").unwrap_or(raw);
    digits.parse::<u64>().map(ContributionId::new).map_err(|_| {
        host_error(
            types::HostErrorCode::InvalidArgument,
            format!("invalid contribution id `{raw}`"),
        )
    })
}
