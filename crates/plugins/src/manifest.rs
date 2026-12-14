//! Ironside 插件清单
//!
//! 插件清单、版本与依赖模型。

use serde::{Deserialize, Serialize};

/// 插件清单
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub plugin: PluginInfo,
    pub dependencies: Vec<Dependency>,
    pub capabilities: Vec<String>,
    pub contributes: Vec<Contribution>,
}

/// 插件信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api: String,
    pub entry: String,
    pub runtime: RuntimeType,
    pub targets: Vec<String>,
}

/// 运行时类型
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeType {
    Wasm,
    Native,
    Static,
}

/// 依赖
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dependency {
    pub name: String,
    pub version: String,
}

/// 贡献
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Contribution {
    pub extension_point: String,
    pub data: serde_json::Value,
}

impl PluginManifest {
    /// 解析 TOML 格式的清单
    pub fn from_toml(toml: &str) -> Result<Self, String> {
        toml::from_str(toml).map_err(|e| e.to_string())
    }

    /// 序列化为 TOML 格式
    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_manifest() {
        // 简单测试：验证 TOML 解析功能存在
        // 完整的清单格式测试在 integration tests 中
        let manifest = PluginManifest {
            plugin: PluginInfo {
                id: "test".to_string(),
                name: "Test".to_string(),
                version: "1.0.0".to_string(),
                api: "^0.1".to_string(),
                entry: "plugin.wasm".to_string(),
                runtime: RuntimeType::Wasm,
                targets: vec!["windows".to_string()],
            },
            dependencies: vec![],
            capabilities: vec![],
            contributes: vec![],
        };
        let toml = manifest.to_toml().unwrap();
        let parsed = PluginManifest::from_toml(&toml).unwrap();
        assert_eq!(parsed.plugin.id, "test");
    }
}
