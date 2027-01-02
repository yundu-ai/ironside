//! Desktop host extension event proxy, multi-window commands, hooks, and cursor mapping.

use ironside_core::geometry::Size;
use ironside_core::style::CursorShape;
use ironside_core::types::Error;
use ironside_engine::bitmap::BitmapTextureRegistry;
#[cfg(feature = "a11y-accesskit")]
use ironside_platform::a11y::accesskit_winit;
use ironside_platform::desktop_services::{GlobalHotkeyManager, SystemVisualPreferences};
use ironside_platform::{WindowHandle, WinitWindowController};
use winit::event_loop::EventLoopProxy;
use winit::window::CursorIcon;

use super::winit_host::MultiWindowContext;
use super::{CloseAction, DesktopApp};

/// Thread-safe window lifecycle commands delivered through [`DesktopEventProxy`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowHostCommand {
    Show(WindowHandle),
    Hide(WindowHandle),
    Focus(WindowHandle),
    Close(WindowHandle),
    SetTitle(WindowHandle, String),
    SetMinimized(WindowHandle, bool),
    SetAlwaysOnTop(WindowHandle, bool),
    SetFullscreen(WindowHandle, bool),
    ExitApp,
}

/// User event used to wake the desktop event loop from background threads, AccessKit handlers, or
/// host extensions (tray icon clicks, native menu commands, external IPC).
#[derive(Debug)]
pub enum DesktopWakeEvent<E = ()> {
    KernelChanged,
    UiTasksPending,
    WindowCommand(WindowHostCommand),
    MenuItemClicked(String),
    TrayIconClicked,
    GlobalHotkeyTriggered(u32),
    VisualPreferencesChanged(SystemVisualPreferences),
    Custom(E),
    #[cfg(feature = "a11y-accesskit")]
    AccessKit(accesskit_winit::Event),
}

#[cfg(feature = "a11y-accesskit")]
impl<E> From<accesskit_winit::Event> for DesktopWakeEvent<E> {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::AccessKit(event)
    }
}

/// Thread-safe handle injecting custom application events and window commands into `WinitHost`.
pub struct DesktopEventProxy<E: Send + 'static = ()> {
    pub(super) proxy: EventLoopProxy<DesktopWakeEvent<E>>,
}

impl<E: Send + 'static> Clone for DesktopEventProxy<E> {
    fn clone(&self) -> Self {
        Self {
            proxy: self.proxy.clone(),
        }
    }
}

impl<E: Send + 'static> DesktopEventProxy<E> {
    pub fn send_custom(&self, event: E) -> std::result::Result<(), Error> {
        self.proxy
            .send_event(DesktopWakeEvent::Custom(event))
            .map_err(|_| Error::PlatformError("desktop event loop is closed".into()))
    }

    pub fn wake_kernel(&self) -> std::result::Result<(), Error> {
        self.proxy
            .send_event(DesktopWakeEvent::KernelChanged)
            .map_err(|_| Error::PlatformError("desktop event loop is closed".into()))
    }

    pub fn wake_ui_tasks(&self) -> std::result::Result<(), Error> {
        self.proxy
            .send_event(DesktopWakeEvent::UiTasksPending)
            .map_err(|_| Error::PlatformError("desktop event loop is closed".into()))
    }

    pub fn send_window_command(&self, cmd: WindowHostCommand) -> std::result::Result<(), Error> {
        self.proxy
            .send_event(DesktopWakeEvent::WindowCommand(cmd))
            .map_err(|_| Error::PlatformError("desktop event loop is closed".into()))
    }

    pub fn show_window(&self, handle: WindowHandle) -> std::result::Result<(), Error> {
        self.send_window_command(WindowHostCommand::Show(handle))
    }

    pub fn hide_window(&self, handle: WindowHandle) -> std::result::Result<(), Error> {
        self.send_window_command(WindowHostCommand::Hide(handle))
    }

    pub fn focus_window(&self, handle: WindowHandle) -> std::result::Result<(), Error> {
        self.send_window_command(WindowHostCommand::Focus(handle))
    }

    pub fn close_window(&self, handle: WindowHandle) -> std::result::Result<(), Error> {
        self.send_window_command(WindowHostCommand::Close(handle))
    }

    pub fn set_window_title(
        &self,
        handle: WindowHandle,
        title: impl Into<String>,
    ) -> std::result::Result<(), Error> {
        self.send_window_command(WindowHostCommand::SetTitle(handle, title.into()))
    }

    pub fn set_window_minimized(
        &self,
        handle: WindowHandle,
        minimized: bool,
    ) -> std::result::Result<(), Error> {
        self.send_window_command(WindowHostCommand::SetMinimized(handle, minimized))
    }

    pub fn set_window_always_on_top(
        &self,
        handle: WindowHandle,
        always_on_top: bool,
    ) -> std::result::Result<(), Error> {
        self.send_window_command(WindowHostCommand::SetAlwaysOnTop(handle, always_on_top))
    }

    pub fn set_window_fullscreen(
        &self,
        handle: WindowHandle,
        fullscreen: bool,
    ) -> std::result::Result<(), Error> {
        self.send_window_command(WindowHostCommand::SetFullscreen(handle, fullscreen))
    }

    pub fn exit_app(&self) -> std::result::Result<(), Error> {
        self.send_window_command(WindowHostCommand::ExitApp)
    }

    pub fn send_menu_item(&self, item_id: impl Into<String>) -> std::result::Result<(), Error> {
        self.proxy
            .send_event(DesktopWakeEvent::MenuItemClicked(item_id.into()))
            .map_err(|_| Error::PlatformError("desktop event loop is closed".into()))
    }

    pub fn send_tray_click(&self) -> std::result::Result<(), Error> {
        self.proxy
            .send_event(DesktopWakeEvent::TrayIconClicked)
            .map_err(|_| Error::PlatformError("desktop event loop is closed".into()))
    }

    pub fn send_global_hotkey(&self, hotkey_id: u32) -> std::result::Result<(), Error> {
        self.proxy
            .send_event(DesktopWakeEvent::GlobalHotkeyTriggered(hotkey_id))
            .map_err(|_| Error::PlatformError("desktop event loop is closed".into()))
    }

    pub fn send_visual_preferences(
        &self,
        prefs: SystemVisualPreferences,
    ) -> std::result::Result<(), Error> {
        self.proxy
            .send_event(DesktopWakeEvent::VisualPreferencesChanged(prefs))
            .map_err(|_| Error::PlatformError("desktop event loop is closed".into()))
    }
}

