use std::fmt;

use crate::api::PluginId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestValidationError {
    InvalidPluginId {
        id: String,
        reason: String,
    },
    EmptyPluginName,
    EmptyEntryPoint,
    InvalidEntryPoint {
        entry: String,
        reason: String,
    },
    InvalidVersion {
        raw: String,
        reason: String,
    },
    InvalidApiVersionReq {
        raw: String,
        reason: String,
    },
    IncompatibleApiVersion {
        required: String,
        host: String,
    },
    InvalidLicense {
        raw: String,
        reason: String,
    },
    InvalidDependency {
        name: String,
        version: String,
        reason: String,
    },
    InvalidCapability {
        capability: String,
        reason: String,
    },
    InvalidContributionPoint {
        extension_point: String,
        reason: String,
    },
    InvalidActivationEvent {
        event: String,
        reason: String,
    },
    InvalidTarget {
        target: String,
        reason: String,
    },
    UnsupportedTarget {
        current: String,
        declared: Vec<String>,
    },
    TomlParse {
        reason: String,
    },
    TomlSerialize {
        reason: String,
    },
}

impl fmt::Display for ManifestValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPluginId { id, reason } => {
                write!(f, "invalid plugin id `{id}`: {reason}")
            }
            Self::EmptyPluginName => write!(f, "plugin name must not be empty"),
            Self::EmptyEntryPoint => write!(f, "plugin entry must not be empty"),
            Self::InvalidEntryPoint { entry, reason } => {
                write!(f, "invalid plugin entry `{entry}`: {reason}")
            }
            Self::InvalidVersion { raw, reason } => {
                write!(f, "invalid SemVer 2.0.0 plugin version `{raw}`: {reason}")
            }
            Self::InvalidApiVersionReq { raw, reason } => {
                write!(
                    f,
                    "invalid plugin api version requirement `{raw}`: {reason}"
                )
            }
            Self::IncompatibleApiVersion { required, host } => write!(
                f,
                "plugin requires host api `{required}`, which is incompatible with host `{host}`"
            ),
            Self::InvalidLicense { raw, reason } => {
                write!(f, "invalid SPDX license expression `{raw}`: {reason}")
            }
            Self::InvalidDependency {
                name,
                version,
                reason,
            } => write!(f, "invalid dependency `{name}` (`{version}`): {reason}"),
            Self::InvalidCapability { capability, reason } => {
                write!(f, "invalid capability declaration `{capability}`: {reason}")
            }
            Self::InvalidContributionPoint {
                extension_point,
                reason,
            } => write!(
                f,
                "invalid contribution extension point `{extension_point}`: {reason}"
            ),
            Self::InvalidActivationEvent { event, reason } => {
                write!(f, "invalid activation event `{event}`: {reason}")
            }
            Self::InvalidTarget { target, reason } => {
                write!(f, "invalid target platform `{target}`: {reason}")
            }
            Self::UnsupportedTarget { current, declared } => write!(
                f,
                "current target `{current}` is not in declared targets {declared:?}"
            ),
            Self::TomlParse { reason } => write!(f, "failed to parse manifest TOML: {reason}"),
            Self::TomlSerialize { reason } => {
                write!(f, "failed to serialize manifest TOML: {reason}")
            }
        }
    }
}

impl std::error::Error for ManifestValidationError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    InvalidExtensionPointId {
        raw: String,
        reason: String,
    },
    ExtensionPointAlreadyDefined(String),
    ExtensionPointNotFound(String),
    PermissionDenied {
        plugin_key: String,
        extension_point: String,
        required_capability: String,
    },
    QuotaExceeded {
        plugin_key: String,
        extension_point: String,
        limit: usize,
    },
    SingleContributionOnly {
        extension_point: String,
    },
    ContributionNotFound(u64),
    NotContributionOwner {
        contribution_id: u64,
        plugin_key: String,
    },
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidExtensionPointId { raw, reason } => {
                write!(f, "invalid extension point id `{raw}`: {reason}")
            }
            Self::ExtensionPointAlreadyDefined(id) => {
                write!(f, "extension point `{id}` is already defined")
            }
            Self::ExtensionPointNotFound(id) => {
                write!(f, "extension point `{id}` is not registered")
            }
            Self::PermissionDenied {
                plugin_key,
                extension_point,
                required_capability,
            } => write!(
                f,
                "plugin `{plugin_key}` denied registration on `{extension_point}` (requires `{required_capability}`)"
            ),
            Self::QuotaExceeded {
                plugin_key,
                extension_point,
                limit,
            } => write!(
                f,
                "plugin `{plugin_key}` exceeded contribution quota ({limit}) for `{extension_point}`"
            ),
            Self::SingleContributionOnly { extension_point } => write!(
                f,
                "extension point `{extension_point}` allows only a single contribution"
            ),
            Self::ContributionNotFound(id) => write!(f, "contribution `{id}` not found"),
            Self::NotContributionOwner {
                contribution_id,
                plugin_key,
            } => write!(
                f,
                "plugin `{plugin_key}` does not own contribution `{contribution_id}`"
            ),
        }
    }
}

