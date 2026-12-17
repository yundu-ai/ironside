//! Multi-window registry, per-window event routing, and close-to-hide policy (ADR-0018 §4).

use std::collections::BTreeMap;
use std::fmt;

use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_engine::runtime::{Key, Modifiers as KeyModifiers, PointerButton};
use ironside_platform::{WindowConfig, WindowHandle};

use super::{DesktopApp, sanitize_scale};

/// Action taken when a window receives a close request from the OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloseAction {
    #[default]
    Close,
    Hide,
    Ignore,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowRegistryError {
    MultiWindowUnsupported,
    UnknownWindow(WindowHandle),
}

impl fmt::Display for WindowRegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MultiWindowUnsupported => {
                write!(f, "multi-window creation is unsupported on this host")
            }
            Self::UnknownWindow(h) => write!(f, "unknown window handle {:?}", h),
        }
    }
}

impl std::error::Error for WindowRegistryError {}

type ClosePolicyFn = Box<dyn Fn(WindowHandle) -> CloseAction>;

pub struct WindowEntry {
    pub handle: WindowHandle,
    pub config: WindowConfig,
    pub visible: bool,
    pub app: DesktopApp,
}

/// Manages multiple independent [`DesktopApp`] roots keyed by [`WindowHandle`].
pub struct WindowRegistry {
    allow_multi_window: bool,
    next_id: u64,
    windows: BTreeMap<u64, WindowEntry>,
    close_policy: Option<ClosePolicyFn>,
}

impl WindowRegistry {
    pub fn new(allow_multi_window: bool) -> Self {
        Self {
            allow_multi_window,
            next_id: 1,
            windows: BTreeMap::new(),
            close_policy: None,
        }
    }

    pub fn set_close_policy(&mut self, policy: impl Fn(WindowHandle) -> CloseAction + 'static) {
        self.close_policy = Some(Box::new(policy));
    }

    pub fn create_window<C: Component>(
        &mut self,
        config: WindowConfig,
        root: C,
        scale_factor: f32,
    ) -> Result<WindowHandle, WindowRegistryError> {
        if !self.allow_multi_window && !self.windows.is_empty() {
            return Err(WindowRegistryError::MultiWindowUnsupported);
        }
        let handle = WindowHandle(self.next_id);
        self.next_id += 1;
        let scale = sanitize_scale(scale_factor);
        let logical = Size::new(config.width as f32, config.height as f32);
        let mut app = DesktopApp::new(root, logical, scale);
        app.focus_next();
        self.windows.insert(
            handle.0,
            WindowEntry {
                handle,
                config,
                visible: true,
                app,
            },
        );
        Ok(handle)
    }

    pub fn len(&self) -> usize {
        self.windows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    pub fn visible_count(&self) -> usize {
        self.windows.values().filter(|w| w.visible).count()
    }

    pub fn window_handles(&self) -> Vec<WindowHandle> {
        self.windows.values().map(|w| w.handle).collect()
    }

    pub fn get(&self, handle: WindowHandle) -> Option<&WindowEntry> {
        self.windows.get(&handle.0)
    }

    pub fn get_mut(&mut self, handle: WindowHandle) -> Option<&mut WindowEntry> {
        self.windows.get_mut(&handle.0)
    }

    pub fn show_window(&mut self, handle: WindowHandle) -> Result<(), WindowRegistryError> {
        let entry = self
            .windows
            .get_mut(&handle.0)
            .ok_or(WindowRegistryError::UnknownWindow(handle))?;
        entry.visible = true;
        entry.app.request_redraw();
        Ok(())
    }

    pub fn hide_window(&mut self, handle: WindowHandle) -> Result<(), WindowRegistryError> {
        let entry = self
            .windows
            .get_mut(&handle.0)
            .ok_or(WindowRegistryError::UnknownWindow(handle))?;
        entry.visible = false;
        Ok(())
    }

    pub fn is_visible(&self, handle: WindowHandle) -> Option<bool> {
        self.windows.get(&handle.0).map(|w| w.visible)
    }

    pub fn close_window(&mut self, handle: WindowHandle) -> bool {
        self.windows.remove(&handle.0).is_some()
    }

    /// Evaluates the registered close policy for `handle` and applies `Close`, `Hide`, or `Ignore`.
    pub fn handle_close_requested(
        &mut self,
        handle: WindowHandle,
    ) -> Result<CloseAction, WindowRegistryError> {
        if !self.windows.contains_key(&handle.0) {
            return Err(WindowRegistryError::UnknownWindow(handle));
        }
        let action = self
            .close_policy
            .as_ref()
            .map_or(CloseAction::Close, |f| f(handle));
        match action {
            CloseAction::Close => {
                self.windows.remove(&handle.0);
            }
            CloseAction::Hide => {
                if let Some(entry) = self.windows.get_mut(&handle.0) {
                    entry.visible = false;
                }
            }
            CloseAction::Ignore => {}
        }
        Ok(action)
    }

    pub fn route_click(
        &mut self,
        handle: WindowHandle,
        physical_x: f64,
        physical_y: f64,
        button: PointerButton,
    ) -> Result<bool, WindowRegistryError> {
        let entry = self
            .windows
            .get_mut(&handle.0)
            .ok_or(WindowRegistryError::UnknownWindow(handle))?;
        Ok(entry
            .app
            .handle_physical_click(physical_x, physical_y, button))
    }

    pub fn route_keyboard(
        &mut self,
        handle: WindowHandle,
        key: Key,
        modifiers: KeyModifiers,
    ) -> Result<bool, WindowRegistryError> {
        let entry = self
            .windows
            .get_mut(&handle.0)
            .ok_or(WindowRegistryError::UnknownWindow(handle))?;
        Ok(entry.app.handle_keyboard(key, modifiers))
    }

    pub fn route_resize(
        &mut self,
        handle: WindowHandle,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> Result<bool, WindowRegistryError> {
        let entry = self
            .windows
            .get_mut(&handle.0)
            .ok_or(WindowRegistryError::UnknownWindow(handle))?;
        Ok(entry
            .app
            .handle_resize(physical_width, physical_height, scale_factor))
    }
}
