//! Platform abstraction layer for OS windows, surfaces, and input events.
//!
//! Window and surface ownership stay inside the platform host (ADR-0010).

pub mod a11y;
pub mod drop;
pub mod native_island;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub mod web;
pub mod window_control;

use std::path::PathBuf;

use ironside_core::types::Error;

#[cfg(feature = "a11y-accesskit")]
pub use a11y::{
    AccessKitAdapterEvent, WinitAccessKitAdapter, from_accesskit_action, to_accesskit_update,
};
pub use a11y::{AccessibilityHost, MockAccessibilityHost};
pub use drop::{NativeDropBackend, classify_dropped_text, decode_uri_list};
pub use raw_window_handle;
pub use window_control::{
    TaskbarProgressState, WebWindowController, WindowControlError, WindowController,
    WinitWindowController,
};

pub use native_island::{
    DesktopNativeViewHost, FallbackNativeViewHost, LinuxDisplayServer, MockNativeViewHost,
    NativeHostCall, NativeIslandCapability, NativeIslandError, NativeIslandEvent,
    NativeIslandManager, NativeIslandUnsupportedReason, NativeTextInputState, NativeViewHost,
};

pub type Result<T> = std::result::Result<T, Error>;

pub trait PlatformHost {
    fn show_window(&mut self) -> Result<()>;

    fn run_event_loop<F>(&mut self, callback: F) -> Result<()>
    where
        F: FnMut(Event) -> bool;

    fn window_size(&self) -> (u32, u32);

    fn request_redraw(&self);
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowHandle(pub u64);

#[derive(Debug, Clone)]
pub enum Event {
    Window(WindowEvent),
    Input(InputEvent),
    Lifecycle(LifecycleEvent),
}

#[derive(Debug, Clone)]
pub enum WindowEvent {
    Resize(u32, u32),
    CloseRequested,
    Focused(bool),
    Moved(i32, i32),
}

#[derive(Debug, Clone)]
pub enum InputEvent {
    Pointer(PointerEvent),
    Keyboard(KeyboardEvent),
    Ime(PlatformImeEvent),
    FileDrop(PlatformFileDrop),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformImeEvent {
    Enabled,
    Preedit {
        text: String,
        cursor: Option<(usize, usize)>,
    },
    Commit(String),
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformFileDrop {
    Hovered(PathBuf),
    Dropped(PathBuf),
    HoveredUrl(String),
    DroppedUrl(String),
    HoveredText(String),
    DroppedText(String),
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct PointerEvent {
    pub x: f32,
    pub y: f32,
    pub kind: PointerKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerKind {
    Down(PointerButton),
    Up(PointerButton),
    Move,
    Entered,
    Left,
    Scroll(i32, i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone)]
pub struct KeyboardEvent {
    pub key: String,
    pub pressed: bool,
    pub modifiers: Modifiers,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleEvent {
    Resumed,
    Suspended,
    MemoryWarning,
}

pub fn map_winit_mouse_button(button: winit::event::MouseButton) -> Option<PointerButton> {
    match button {
        winit::event::MouseButton::Left => Some(PointerButton::Left),
        winit::event::MouseButton::Middle => Some(PointerButton::Middle),
        winit::event::MouseButton::Right => Some(PointerButton::Right),
        _ => None,
    }
}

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
