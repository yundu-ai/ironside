use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Declarative plugin manifest contract exported as JSON Schema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PluginManifest {
    pub plugin: PluginInfo,
    #[serde(default)]
    pub dependencies: Vec<PluginDependency>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub contributes: Vec<PluginContribution>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PluginInfo {
    /// Plugin identifier using lowercase ASCII alphanumerics separated by single `.`, `_`, or `-`.
    #[cfg_attr(feature = "schema", schemars(schema_with = "plugin_id_schema"))]
    pub id: String,
    /// Non-empty display name.
    #[cfg_attr(feature = "schema", schemars(schema_with = "non_empty_string_schema"))]
    pub name: String,
    /// Strict SemVer 2.0.0 version string.
    #[cfg_attr(feature = "schema", schemars(schema_with = "semver_schema"))]
    pub version: String,
    /// Compatible host plugin API range (`SemVer VersionReq`).
    #[cfg_attr(feature = "schema", schemars(schema_with = "api_version_req_schema"))]
    pub api: String,
    /// SPDX license identifier or expression (e.g. `Apache-2.0`, `MIT OR Apache-2.0`).
    #[cfg_attr(feature = "schema", schemars(schema_with = "spdx_license_schema"))]
    pub license: String,
    /// Non-empty plugin entry path or symbol name.
    #[cfg_attr(feature = "schema", schemars(schema_with = "non_empty_string_schema"))]
    pub entry: String,
    pub runtime: PluginRuntimeType,
    #[serde(default)]
    pub targets: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum PluginRuntimeType {
    Wasm,
    Native,
    Static,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PluginDependency {
    #[cfg_attr(feature = "schema", schemars(schema_with = "plugin_id_schema"))]
    pub name: String,
    #[cfg_attr(feature = "schema", schemars(schema_with = "api_version_req_schema"))]
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PluginContribution {
    #[cfg_attr(feature = "schema", schemars(schema_with = "plugin_id_schema"))]
    pub extension_point: String,
    pub data: Value,
}

#[cfg(feature = "schema")]
fn plugin_id_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "minLength": 1,
        "pattern": "^[a-z0-9]+([._-][a-z0-9]+)*$",
        "description": "Lowercase plugin or extension point identifier separated by `.`, `_`, or `-`"
    })
}

#[cfg(feature = "schema")]
fn semver_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "minLength": 5,
        "pattern": "^(0|[1-9]\\d*)\\.(0|[1-9]\\d*)\\.(0|[1-9]\\d*)(?:-((?:0|[1-9]\\d*|\\d*[a-zA-Z-][0-9a-zA-Z-]*)(?:\\.(?:0|[1-9]\\d*|\\d*[a-zA-Z-][0-9a-zA-Z-]*))*))?(?:\\+([0-9a-zA-Z-]+(?:\\.[0-9a-zA-Z-]+)*))?$",
        "description": "Strict SemVer 2.0.0 version string"
    })
}

#[cfg(feature = "schema")]
fn api_version_req_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "minLength": 1,
        "description": "SemVer VersionReq range specifying compatible host plugin API or dependency versions"
    })
}

#[cfg(feature = "schema")]
fn spdx_license_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "minLength": 1,
        "description": "SPDX license identifier or expression (e.g., Apache-2.0 or MIT OR Apache-2.0)"
    })
}

#[cfg(feature = "schema")]
fn non_empty_string_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "minLength": 1
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn sample_manifest() -> PluginManifest {
        PluginManifest {
            plugin: PluginInfo {
                id: "org.example.video".into(),
                name: "Video Provider".into(),
                version: "1.0.0".into(),
                api: "^0.1".into(),
                license: "Apache-2.0".into(),
                entry: "plugin.wasm".into(),
                runtime: PluginRuntimeType::Wasm,
                targets: vec!["macos".into(), "linux".into()],
                description: Some("Video playback extension".into()),
                author: Some("Ironside Team".into()),
            },
            dependencies: vec![],
            capabilities: vec!["media.decode".into()],
            contributes: vec![],
        }
    }

    #[test]
    fn plugin_manifest_roundtrip_and_required_license() {
        let manifest = sample_manifest();
        let encoded = serde_json::to_value(&manifest).expect("serialize manifest");
        let decoded: PluginManifest = serde_json::from_value(encoded).expect("deserialize");
        assert_eq!(decoded, manifest);

        let missing_license = json!({
            "plugin": {
                "id": "org.example.video",
                "name": "Video Provider",
                "version": "1.0.0",
                "api": "^0.1",
                "entry": "plugin.wasm",
                "runtime": "wasm"
            }
        });
        assert!(serde_json::from_value::<PluginManifest>(missing_license).is_err());
    }

    #[test]
    fn plugin_manifest_rejects_unknown_fields() {
        let unknown = json!({
            "plugin": {
                "id": "org.example.video",
                "name": "Video Provider",
                "version": "1.0.0",
                "api": "^0.1",
                "license": "MIT",
                "entry": "plugin.wasm",
                "runtime": "wasm",
                "unexpected": true
            }
        });
        assert!(serde_json::from_value::<PluginManifest>(unknown).is_err());
    }

    #[cfg(feature = "schema")]
    #[test]
    fn plugin_manifest_schema_exports_constraints() {
        let schema = schemars::schema_for!(PluginManifest);
        let value = serde_json::to_value(&schema).expect("schema json");
        let defs = value
            .get("$defs")
            .and_then(|d| d.get("PluginInfo"))
            .expect("PluginInfo definition in schema");
        let required = defs
            .get("required")
            .and_then(Value::as_array)
            .expect("required fields");
        assert!(required.iter().any(|v| v == "license"));
        let props = defs.get("properties").expect("properties");
        assert!(props.get("id").and_then(|p| p.get("pattern")).is_some());
        assert!(
            props
                .get("version")
                .and_then(|p| p.get("pattern"))
                .is_some()
        );
        assert_eq!(
            props
                .get("license")
                .and_then(|p| p.get("minLength"))
                .and_then(Value::as_u64),
            Some(1)
        );
    }
}
