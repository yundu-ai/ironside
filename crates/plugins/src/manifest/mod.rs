mod activation;
#[cfg(test)]
mod tests;
pub mod validator;

pub use activation::{ActivationEvent, LazyPluginManifest};
pub use ironside_core::agent::{
    PluginContribution as Contribution, PluginDependency as Dependency, PluginInfo, PluginManifest,
    PluginRuntimeType as RuntimeType,
};
pub use validator::{
    HOST_PLUGIN_API_VERSION, HostManifestContext, ValidatedManifest, is_valid_identifier,
    validate_activation_events, validate_lazy_manifest, validate_manifest,
};

use crate::error::ManifestValidationError;

pub trait PluginManifestTomlExt: Sized {
    fn from_toml(raw: &str) -> Result<Self, ManifestValidationError>;
    fn to_toml(&self) -> Result<String, ManifestValidationError>;
}

impl PluginManifestTomlExt for PluginManifest {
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
