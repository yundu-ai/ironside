use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `Plugin` 元数据清单（遵循 ADR-0014，由 `ironside-core` 作为单一契约真源导出 JSON Schema）。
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

/// 插件基本身份与兼容性信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api: String,
    pub entry: String,
    pub runtime: PluginRuntimeType,
    #[serde(default)]
    pub targets: Vec<String>,
}

/// 插件运行期加载方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum PluginRuntimeType {
    Wasm,
    Native,
    Static,
}

/// 插件依赖声明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PluginDependency {
    pub name: String,
    pub version: String,
}

/// 插件向宿主 `ExtensionPoint` 注册的描述性贡献。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PluginContribution {
    pub extension_point: String,
    pub data: Value,
}
