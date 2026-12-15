//! Ironside 插件 API
//!
//! 版本化、最小化的插件宿主协议。

/// 插件 ID
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PluginId(pub u64);

impl PluginId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }
}

/// 插件版本
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl PluginVersion {
    pub fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() != 3 {
            return None;
        }
        Some(PluginVersion {
            major: parts[0].parse().ok()?,
            minor: parts[1].parse().ok()?,
            patch: parts[2].parse().ok()?,
        })
    }
}

/// 插件元数据
#[derive(Debug, Clone)]
pub struct PluginMetadata {
    pub id: PluginId,
    pub name: String,
    pub version: PluginVersion,
    pub api_version: String,
    pub description: Option<String>,
    pub author: Option<String>,
}

/// 扩展点 ID
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExtensionPointId(pub &'static str);

impl ExtensionPointId {
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }
}

/// 扩展贡献描述
#[derive(Debug, Clone)]
pub struct ContributionDescriptor {
    pub extension_point_id: ExtensionPointId,
    pub data: Vec<u8>,
}

use ironside_core::agent::{ActionRisk, Actor, CapabilityEffect, CapabilityPolicy};
use ironside_core::semantic::SemanticKey;

/// 插件上下文
pub struct PluginContext {
    pub actor: Actor,
    pub capabilities: CapabilityHandle,
}

/// 宿主服务
#[derive(Default)]
pub struct HostServices {}

impl HostServices {
    pub fn new() -> Self {
        Self {}
    }
}

/// 权限句柄（与 `AgentKernel` 共用统一 Default-Deny `CapabilityPolicy`）。
#[derive(Debug, Clone, Default)]
pub struct CapabilityHandle {
    actor: Option<Actor>,
    policy: CapabilityPolicy,
}

impl CapabilityHandle {
    pub fn new() -> Self {
        Self {
            actor: None,
            policy: CapabilityPolicy::default_deny(),
        }
    }

    pub fn for_plugin(plugin_id: impl Into<String>, policy: CapabilityPolicy) -> Self {
        Self {
            actor: Some(Actor::plugin(plugin_id)),
            policy,
        }
    }

    /// 评估当前插件执行指定能力动作的授权结果（未绑定策略时默认拒绝）。
    pub fn evaluate(
        &self,
        action: &str,
        risk: ActionRisk,
        target: Option<&SemanticKey>,
    ) -> CapabilityEffect {
        let Some(actor) = &self.actor else {
            return CapabilityEffect::Deny;
        };
        self.policy.evaluate(actor, action, risk, target)
    }
}

/// 插件生命周期回调
pub trait PluginLifecycle {
    /// 插件初始化
    fn on_init(&mut self, _context: &PluginContext) -> Result<(), String> {
        Ok(())
    }

    /// 插件激活
    fn on_activate(&mut self) {}

    /// 插件停用
    fn on_deactivate(&mut self) {}

    /// 插件卸载
    fn on_unload(&mut self) {}
}

/// 注册表句柄
#[derive(Default)]
pub struct RegistryHandle {
    // TODO: 注册表操作
}

impl RegistryHandle {
    pub fn new() -> Self {
        Self {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plugin_version_parse() {
        let v = PluginVersion::parse("1.2.3").unwrap();
        assert_eq!(v.major, 1);
        assert_eq!(v.minor, 2);
        assert_eq!(v.patch, 3);
    }

    #[test]
    fn test_plugin_version_invalid() {
        assert!(PluginVersion::parse("1.2").is_none());
        assert!(PluginVersion::parse("invalid").is_none());
    }
}