pub type WindowReadyHook<E> = Box<dyn FnMut(&WinitWindowController, DesktopEventProxy<E>)>;
pub type CloseRequestHook = Box<dyn FnMut(&WinitWindowController) -> CloseAction>;
pub type WindowCloseRequestHook =
    Box<dyn FnMut(WindowHandle, &WinitWindowController) -> CloseAction>;
pub type WindowClosedHook = Box<dyn FnMut(WindowHandle)>;
pub type WindowResizeHook = Box<dyn FnMut(WindowHandle, Size<f32>, f32)>;
pub type CustomEventHook<E> = Box<dyn FnMut(E, &WinitWindowController, &mut DesktopApp) -> bool>;
pub type MultiWindowEventHook<E> = Box<dyn FnMut(E, &mut MultiWindowContext<'_, E>)>;
pub type MenuEventHook = Box<dyn FnMut(String, &mut DesktopApp) -> bool>;
pub type TrayEventHook = Box<dyn FnMut(&mut DesktopApp) -> bool>;
pub type GlobalHotkeyHook = Box<dyn FnMut(u32, &mut DesktopApp) -> bool>;
pub type VisualPreferencesHook = Box<dyn FnMut(SystemVisualPreferences, &mut DesktopApp) -> bool>;

/// Extension hooks exposed to desktop applications for raw window handles, window control,
/// multi-window lifecycle, resize notifications, shared bitmap sync, desktop system services
/// (menus, tray, global hotkeys, visual preferences), and custom events.
pub struct HostExtensionHooks<E: Send + 'static = ()> {
    pub on_window_ready: Option<WindowReadyHook<E>>,
    pub on_custom_event: Option<CustomEventHook<E>>,
    /// Multi-window custom event hook able to open, focus, update, and close OS child windows on
    /// the UI thread with access to `!Send` reactive `Signal`s. Takes precedence over
    /// `on_custom_event` when set.
    pub on_multi_window_event: Option<MultiWindowEventHook<E>>,
    /// Single-window close policy for the primary window (default: exit the loop).
    pub on_close_requested: Option<CloseRequestHook>,
    /// Per-window close policy invoked for primary and child windows (takes precedence over
    /// `on_close_requested` when set).
    pub on_window_close_requested: Option<WindowCloseRequestHook>,
    /// Called after a child window is closed and its surface and widget tree are released.
    pub on_window_closed: Option<WindowClosedHook>,
    /// Called whenever any host window resizes or changes DPI scale factor.
    pub on_window_resized: Option<WindowResizeHook>,
    /// Native menu item activation callback dispatched on the UI thread.
    pub on_menu_event: Option<MenuEventHook>,
    /// System tray icon click callback dispatched on the UI thread.
    pub on_tray_event: Option<TrayEventHook>,
    /// Global hotkey activation callback dispatched on the UI thread.
    pub on_global_hotkey: Option<GlobalHotkeyHook>,
    /// Optional host-owned global hotkey manager polled automatically by the event loop.
    pub global_hotkeys: Option<GlobalHotkeyManager>,
    /// System accessibility & visual preferences callback invoked at startup and on theme changes.
    pub on_visual_preferences: Option<VisualPreferencesHook>,
    /// Optional shared bitmap texture registry automatically synced to every window's `GpuRenderer`.
    pub bitmap_registry: Option<BitmapTextureRegistry>,
}

impl<E: Send + 'static> Default for HostExtensionHooks<E> {
    fn default() -> Self {
        Self {
            on_window_ready: None,
            on_custom_event: None,
            on_multi_window_event: None,
            on_close_requested: None,
            on_window_close_requested: None,
            on_window_closed: None,
            on_window_resized: None,
            on_menu_event: None,
            on_tray_event: None,
            on_global_hotkey: None,
            global_hotkeys: None,
            on_visual_preferences: None,
            bitmap_registry: None,
        }
    }
}

pub(super) fn map_cursor_icon(shape: CursorShape) -> CursorIcon {
    match shape {
        CursorShape::Default => CursorIcon::Default,
        CursorShape::Pointer => CursorIcon::Pointer,
        CursorShape::Text => CursorIcon::Text,
        CursorShape::ColResize => CursorIcon::ColResize,
        CursorShape::RowResize => CursorIcon::RowResize,
        CursorShape::NotAllowed => CursorIcon::NotAllowed,
        CursorShape::Grab => CursorIcon::Grab,
        CursorShape::Grabbing => CursorIcon::Grabbing,
    }
}
