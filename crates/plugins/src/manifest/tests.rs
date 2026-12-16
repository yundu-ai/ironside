use serde_json::json;

use crate::error::ManifestValidationError;

use super::{
    Contribution, Dependency, HostManifestContext, PluginInfo, PluginManifest,
    PluginManifestTomlExt, RuntimeType, validate_manifest,
};

fn base_manifest() -> PluginManifest {
    PluginManifest {
        plugin: PluginInfo {
            id: "org.example.media".to_string(),
            name: "Media Extension".to_string(),
            version: "1.2.3-alpha.1+build.42".to_string(),
            api: "^0.1".to_string(),
            license: "MIT OR Apache-2.0".to_string(),
            entry: "plugin.wasm".to_string(),
            runtime: RuntimeType::Wasm,
            targets: vec!["macos".to_string(), "linux".to_string()],
            description: Some("Sample plugin".to_string()),
            author: Some("Ironside".to_string()),
        },
        dependencies: vec![Dependency {
            name: "org.example.core-helper".to_string(),
            version: ">=1.0.0, <2.0.0".to_string(),
        }],
        capabilities: vec!["semantic.read".to_string(), "media.*".to_string()],
        contributes: vec![Contribution {
            extension_point: "app.sidebar".to_string(),
            data: json!({ "title": "Media" }),
        }],
    }
}

#[test]
fn valid_manifest_passes_toml_roundtrip_and_full_validation() {
    let manifest = base_manifest();
    let encoded = manifest.to_toml().expect("serialize TOML");
    let decoded = PluginManifest::from_toml(&encoded).expect("parse TOML");
    assert_eq!(decoded, manifest);

    let validated = validate_manifest(&decoded, &HostManifestContext::default())
        .expect("valid manifest passes");
    assert_eq!(validated.version.major, 1);
    assert_eq!(validated.version.minor, 2);
    assert_eq!(validated.version.patch, 3);
    assert_eq!(validated.version.pre, "alpha.1");
    assert_eq!(validated.version.build, "build.42");
    assert_eq!(validated.dependencies.len(), 1);
}

#[test]
fn supports_compound_spdx_expressions_with_exceptions() {
    let mut manifest = base_manifest();
    manifest.plugin.license = "Apache-2.0 WITH LLVM-exception".to_string();
    assert!(validate_manifest(&manifest, &HostManifestContext::default()).is_ok());

    manifest.plugin.license = "(MIT OR Apache-2.0) AND BSD-3-Clause".to_string();
    assert!(validate_manifest(&manifest, &HostManifestContext::default()).is_ok());
}

#[test]
fn rejects_malformed_semver_versions() {
    for bad in ["1.2", "01.0.0", "1.0.0-01", "v1.0.0", "invalid", ""] {
        let mut manifest = base_manifest();
        manifest.plugin.version = bad.to_string();
        let err = validate_manifest(&manifest, &HostManifestContext::default())
            .expect_err("malformed version must fail");
        assert!(
            matches!(err, ManifestValidationError::InvalidVersion { .. }),
            "unexpected error for `{bad}`: {err:?}"
        );
    }
}

#[test]
fn rejects_invalid_or_incompatible_api_version_requirements() {
    let mut bad_req = base_manifest();
    bad_req.plugin.api = "not-a-req".to_string();
    assert!(matches!(
        validate_manifest(&bad_req, &HostManifestContext::default()),
        Err(ManifestValidationError::InvalidApiVersionReq { .. })
    ));

    let mut incompatible = base_manifest();
    incompatible.plugin.api = "^2.0".to_string();
    assert!(matches!(
        validate_manifest(&incompatible, &HostManifestContext::default()),
        Err(ManifestValidationError::IncompatibleApiVersion { .. })
    ));
}

#[test]
fn rejects_invalid_spdx_license_expressions() {
    for bad in ["", "NOT-A-REAL-LICENSE", "MIT OR", "Apache 2.0", "WTFPL-99"] {
        let mut manifest = base_manifest();
        manifest.plugin.license = bad.to_string();
        let err = validate_manifest(&manifest, &HostManifestContext::default())
            .expect_err("invalid SPDX must fail");
        assert!(
            matches!(err, ManifestValidationError::InvalidLicense { .. }),
            "unexpected error for `{bad}`: {err:?}"
        );
    }
}

#[test]
fn rejects_unsafe_plugin_ids_entries_dependencies_and_capabilities() {
    for bad_id in [
        "",
        "../evil",
        "org..example",
        "org.*",
        "UpperCase",
        "a/b",
        ".dot",
    ] {
        let mut manifest = base_manifest();
        manifest.plugin.id = bad_id.to_string();
        assert!(
            matches!(
                validate_manifest(&manifest, &HostManifestContext::default()),
                Err(ManifestValidationError::InvalidPluginId { .. })
            ),
            "bad id `{bad_id}` must fail"
        );
    }

    let mut bad_entry = base_manifest();
    bad_entry.plugin.entry = "../escape.wasm".to_string();
    assert!(matches!(
        validate_manifest(&bad_entry, &HostManifestContext::default()),
        Err(ManifestValidationError::InvalidEntryPoint { .. })
    ));

    let mut bad_dep = base_manifest();
    bad_dep.dependencies[0].version = ">>>invalid".to_string();
    assert!(matches!(
        validate_manifest(&bad_dep, &HostManifestContext::default()),
        Err(ManifestValidationError::InvalidDependency { .. })
    ));

    let mut bad_cap = base_manifest();
    bad_cap.capabilities = vec!["bad cap/with slash".to_string()];
    assert!(matches!(
        validate_manifest(&bad_cap, &HostManifestContext::default()),
        Err(ManifestValidationError::InvalidCapability { .. })
    ));

    let mut bad_point = base_manifest();
    bad_point.contributes[0].extension_point = "bad/point".to_string();
    assert!(matches!(
        validate_manifest(&bad_point, &HostManifestContext::default()),
        Err(ManifestValidationError::InvalidContributionPoint { .. })
    ));
}

#[test]
fn enforces_declared_target_platform_when_configured() {
    let manifest = base_manifest();
    let windows_ctx = HostManifestContext::default().with_current_target("windows");
    assert!(matches!(
        validate_manifest(&manifest, &windows_ctx),
        Err(ManifestValidationError::UnsupportedTarget { .. })
    ));

    let macos_ctx = HostManifestContext::default().with_current_target("macos");
    assert!(validate_manifest(&manifest, &macos_ctx).is_ok());
}

#[test]
fn rejects_unknown_toml_fields() {
    let raw = r#"
[plugin]
id = "org.example.bad"
name = "Bad"
version = "1.0.0"
api = "^0.1"
license = "MIT"
entry = "plugin.wasm"
runtime = "wasm"
unknown_field = "boom"
"#;
    assert!(matches!(
        PluginManifest::from_toml(raw),
        Err(ManifestValidationError::TomlParse { .. })
    ));
}
