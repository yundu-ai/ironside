//! Ironside 平台抽象层
//!
//! 隔离操作系统窗口、Surface 与输入事件系统（遵守 ADR-0010：窗口与 Surface 归属 Platform Host）。

pub mod native_island;

use ironside_core::types::Error;

pub use native_island::{
    MockNativeViewHost, NativeHostCall, NativeIslandManager, NativeTextInputState, NativeViewHost,
};

pub type Result<T> = std::result::Result<T, Error>;

/// 平台宿主 trait
pub trait PlatformHost {
    /// 显示窗口
    fn show_window(&mut self) -> Result<()>;

    /// 运行事件循环
    fn run_event_loop<F>(&mut self, callback: F) -> Result<()>
    where
        F: FnMut(Event) -> bool;

    /// 获取窗口尺寸
    fn window_size(&self) -> (u32, u32);

    /// 请求重绘
    fn request_redraw(&self);
}

/// 窗口配置
#[derive(Debug, Clone)]
pub struct WindowConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub resizable: bool,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "Ironside App".to_string(),
            width: 800,
            height: 600,
            resizable: true,
        }
    }
}

/// 窗口句柄
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowHandle(pub u64);

/// 平台事件
#[derive(Debug, Clone)]
pub enum Event {
    Window(WindowEvent),
    Input(InputEvent),
    Lifecycle(LifecycleEvent),
}

/// 窗口事件
#[derive(Debug, Clone)]
pub enum WindowEvent {
    Resize(u32, u32),
    CloseRequested,
    Focused(bool),
    Moved(i32, i32),
}

/// 输入事件
#[derive(Debug, Clone)]
pub enum InputEvent {
    Pointer(PointerEvent),
    Keyboard(KeyboardEvent),
}

/// 指针事件
#[derive(Debug, Clone)]
pub struct PointerEvent {
    pub x: f32,
    pub y: f32,
    pub kind: PointerKind,
}

/// 指针事件类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    Down(PointerButton),
    Up(PointerButton),
    Move,
    Scroll(i32, i32),
}

/// 鼠标按钮
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

/// 键盘事件
#[derive(Debug, Clone)]
pub struct KeyboardEvent {
    pub key: String,
    pub pressed: bool,
    pub modifiers: Modifiers,
}

/// 修饰键
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

/// 生命周期事件
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleEvent {
    Resumed,
    Suspended,
    MemoryWarning,
}

/// 将 `winit 0.30` 鼠标按钮映射为平台层 [`PointerButton`]。
pub fn map_winit_mouse_button(button: winit::event::MouseButton) -> Option<PointerButton> {
    match button {
        winit::event::MouseButton::Left => Some(PointerButton::Left),
        winit::event::MouseButton::Middle => Some(PointerButton::Middle),
        winit::event::MouseButton::Right => Some(PointerButton::Right),
        _ => None,
    }
}

/// 将 `winit 0.30` 修饰键状态映射为平台层 [`Modifiers`]。
pub fn map_winit_modifiers(state: winit::keyboard::ModifiersState) -> Modifiers {
    Modifiers {
        shift: state.shift_key(),
        ctrl: state.control_key(),
        alt: state.alt_key(),
        meta: state.super_key(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_modifiers_default() {
        let m = Modifiers::default();
        assert!(!m.shift);
        assert!(!m.ctrl);
        assert!(!m.alt);
        assert!(!m.meta);
    }

    #[test]
    fn test_winit_mappers() {
        assert_eq!(
            map_winit_mouse_button(winit::event::MouseButton::Left),
            Some(PointerButton::Left)
        );
        assert_eq!(
            map_winit_mouse_button(winit::event::MouseButton::Other(4)),
            None
        );
        let mods = map_winit_modifiers(
            winit::keyboard::ModifiersState::SHIFT | winit::keyboard::ModifiersState::CONTROL,
        );
        assert!(mods.shift && mods.ctrl && !mods.alt && !mods.meta);
    }
}
