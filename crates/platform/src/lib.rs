//! Platform abstraction layer for OS windows, surfaces, and input events.
//!
//! Window and surface ownership stay inside the platform host (ADR-0010).
//!
//! **Stability Tier:** Tier 3 (evolving backend/platform layer — experimental items marked in rustdoc; see `docs/STABILITY.md`).

pub mod a11y;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub mod desktop_services;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub mod drop;
pub mod native_island;
pub mod os_capabilities;
#[cfg(all(
    feature = "wasm-debug-host",
    target_arch = "wasm32",
    target_os = "unknown"
))]
pub mod web;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub mod window_control;

use std::path::PathBuf;

use ironside_core::types::Error;

#[cfg(all(feature = "a11y-accesskit", feature = "winit-host"))]
pub use a11y::{AccessKitAdapterEvent, WinitAccessKitAdapter};
pub use a11y::{AccessibilityHost, MockAccessibilityHost};
#[cfg(feature = "a11y-accesskit")]
pub use a11y::{from_accesskit_action, to_accesskit_update};
#[cfg(all(
    feature = "desktop-menus",
    any(target_os = "macos", target_os = "windows")
))]
pub use desktop_services::build_muda_menu;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub use desktop_services::{
    AppMenuSpec, DeepLinkUri, GlobalHotkeyManager, GlobalHotkeySpec, LinuxMenuItem, LinuxMenuModel,
    LinuxTrayItem, MenuEntrySpec, NotificationAction, NotificationActivationEvent,
    NotificationSpec, TrayConfig, UrlSchemeRegistration, VisualPreferencesWatcher,
    parse_launch_deep_links, register_linux_status_notifier_item, send_desktop_notification,
    send_desktop_notification_with_id,
};
#[cfg(all(
    feature = "desktop-tray",
    any(target_os = "macos", target_os = "windows")
))]
pub use desktop_services::{build_tray_icon, build_tray_icon_builder};
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub use drop::{
    DragSourceOutcome, DragSourcePayload, EncodedDragSource, FallbackNativeDragSource,
    NativeDragSource, NativeDropBackend, classify_dropped_text, decode_uri_list,
    encode_drag_source_payload, encode_uri_list,
};
pub use ironside_core::system_ui::{
    DisplayInfo, EdgeToEdgeMode, HapticFeedbackKind, KeyboardInsets, PlatformCapabilities,
    SafeAreaInsets, ScreenOrientation, SystemAppearance, SystemBarStyle, SystemBarsConfig,
    TitleBarMode, WindowDecorations, WindowInsets,
};
pub use raw_window_handle;
#[cfg(feature = "wasm-debug-host")]
pub use window_control::WebWindowController;
#[cfg(all(
    feature = "winit-host",
    any(
        not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
        test
    )
))]
pub use window_control::apply_taskbar_progress;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub use window_control::{
    TaskbarProgressState, WindowControlError, WindowController, WinitWindowController,
};

#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub use native_island::{DesktopNativeViewHost, LinuxDisplayServer};
pub use native_island::{
    FallbackNativeViewHost, MobileNativeIslandCoordinator, MockNativeViewHost, NativeControlState,
    NativeCustomViewState, NativeHostCall, NativeIslandCapability, NativeIslandError,
    NativeIslandEvent, NativeIslandManager, NativeIslandUnsupportedReason, NativeTextInputState,
    NativeViewHost, NativeViewKind,
};
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub use os_capabilities::DesktopOsCapabilityHost;
pub use os_capabilities::{CallbackOsCapabilityHost, OsCapabilityCallback};

pub type Result<T> = std::result::Result<T, Error>;

pub trait PlatformHost {
    fn show_window(&mut self) -> Result<()>;

    fn run_event_loop<F>(&mut self, callback: F) -> Result<()>
    where
        F: FnMut(Event) -> bool;

    fn window_size(&self) -> (u32, u32);

    fn request_redraw(&self);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub resizable: bool,
    pub min_width: Option<u32>,
    pub min_height: Option<u32>,
    pub always_on_top: bool,
    pub decorations: bool,
    pub start_minimized: bool,
}

impl WindowConfig {
    pub fn new(title: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            title: title.into(),
            width,
            height,
            ..Self::default()
        }
    }

    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    pub fn with_min_size(mut self, min_width: u32, min_height: u32) -> Self {
        self.min_width = Some(min_width);
        self.min_height = Some(min_height);
        self
    }

    pub fn with_always_on_top(mut self, always_on_top: bool) -> Self {
        self.always_on_top = always_on_top;
        self
    }

    pub fn with_decorations(mut self, decorations: bool) -> Self {
        self.decorations = decorations;
        self
    }

    pub fn with_start_minimized(mut self, start_minimized: bool) -> Self {
        self.start_minimized = start_minimized;
        self
    }
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "Ironside App".to_string(),
            width: 800,
            height: 600,
            resizable: true,
            min_width: None,
            min_height: None,
            always_on_top: false,
            decorations: true,
            start_minimized: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

#[cfg(feature = "winit-host")]
pub fn map_winit_mouse_button(button: winit::event::MouseButton) -> Option<PointerButton> {
    match button {
        winit::event::MouseButton::Left => Some(PointerButton::Left),
        winit::event::MouseButton::Middle => Some(PointerButton::Middle),
        winit::event::MouseButton::Right => Some(PointerButton::Right),
        _ => None,
    }
}

#[cfg(feature = "winit-host")]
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

    #[cfg(feature = "winit-host")]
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

    #[test]
    fn window_config_defaults_and_builders_cover_child_window_attributes() {
        let def = WindowConfig::default();
        assert!(def.resizable);
        assert!(def.decorations);
        assert!(!def.always_on_top);
        assert!(!def.start_minimized);
        assert_eq!(def.min_width, None);
        assert_eq!(def.min_height, None);

        let drop_target = WindowConfig::new("Drop Target", 220, 156)
            .with_min_size(220, 156)
            .with_resizable(false)
            .with_decorations(false)
            .with_always_on_top(true)
            .with_start_minimized(true);
        assert_eq!(drop_target.title, "Drop Target");
        assert_eq!(drop_target.width, 220);
        assert_eq!(drop_target.height, 156);
        assert_eq!(drop_target.min_width, Some(220));
        assert_eq!(drop_target.min_height, Some(156));
        assert!(!drop_target.resizable);
        assert!(!drop_target.decorations);
        assert!(drop_target.always_on_top);
        assert!(drop_target.start_minimized);
    }
}
