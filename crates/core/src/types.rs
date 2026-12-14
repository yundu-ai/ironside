//! Ironside 基础类型、ID、错误与通用值
//!
//! 本 crate 提供 Ironside 生态的核心基础类型，包括：
//! - `WidgetId`：Widget 实例的唯一标识
//! - `ComponentId`：Component 定义的唯一标识
//! - `Error`：Ironside 统一错误类型
//! - `IdGenerator`：ID 生成器

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Widget 实例的唯一标识
///
/// 每个 Widget 在创建时获得一个唯一的 `WidgetId`，用于事件分发、布局计算和渲染。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WidgetId(pub u64);

impl WidgetId {
    /// 创建新的 WidgetId
    pub fn new(id: u64) -> Self {
        Self(id)
    }

    /// 获取内部 ID 值
    pub fn as_u64(&self) -> u64 {
        self.0
    }
}

/// Component 定义的唯一标识
///
/// 每个 Component 类型在注册时获得一个唯一的 `ComponentId`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ComponentId(pub u64);

impl ComponentId {
    /// 创建新的 ComponentId
    pub fn new(id: u64) -> Self {
        Self(id)
    }

    /// 获取内部 ID 值
    pub fn as_u64(&self) -> u64 {
        self.0
    }
}

/// 错误类型
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Widget 操作失败
    WidgetError(String),
    /// Layout 计算失败
    LayoutError(String),
    /// 渲染错误
    RenderError(String),
    /// 平台错误
    PlatformError(String),
    /// 插件错误
    PluginError(String),
    /// 类型转换错误
    TypeError(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::WidgetError(msg) => write!(f, "Widget error: {}", msg),
            Error::LayoutError(msg) => write!(f, "Layout error: {}", msg),
            Error::RenderError(msg) => write!(f, "Render error: {}", msg),
            Error::PlatformError(msg) => write!(f, "Platform error: {}", msg),
            Error::PluginError(msg) => write!(f, "Plugin error: {}", msg),
            Error::TypeError(msg) => write!(f, "Type error: {}", msg),
        }
    }
}

impl std::error::Error for Error {}

/// ID 生成器，用于生成唯一的 WidgetId 和 ComponentId
///
/// 使用 `Arc<AtomicU64>` 实现线程安全的克隆。
#[derive(Debug, Default)]
pub struct IdGenerator {
    widget_counter: Arc<AtomicU64>,
    component_counter: Arc<AtomicU64>,
}

impl Clone for IdGenerator {
    fn clone(&self) -> Self {
        Self {
            widget_counter: Arc::clone(&self.widget_counter),
            component_counter: Arc::clone(&self.component_counter),
        }
    }
}

impl IdGenerator {
    /// 创建新的 ID 生成器
    pub fn new() -> Self {
        Self {
            widget_counter: Arc::new(AtomicU64::new(1)),
            component_counter: Arc::new(AtomicU64::new(1)),
        }
    }

    /// 生成下一个 WidgetId
    pub fn next_widget_id(&self) -> WidgetId {
        WidgetId(self.widget_counter.fetch_add(1, Ordering::SeqCst))
    }

    /// 生成下一个 ComponentId
    pub fn next_component_id(&self) -> ComponentId {
        ComponentId(self.component_counter.fetch_add(1, Ordering::SeqCst))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_widget_id_uniqueness() {
        let generator = IdGenerator::new();
        let id1 = generator.next_widget_id();
        let id2 = generator.next_widget_id();
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_component_id_uniqueness() {
        let generator = IdGenerator::new();
        let id1 = generator.next_component_id();
        let id2 = generator.next_component_id();
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_error_display() {
        let err = Error::WidgetError("test".to_string());
        assert_eq!(format!("{}", err), "Widget error: test");
    }
}
