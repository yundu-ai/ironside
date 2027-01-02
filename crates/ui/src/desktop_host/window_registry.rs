//! Multi-window registry, per-window event routing, and close-to-hide policy (ADR-0018 §4).

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_engine::runtime::{
    ExternalDropKind, ImeEventKind, Key, Modifiers as KeyModifiers, PointerButton,
    PointerEventKind, PointerType, ScrollDelta,
};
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

/// Semantic OS window role for multi-window desktop coordination (ADR-0039 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowRole {
    #[default]
    Main,
    Document,
    UtilityPanel,
    ModalChild,
    Popup,
}

/// Cross-window panel tear-off transport mode documenting Wayland global-coordinate constraints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TearOffTransport {
    /// macOS / Windows / X11 where client-requested global screen coordinates are honored.
    GlobalScreenCoords,
    /// Linux Wayland where global screen coordinates are restricted by compositor security;
    /// tear-off spawns an independent `xdg_toplevel` utility window positioned by the compositor.
    WaylandXdgToplevelFallback,
}

impl TearOffTransport {
    pub const fn for_display_server(is_wayland: bool) -> Self {
        if is_wayland {
            Self::WaylandXdgToplevelFallback
        } else {
            Self::GlobalScreenCoords
        }
    }
}

/// Metadata tracking a panel torn off from a parent window's `DockLayoutState`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetachedPanelEntry {
    pub window: WindowHandle,
    pub source_window: WindowHandle,
    pub panel: ironside_widget::DockPanelSpec,
    pub transport: TearOffTransport,
}

pub struct WindowEntry {
    pub handle: WindowHandle,
    pub role: WindowRole,
    pub parent: Option<WindowHandle>,
    pub a11y_root_id: ironside_core::a11y::A11yNodeId,
    pub config: WindowConfig,
    pub visible: bool,
    pub app: DesktopApp,
}

/// Manages multiple independent [`DesktopApp`] roots keyed by [`WindowHandle`] with explicit
/// [`WindowRole`]s, independent focus & accessibility roots, shared theme/locale propagation,
/// and `DockLayout` panel tear-off / re-docking.
pub struct WindowRegistry {
    allow_multi_window: bool,
    next_id: u64,
    windows: BTreeMap<u64, WindowEntry>,
    detached_panels: BTreeMap<u64, DetachedPanelEntry>,
    close_policy: Option<ClosePolicyFn>,
}