impl std::error::Error for RegistryError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostBridgeError {
    PermissionDenied(String),
    InvalidArgument(String),
    NotFound(String),
    PayloadTooLarge { actual: usize, max: usize },
    Unavailable(String),
    Internal(String),
}

impl fmt::Display for HostBridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PermissionDenied(reason) => write!(f, "host permission denied: {reason}"),
            Self::InvalidArgument(reason) => write!(f, "invalid host bridge argument: {reason}"),
            Self::NotFound(reason) => write!(f, "host resource not found: {reason}"),
            Self::PayloadTooLarge { actual, max } => {
                write!(
                    f,
                    "host payload too large: {actual} bytes > max {max} bytes"
                )
            }
            Self::Unavailable(reason) => write!(f, "host bridge unavailable: {reason}"),
            Self::Internal(reason) => write!(f, "host bridge internal error: {reason}"),
        }
    }
}

impl std::error::Error for HostBridgeError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginError {
    Manifest(ManifestValidationError),
    Registry(RegistryError),
    HostBridge(HostBridgeError),
    CapabilityDenied {
        plugin_id: String,
        capability: String,
    },
    PluginNotFound(PluginId),
    DuplicatePluginId(String),
    InvalidStateTransition {
        plugin_id: PluginId,
        from: String,
        to: String,
    },
    RuntimeMismatch {
        expected: String,
        actual: String,
    },
    LifecycleFailed {
        plugin_id: PluginId,
        phase: &'static str,
        reason: String,
    },
    WasmSandboxUnavailable,
    WasmCompile(String),
    FuelExhausted {
        plugin_id: String,
        limit: u64,
    },
    ExecutionTimeout {
        plugin_id: String,
    },
    MemoryLimitExceeded {
        plugin_id: String,
        max_bytes: usize,
    },
    SandboxTrap {
        plugin_id: String,
        message: String,
    },
    PayloadTooLarge {
        plugin_id: String,
        actual: usize,
        max: usize,
    },
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Manifest(err) => write!(f, "manifest validation failed: {err}"),
            Self::Registry(err) => write!(f, "extension registry error: {err}"),
            Self::HostBridge(err) => write!(f, "host bridge error: {err}"),
            Self::CapabilityDenied {
                plugin_id,
                capability,
            } => write!(
                f,
                "plugin `{plugin_id}` denied capability `{capability}` by Default-Deny policy"
            ),
            Self::PluginNotFound(id) => write!(f, "plugin `{id}` not found"),
            Self::DuplicatePluginId(key) => write!(f, "plugin `{key}` is already loaded"),
            Self::InvalidStateTransition {
                plugin_id,
                from,
                to,
            } => write!(
                f,
                "invalid state transition for plugin `{plugin_id}`: `{from}` -> `{to}`"
            ),
            Self::RuntimeMismatch { expected, actual } => write!(
                f,
                "plugin runtime mismatch: expected `{expected}`, got `{actual}`"
            ),
            Self::LifecycleFailed {
                plugin_id,
                phase,
                reason,
            } => write!(f, "plugin `{plugin_id}` failed during `{phase}`: {reason}"),
            Self::WasmSandboxUnavailable => {
                write!(f, "wasm-sandbox feature is disabled in this build")
            }
            Self::WasmCompile(reason) => write!(f, "failed to compile wasm component: {reason}"),
            Self::FuelExhausted { plugin_id, limit } => write!(
                f,
                "wasm plugin `{plugin_id}` exhausted fuel budget ({limit} units)"
            ),
            Self::ExecutionTimeout { plugin_id } => {
                write!(
                    f,
                    "wasm plugin `{plugin_id}` exceeded execution epoch deadline"
                )
            }
            Self::MemoryLimitExceeded {
                plugin_id,
                max_bytes,
            } => write!(
                f,
                "wasm plugin `{plugin_id}` exceeded memory limit ({max_bytes} bytes)"
            ),
            Self::SandboxTrap { plugin_id, message } => {
                write!(f, "wasm plugin `{plugin_id}` trapped: {message}")
            }
            Self::PayloadTooLarge {
                plugin_id,
                actual,
                max,
            } => write!(
                f,
                "plugin `{plugin_id}` payload too large: {actual} bytes > max {max} bytes"
            ),
        }
    }
}

impl std::error::Error for PluginError {}

impl From<ManifestValidationError> for PluginError {
    fn from(value: ManifestValidationError) -> Self {
        Self::Manifest(value)
    }
}

impl From<RegistryError> for PluginError {
    fn from(value: RegistryError) -> Self {
        Self::Registry(value)
    }
}

impl From<HostBridgeError> for PluginError {
    fn from(value: HostBridgeError) -> Self {
        Self::HostBridge(value)
    }
}
