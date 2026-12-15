//! Ironside 插件清单
//!
//! 直接复用 `ironside-core` 的统一 `PluginManifest` 契约模型，并补充 TOML 序列化扩展。

pub use ironside_core::agent::{
    PluginContribution as Contribution, PluginDependency as Dependency, PluginInfo, PluginManifest,
    PluginRuntimeType as RuntimeType,
};

/// 为共享 `PluginManifest` 提供 TOML 解析与序列化扩展方法。
pub trait PluginManifestTomlExt: Sized {
    fn from_toml(raw: &str) -> Result<Self, String>;
    fn to_toml(&self) -> Result<String, String>;
}

impl PluginManifestTomlExt for PluginManifest {
    fn from_toml(raw: &str) -> Result<Self, String> {
        toml::from_str(raw).map_err(|e| e.to_string())
    }

    fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_manifest() {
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