impl WindowRegistry {
    pub fn new(allow_multi_window: bool) -> Self {
        Self {
            allow_multi_window,
            next_id: 1,
            windows: BTreeMap::new(),
            detached_panels: BTreeMap::new(),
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
        let role = if self.windows.is_empty() {
            WindowRole::Main
        } else {
            WindowRole::Document
        };
        self.create_window_with_role(config, role, None, root, scale_factor)
    }

    pub fn create_window_with_role<C: Component>(
        &mut self,
        config: WindowConfig,
        role: WindowRole,
        parent: Option<WindowHandle>,
        root: C,
        scale_factor: f32,
    ) -> Result<WindowHandle, WindowRegistryError> {
        if !self.allow_multi_window && !self.windows.is_empty() {
            return Err(WindowRegistryError::MultiWindowUnsupported);
        }
        if let Some(p) = parent
            && !self.windows.contains_key(&p.0)
        {
            return Err(WindowRegistryError::UnknownWindow(p));
        }
        let handle = WindowHandle(self.next_id);
        self.next_id += 1;
        let scale = sanitize_scale(scale_factor);
        let logical = Size::new(config.width as f32, config.height as f32);
        let mut app = DesktopApp::new(root, logical, scale);
        app.focus_next();
        let a11y_root_id =
            ironside_core::a11y::A11yNodeId::from_key_str(&format!("window/{}", handle.0));
        self.windows.insert(
            handle.0,
            WindowEntry {
                handle,
                role,
                parent,
                a11y_root_id,
                config,
                visible: true,
                app,
            },
        );
        Ok(handle)
    }

    /// Synchronizes global reactive theme mode and accessibility preferences across every live
    /// window and marks all windows dirty for incremental redraw.
    pub fn broadcast_theme_and_preferences(
        &mut self,
        mode: ironside_widget::ThemeMode,
        prefs: ironside_core::a11y::AccessibilityPreferences,
    ) {
        ironside_widget::set_theme_mode(mode);
        ironside_widget::set_accessibility_preferences(prefs);
        for entry in self.windows.values_mut() {
            entry.app.runtime_mut().set_accessibility_preferences(prefs);
            entry.app.request_redraw();
        }
    }

    /// Tears a docked panel out of `dock_state` into a standalone `WindowRole::UtilityPanel` window.
    #[allow(clippy::too_many_arguments)]
    pub fn tear_off_panel<C: Component>(
        &mut self,
        source_window: WindowHandle,
        dock_state: &mut ironside_widget::DockLayoutState,
        panel_id: &str,
        config: WindowConfig,
        transport: TearOffTransport,
        panel_root: C,
        scale_factor: f32,
    ) -> Result<DetachedPanelEntry, WindowRegistryError> {
        if !self.windows.contains_key(&source_window.0) {
            return Err(WindowRegistryError::UnknownWindow(source_window));
        }
        let Some(panel) = dock_state.detach_panel(panel_id) else {
            return Err(WindowRegistryError::UnknownWindow(source_window));
        };
        let handle = self.create_window_with_role(
            config,
            WindowRole::UtilityPanel,
            Some(source_window),
            panel_root,
            scale_factor,
        )?;
        let record = DetachedPanelEntry {
            window: handle,
            source_window,
            panel,
            transport,
        };
        self.detached_panels.insert(handle.0, record.clone());
        Ok(record)
    }

    /// Re-docks a previously torn-off panel window back into `target_dock` and closes the utility window.
    pub fn redock_detached_window(
        &mut self,
        detached_window: WindowHandle,
        target_dock: &mut ironside_widget::DockLayoutState,
        target_group_id: &str,
        zone: ironside_widget::DockDropZone,
    ) -> Result<bool, WindowRegistryError> {
        let Some(record) = self.detached_panels.remove(&detached_window.0) else {
            return Err(WindowRegistryError::UnknownWindow(detached_window));
        };
        let ok = target_dock.redock_panel(record.panel, target_group_id, zone);
        self.windows.remove(&detached_window.0);
        Ok(ok)
    }

    pub fn detached_panel(&self, handle: WindowHandle) -> Option<&DetachedPanelEntry> {
        self.detached_panels.get(&handle.0)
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

    pub fn route_pointer(
        &mut self,
        handle: WindowHandle,
        kind: PointerEventKind,
        physical_pos: (f64, f64),
        button: PointerButton,
        pointer_type: PointerType,
        modifiers: KeyModifiers,
    ) -> Result<bool, WindowRegistryError> {
        let entry = self
            .windows
            .get_mut(&handle.0)
            .ok_or(WindowRegistryError::UnknownWindow(handle))?;
        Ok(entry.app.handle_physical_pointer(
            kind,
            physical_pos.0,
            physical_pos.1,
            button,
            pointer_type,
            modifiers,
        ))
    }

    pub fn route_wheel(
        &mut self,
        handle: WindowHandle,
        physical_x: f64,
        physical_y: f64,
        delta: ScrollDelta,
        modifiers: KeyModifiers,
    ) -> Result<bool, WindowRegistryError> {
        let entry = self
            .windows
            .get_mut(&handle.0)
            .ok_or(WindowRegistryError::UnknownWindow(handle))?;
        Ok(entry
            .app
            .handle_physical_wheel(physical_x, physical_y, delta, modifiers))
    }

    pub fn route_ime(
        &mut self,
        handle: WindowHandle,
        kind: ImeEventKind,
    ) -> Result<bool, WindowRegistryError> {
        let entry = self
            .windows
            .get_mut(&handle.0)
            .ok_or(WindowRegistryError::UnknownWindow(handle))?;
        Ok(entry.app.handle_ime(kind))
    }

    pub fn route_external_drop(
        &mut self,
        handle: WindowHandle,
        physical_x: f64,
        physical_y: f64,
        kind: ExternalDropKind,
    ) -> Result<bool, WindowRegistryError> {
        let entry = self
            .windows
            .get_mut(&handle.0)
            .ok_or(WindowRegistryError::UnknownWindow(handle))?;
        Ok(entry.app.handle_external_drop(physical_x, physical_y, kind))
    }

    pub fn set_window_title(
        &mut self,
        handle: WindowHandle,
        title: impl Into<String>,
    ) -> Result<(), WindowRegistryError> {
        let entry = self
            .windows
            .get_mut(&handle.0)
            .ok_or(WindowRegistryError::UnknownWindow(handle))?;
        entry.config.title = title.into();
        Ok(())
    }

    /// Returns the earliest timer deadline across all open windows.
    pub fn next_deadline(&self) -> Option<Duration> {
        self.windows
            .values()
            .filter_map(|entry| entry.app.next_deadline())
            .min()
    }

    /// Flushes external updates across all open windows and returns handles that require redraw.
    pub fn flush_all(&mut self) -> Vec<WindowHandle> {
        let mut redrawn = Vec::new();
        for entry in self.windows.values_mut() {
            if entry.app.flush_external_updates() {
                redrawn.push(entry.handle);
            }
        }
        redrawn
    }
}
