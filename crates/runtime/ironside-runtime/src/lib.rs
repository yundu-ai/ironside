//! Ironside UI Runtime
//!
//! 负责组件更新、生命周期协调、事件分发和调度。

use ironside_types::{ComponentId, WidgetId};
use ironside_widget::WidgetTree;

/// Runtime 主结构
pub struct Runtime {
    widget_tree: Option<WidgetTree>,
}

impl Runtime {
    /// 创建新的 Runtime
    pub fn new() -> Self {
        Self { widget_tree: None }
    }

    /// 设置 Widget Tree
    pub fn set_widget_tree(&mut self, tree: WidgetTree) {
        self.widget_tree = Some(tree);
    }

    /// 触发更新
    pub fn update(&mut self) {
        // TODO: 实现更新逻辑
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new()
    }
}

/// 事件枚举
#[derive(Debug, Clone)]
pub enum Event {
    Pointer(PointerEvent),
    Keyboard(KeyboardEvent),
    Focus(FocusEvent),
    Window(WindowEvent),
}

/// 指针事件
#[derive(Debug, Clone)]
pub struct PointerEvent {
    pub widget_id: WidgetId,
    pub position: (f32, f32),
    pub button: PointerButton,
}

/// 按钮类型
#[derive(Debug, Clone)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

/// 键盘事件
#[derive(Debug, Clone)]
pub struct KeyboardEvent {
    pub widget_id: WidgetId,
    pub key: Key,
    pub modifiers: Modifiers,
}

/// 键位
#[derive(Debug, Clone)]
pub enum Key {
    Character(String),
    Enter,
    Escape,
    Backspace,
    Tab,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
}

/// 修饰键
#[derive(Debug, Clone, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

/// 焦点事件
#[derive(Debug, Clone)]
pub struct FocusEvent {
    pub widget_id: WidgetId,
    pub focused: bool,
}

/// 窗口事件
#[derive(Debug, Clone)]
pub enum WindowEvent {
    Resize(u32, u32),
    Close,
    Focus,
    Blur,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_runtime_creation() {
        let rt = Runtime::new();
        assert!(rt.widget_tree.is_none());
    }
}
