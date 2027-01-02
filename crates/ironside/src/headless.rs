//! High-level Sans-I/O headless `AgentKernel` session wrapper for CLI, MCP, and automated tests.

use ironside_core::agent::{
    ActionError, ActionRequest, Actor, DispatchOutcome, Revision, SemanticSummary,
};
use ironside_core::semantic::SemanticTree;
use ironside_kernel::{AgentKernel, KernelApp, KernelConfig, KernelMountError, StoreError};
use serde_json::Value;

/// Deterministic headless session wrapping an [`AgentKernel`] for structured observation and
/// typed `Action` dispatch with zero graphics, windowing, or network dependencies.
pub struct HeadlessSession<A: KernelApp> {
    kernel: AgentKernel<A>,
}

impl<A: KernelApp> HeadlessSession<A> {
    /// Mounts `app` using [`KernelConfig::default()`] (Default-Deny capability policy).
    pub fn mount(app: A) -> Result<Self, KernelMountError> {
        Ok(Self {
            kernel: AgentKernel::mount(app)?,
        })
    }

    /// Mounts `app` with an explicit [`KernelConfig`].
    pub fn mount_with_config(app: A, config: KernelConfig) -> Result<Self, KernelMountError> {
        Ok(Self {
            kernel: AgentKernel::mount_with_config(app, config)?,
        })
    }

    /// Wraps an already-mounted [`AgentKernel`].
    pub fn from_kernel(kernel: AgentKernel<A>) -> Self {
        Self { kernel }
    }

    /// Consumes the session and returns the underlying [`AgentKernel`].
    pub fn into_kernel(self) -> AgentKernel<A> {
        self.kernel
    }

    pub fn kernel(&self) -> &AgentKernel<A> {
        &self.kernel
    }

    pub fn kernel_mut(&mut self) -> &mut AgentKernel<A> {
        &mut self.kernel
    }

    pub fn revision(&self) -> Revision {
        self.kernel.revision()
    }

    pub fn semantic_tree(&self) -> &SemanticTree {
        self.kernel.semantic_tree()
    }

    /// Builds a compact [`SemanticSummary`] over the current [`SemanticTree`].
    pub fn observe_summary(&self) -> SemanticSummary {
        self.kernel.observe_summary()
    }

    /// Dispatches a typed [`ActionRequest`] through capability, validation, and concurrency checks.
    pub fn dispatch(&mut self, request: ActionRequest) -> Result<DispatchOutcome, ActionError> {
        self.kernel.dispatch(request)
    }

    /// Convenience helper dispatching an action as a human actor.
    pub fn dispatch_human(
        &mut self,
        actor_id: impl Into<String>,
        action: impl Into<String>,
        params: Value,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch(ActionRequest::new(Actor::human(actor_id), action, params))
    }

    /// Convenience helper dispatching an action as an AI Agent actor.
    pub fn dispatch_agent(
        &mut self,
        actor_id: impl Into<String>,
        action: impl Into<String>,
        params: Value,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch(ActionRequest::new(Actor::agent(actor_id), action, params))
    }

    /// Exports the deterministic `Action Log` as newline-delimited JSON (NDJSON).
    pub fn export_action_log_ndjson(&self) -> Result<String, StoreError> {
        self.kernel.export_action_log_ndjson()
    }

    /// Serializes the current [`SemanticSummary`] as a JSON value validated against Draft 2020-12
    /// when the `protocol` feature is enabled.
    #[cfg(feature = "protocol")]
    pub fn observe_summary_json(&self) -> Result<Value, String> {
        let value = serde_json::to_value(self.observe_summary())
            .map_err(|err| format!("failed to serialize SemanticSummary: {err}"))?;
        let schema = ironside_protocol::schema::export_core_schema(
            ironside_protocol::schema::CoreSchemaName::SemanticSummary,
        );
        ironside_protocol::schema::validate_instance(&schema, &value)
            .map_err(|err| format!("SemanticSummary schema validation failed: {err}"))?;
        Ok(value)
    }
}
