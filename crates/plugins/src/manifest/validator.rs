use semver::{Version, VersionReq};
use spdx::Expression;

use crate::api::PluginVersion;
use crate::error::ManifestValidationError;

use super::{ActivationEvent, LazyPluginManifest, PluginManifest};

/// Host plugin API contract version; must stay aligned with `wit/ironside-plugin.wit` (`0.1.0`).
pub const HOST_PLUGIN_API_VERSION: &str = "0.1.0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostManifestContext {
    pub host_api_version: Version,
    pub current_target: Option<String>,
}

impl HostManifestContext {
    /// Creates a context for `host_api_version` without enforcing `plugin.targets`.
    pub fn new(host_api_version: Version) -> Self {
        Self {
            host_api_version,
            current_target: None,
        }
    }

    /// Creates a context using `HOST_PLUGIN_API_VERSION` and `std::env::consts::OS` as the required target.
    pub fn current_platform() -> Self {
        Self::default().with_current_target(std::env::consts::OS)
    }

    pub fn with_host_api_version(mut self, version: Version) -> Self {
        self.host_api_version = version;
        self
    }

    pub fn with_current_target(mut self, target: impl Into<String>) -> Self {
        self.current_target = Some(target.into());
        self
    }
}

impl Default for HostManifestContext {
    fn default() -> Self {
        let version = Version::parse(HOST_PLUGIN_API_VERSION)
            .expect("HOST_PLUGIN_API_VERSION constant must be valid SemVer 2.0.0");
        Self {
            host_api_version: version,
            current_target: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedManifest {
    pub version: PluginVersion,
    pub api_req: VersionReq,
    pub license: Expression,
    pub dependencies: Vec<(String, VersionReq)>,
}

/// Returns `true` if `raw` consists of lowercase ASCII alphanumeric segments separated by single `.`, `_`, or `-`.
pub fn is_valid_identifier(raw: &str) -> bool {
    if raw.is_empty() {
        return false;
    }
    let bytes = raw.as_bytes();
    let mut prev_sep = true;
    for &b in bytes {
        let is_alnum = b.is_ascii_lowercase() || b.is_ascii_digit();
        let is_sep = matches!(b, b'.' | b'_' | b'-');
        if is_alnum {
            prev_sep = false;
        } else if is_sep {
            if prev_sep {
                return false;
            }
            prev_sep = true;
        } else {
            return false;
        }
    }
    !prev_sep
}

pub fn validate_manifest(
    manifest: &PluginManifest,
    ctx: &HostManifestContext,
) -> Result<ValidatedManifest, ManifestValidationError> {
    validate_plugin_id(&manifest.plugin.id)?;

    if manifest.plugin.name.trim().is_empty() {
        return Err(ManifestValidationError::EmptyPluginName);
    }

    validate_entry_point(&manifest.plugin.entry)?;

    let semver_version = Version::parse(&manifest.plugin.version).map_err(|err| {
        ManifestValidationError::InvalidVersion {
            raw: manifest.plugin.version.clone(),
            reason: err.to_string(),
        }
    })?;
    let version = PluginVersion::from_semver(semver_version);

    let api_req = VersionReq::parse(&manifest.plugin.api).map_err(|err| {
        ManifestValidationError::InvalidApiVersionReq {
            raw: manifest.plugin.api.clone(),
            reason: err.to_string(),
        }
    })?;
    if !api_req.matches(&ctx.host_api_version) {
        return Err(ManifestValidationError::IncompatibleApiVersion {
            required: manifest.plugin.api.clone(),
            host: ctx.host_api_version.to_string(),
        });
    }

    let license = Expression::parse(&manifest.plugin.license).map_err(|err| {
        ManifestValidationError::InvalidLicense {
            raw: manifest.plugin.license.clone(),
            reason: err.to_string(),
        }
    })?;

    let mut dependencies = Vec::with_capacity(manifest.dependencies.len());
    for dep in &manifest.dependencies {
        if !is_valid_identifier(&dep.name) {
            return Err(ManifestValidationError::InvalidDependency {
                name: dep.name.clone(),
                version: dep.version.clone(),
                reason: "dependency name must be a valid lowercase identifier".into(),
            });
        }
        let req = VersionReq::parse(&dep.version).map_err(|err| {
            ManifestValidationError::InvalidDependency {
                name: dep.name.clone(),
                version: dep.version.clone(),
                reason: err.to_string(),
            }
        })?;
        dependencies.push((dep.name.clone(), req));
    }

    for capability in &manifest.capabilities {
        validate_capability_name(capability)?;
    }

    for contribution in &manifest.contributes {
        if !is_valid_identifier(&contribution.extension_point) {
            return Err(ManifestValidationError::InvalidContributionPoint {
                extension_point: contribution.extension_point.clone(),
                reason: "extension point must be a valid lowercase identifier".into(),
            });
        }
    }

    for target in &manifest.plugin.targets {
        if !is_valid_identifier(target) {
            return Err(ManifestValidationError::InvalidTarget {
                target: target.clone(),
                reason: "target platform must be a valid lowercase identifier".into(),
            });
        }
    }
    if let Some(current_target) = &ctx.current_target
        && !manifest.plugin.targets.is_empty()
        && !manifest
            .plugin
            .targets
            .iter()
            .any(|target| target == current_target)
    {
        return Err(ManifestValidationError::UnsupportedTarget {
            current: current_target.clone(),
            declared: manifest.plugin.targets.clone(),
        });
    }

    Ok(ValidatedManifest {
        version,
        api_req,
        license,
        dependencies,
    })
}

/// Validates declarative plugin activation events (`OnExtensionPoint`, `OnAction`, `OnCommand`).
pub fn validate_activation_events(
    events: &[ActivationEvent],
) -> Result<(), ManifestValidationError> {
    for event in events {
        match event {
            ActivationEvent::OnStartup => {}
            ActivationEvent::OnExtensionPoint(id) => {
                if !is_valid_identifier(id) {
                    return Err(ManifestValidationError::InvalidActivationEvent {
                        event: event.to_string(),
                        reason: "extension point target must be a valid lowercase identifier"
                            .into(),
                    });
                }
            }
            ActivationEvent::OnAction(name) => {
                if !is_valid_identifier(name) {
                    return Err(ManifestValidationError::InvalidActivationEvent {
                        event: event.to_string(),
                        reason: "action target must be a valid lowercase identifier".into(),
                    });
                }
            }
            ActivationEvent::OnCommand(name) => {
                if !is_valid_identifier(name) {
                    return Err(ManifestValidationError::InvalidActivationEvent {
                        event: event.to_string(),
                        reason: "command target must be a valid lowercase identifier".into(),
                    });
                }
            }
        }
    }
    Ok(())
}

/// Validates both core manifest metadata and declarative `activation_events`.
pub fn validate_lazy_manifest(
    manifest: &LazyPluginManifest,
    ctx: &HostManifestContext,
) -> Result<ValidatedManifest, ManifestValidationError> {
    let validated = validate_manifest(&manifest.manifest, ctx)?;
    validate_activation_events(&manifest.activation_events)?;
    Ok(validated)
}

fn validate_plugin_id(id: &str) -> Result<(), ManifestValidationError> {
    if !is_valid_identifier(id) {
        return Err(ManifestValidationError::InvalidPluginId {
            id: id.to_string(),
            reason: "must contain only lowercase ASCII alphanumerics separated by single `.`, `_`, or `-`".into(),
        });
    }
    Ok(())
}

fn validate_entry_point(entry: &str) -> Result<(), ManifestValidationError> {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return Err(ManifestValidationError::EmptyEntryPoint);
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') || trimmed.contains('\\') {
        return Err(ManifestValidationError::InvalidEntryPoint {
            entry: entry.to_string(),
            reason: "entry point must be a relative path without backslashes".into(),
        });
    }
    if trimmed.split('/').any(|seg| seg == ".." || seg.is_empty()) {
        return Err(ManifestValidationError::InvalidEntryPoint {
            entry: entry.to_string(),
            reason: "entry point must not contain empty or `..` segments".into(),
        });
    }
    Ok(())
}

fn validate_capability_name(capability: &str) -> Result<(), ManifestValidationError> {
    if capability.is_empty() {
        return Err(ManifestValidationError::InvalidCapability {
            capability: capability.to_string(),
            reason: "capability must not be empty".into(),
        });
    }
    if capability == "*" {
        return Ok(());
    }
    let body = capability.strip_suffix(".*").unwrap_or(capability);
    if !is_valid_identifier(body) {
        return Err(ManifestValidationError::InvalidCapability {
            capability: capability.to_string(),
            reason:
                "capability must be `*`, `<id>`, or `<id>.*` with lowercase identifier segments"
                    .into(),
        });
    }
    Ok(())
}
