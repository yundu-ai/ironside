//! Ironside 插件运行时
//!
//! 插件发现、解析、权限校验、生命周期与注册表（与 `AgentKernel` 共用统一 `CapabilityPolicy`）。

use ironside_core::agent::{ActionRisk, Actor, CapabilityEffect, CapabilityPolicy};

use crate::api::{PluginId, PluginMetadata, PluginVersion};
use crate::manifest::PluginManifest;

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
}

/// 插件运行时
pub struct PluginRuntime {
    plugins: Vec<PluginInstance>,
    policy: CapabilityPolicy,
    next_id: u64,
}

impl PluginRuntime {
    /// 创建默认拒绝（Default-Deny）的插件运行时。
    pub fn new() -> Self {
        Self {
            plugins: Vec::new(),
            policy: CapabilityPolicy::default_deny(),
            next_id: 1,
        }
    }

    /// 使用指定的统一 `CapabilityPolicy` 构造插件运行时。
    pub fn with_policy(policy: CapabilityPolicy) -> Self {
        Self {
            plugins: Vec::new(),
            policy,
            next_id: 1,
        }
    }

    /// 加载插件：验证版本并依据统一 `CapabilityPolicy` 核验其请求的每一项能力。
    pub fn load_plugin(&mut self, manifest: PluginManifest) -> Result<PluginId, String> {
        let version = PluginVersion::parse(&manifest.plugin.version).ok_or_else(|| {
            format!(
                "invalid SemVer plugin version `{}`",
                manifest.plugin.version
            )
        })?;
        let actor = Actor::plugin(manifest.plugin.id.clone());

        for cap in &manifest.capabilities {
            let effect = self.policy.evaluate(&actor, cap, ActionRisk::Write, None);
            if effect == CapabilityEffect::Deny {
                return Err(format!(
                    "plugin `{}` denied capability `{cap}` by Default-Deny policy",
                    manifest.plugin.id
                ));
            }
        }

        let id = PluginId::new(self.next_id);
        self.next_id += 1;
        let metadata = PluginMetadata {
            id,
            name: manifest.plugin.name,
            version,
            api_version: manifest.plugin.api,
            description: None,
            author: None,
        };
        self.plugins.push(PluginInstance {
            id,
            state: PluginState::Loaded,
            metadata,
        });
        Ok(id)
    }

    /// 卸载插件。
    pub fn unload_plugin(&mut self, plugin_id: PluginId) -> Result<(), String> {
        let Some(instance) = self.plugins.iter_mut().find(|p| p.id == plugin_id) else {
            return Err(format!("plugin {:?} not found", plugin_id));
        };
        instance.state = PluginState::Unloaded;
        Ok(())
    }

    /// 获取所有插件。
    pub fn plugins(&self) -> &[PluginInstance] {
        &self.plugins
    }

    /// 获取插件状态。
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
    use ironside_core::agent::{ActorSelector, CapabilityRule};

    use crate::manifest::{PluginInfo, RuntimeType};

    use super::*;

    fn sample_manifest(capabilities: Vec<String>) -> PluginManifest {
        PluginManifest {
            plugin: PluginInfo {
                id: "org.example.media".into(),
                name: "Media Plugin".into(),
                version: "1.0.0".into(),
                api: "^0.3".into(),
                entry: "plugin.wasm".into(),
                runtime: RuntimeType::Wasm,
                targets: vec!["macos".into()],
            },
            dependencies: vec![],
            capabilities,
            contributes: vec![],
        }
    }

    #[test]
    fn test_plugin_runtime() {
        let runtime = PluginRuntime::new();
        assert!(runtime.plugins().is_empty());
    }

    #[test]
    fn enforces_unified_default_deny_capability_policy() {
        let mut denied_rt = PluginRuntime::new();
        assert!(
            denied_rt
                .load_plugin(sample_manifest(vec!["media.decode".into()]))
                .is_err()
        );

        let policy = CapabilityPolicy::default_deny().with_rule(
            CapabilityRule::allow(ActorSelector::Exact {
                kind: ironside_core::agent::ActorKind::Plugin,
                id: "org.example.media".into(),
            })
            .with_action_pattern("media.*"),
        );
        let mut allowed_rt = PluginRuntime::with_policy(policy);
        let id = allowed_rt
            .load_plugin(sample_manifest(vec!["media.decode".into()]))
            .expect("granted plugin loads");
        assert_eq!(allowed_rt.get_plugin_state(id), Some(PluginState::Loaded));
    }
}
