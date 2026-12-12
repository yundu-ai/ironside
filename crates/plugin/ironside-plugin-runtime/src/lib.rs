//! Ironside 插件运行时
//!
//! 插件发现、解析、生命周期与注册表。

use ironside_plugin_api::{PluginId, PluginVersion, PluginMetadata, ExtensionPointId};
use ironside_plugin_manifest::PluginManifest;

/// 插件状态
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginState {
    Discovered,
    ManifestValidated,
    DependenciesResolved,
    PermissionGranted,
    Loaded,
    Initialized,
    Activated,
    Running,
    Deactivating,
    Unloaded,
    Failed(String),
    Rejected(String),
}

/// 插件实例
pub struct PluginInstance {
    pub id: PluginId,
    pub state: PluginState,
    pub metadata: PluginMetadata,
    // TODO: 加载的插件模块句柄
}

/// 插件运行时
pub struct PluginRuntime {
    plugins: Vec<PluginInstance>,
    // TODO: 扩展注册表
}

impl PluginRuntime {
    /// 创建新的插件运行时
    pub fn new() -> Self {
        Self {
            plugins: Vec::new(),
        }
    }

    /// 加载插件
    pub fn load_plugin(&mut self, _manifest: PluginManifest) -> Result<(), String> {
        // TODO: 实现加载逻辑
        Ok(())
    }

    /// 卸载插件
    pub fn unload_plugin(&mut self, _plugin_id: PluginId) -> Result<(), String> {
        // TODO: 实现卸载逻辑
        Ok(())
    }

    /// 获取所有插件
    pub fn plugins(&self) -> &[PluginInstance] {
        &self.plugins
    }

    /// 获取插件状态
    pub fn get_plugin_state(&self, plugin_id: PluginId) -> Option<PluginState> {
        self.plugins
            .iter()
            .find(|p| p.id == plugin_id)
            .map(|p| p.state.clone())
    }
}

impl Default for PluginRuntime {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plugin_runtime() {
        let runtime = PluginRuntime::new();
        assert!(runtime.plugins().is_empty());
    }
}
