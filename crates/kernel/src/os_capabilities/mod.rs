//! `AgentKernel` governance integration for all eight native OS capability domains (ADR-0035).
//!
//! All `os.*` invocations flow through the deterministic six-stage `AgentKernel::dispatch`
//! pipeline: validation -> Default-Deny `CapabilityPolicy` -> revision check -> `EditLease` ->
//! `Approval` gating -> execution & `ActionLog` persistence.

mod app;
mod audit;
mod dispatch;
mod gateway;
mod policy;

pub use app::OsCapabilitiesApp;
pub use audit::{OsCapabilityAuditEntry, OsCapabilityAuditVerdict, domain_semantic_key};
pub use gateway::OsCapabilityGateway;
pub use policy::{
    default_os_capability_descriptors, os_capability_agent_governed_policy,
    os_capability_default_deny_policy, require_approval_for_high_sensitivity_os,
};
