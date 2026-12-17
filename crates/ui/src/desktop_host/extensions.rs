//! Desktop host extension event proxy, hooks, and cursor mapping (issue 27).

use ironside_core::style::CursorShape;
use ironside_core::types::Error;
use ironside_platform::WinitWindowController;
#[cfg(feature = "a11y-accesskit")]
use ironside_platform::a11y::accesskit_winit;
use winit::event_loop::EventLoopProxy;
use winit::window::CursorIcon;

use super::DesktopApp;

/// User event used to wake the desktop event loop from background threads, AccessKit handlers, or
/// host extensions (tray icon clicks, native menu commands, external IPC).
#[derive(Debug)]
pub enum DesktopWakeEvent<E = ()> {
    KernelChanged,
    UiTasksPending,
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

/// Thread-safe handle injecting custom application events into the running `WinitHost` event loop.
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
}

pub type WindowReadyHook<E> = Box<dyn FnMut(&WinitWindowController, DesktopEventProxy<E>)>;
pub type CustomEventHook<E> = Box<dyn FnMut(E, &WinitWindowController, &mut DesktopApp) -> bool>;

/// Extension hooks exposed to desktop applications for raw window handles, window control, and
/// custom event-loop messages (issue 27).
pub struct HostExtensionHooks<E: Send + 'static = ()> {
    pub on_window_ready: Option<WindowReadyHook<E>>,
    pub on_custom_event: Option<CustomEventHook<E>>,
}

impl<E: Send + 'static> Default for HostExtensionHooks<E> {
    fn default() -> Self {
        Self {
            on_window_ready: None,
            on_custom_event: None,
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
