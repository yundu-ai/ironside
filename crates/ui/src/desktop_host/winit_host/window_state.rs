//! Per-window GPU surface, `DesktopApp`, native view islands, and multi-window lifecycle table.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Once};
use std::time::Duration;

use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_core::text::set_active_text_layout_engine;
use ironside_core::types::{Error, WidgetId};
use ironside_engine::bitmap::BitmapTextureRegistry;
#[cfg(feature = "a11y-accesskit")]
use ironside_platform::WinitAccessKitAdapter;
use ironside_platform::{
    DesktopNativeViewHost, NativeIslandCapability, NativeIslandManager, NativeTextInputState,
    WindowConfig, WindowController, WindowHandle, WinitWindowController,
};
use ironside_render_gpu::{CosmicTextLayoutEngine, GpuRenderer};
use ironside_widget::semantic_surface::KernelSurfaceSync;
use ironside_widget::{ThemeMode, set_system_color_scheme, theme_signal};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event_loop::ActiveEventLoop;
#[cfg(feature = "a11y-accesskit")]
use winit::event_loop::EventLoopProxy;
use winit::window::{Theme, Window, WindowId};

use super::render_backend::WindowRenderer;
use super::{BoxedRoot, build_window_attributes, map_winit_theme};
#[cfg(feature = "a11y-accesskit")]
use crate::desktop_host::extensions::DesktopWakeEvent;
use crate::desktop_host::extensions::{DesktopEventProxy, WindowClosedHook, WindowHostCommand};
use crate::desktop_host::{DesktopApp, sanitize_scale};

pub(super) struct CreateWindowParams<'a, E: Send + 'static> {
    pub(super) handle: WindowHandle,
    pub(super) is_primary: bool,
    pub(super) config: &'a WindowConfig,
    pub(super) root: Box<dyn Component>,
    pub(super) sync: Option<KernelSurfaceSync>,
    pub(super) shared_bitmaps: Option<BitmapTextureRegistry>,
    pub(super) proxy: &'a DesktopEventProxy<E>,
    #[cfg(feature = "a11y-accesskit")]
    pub(super) a11y_proxy: &'a EventLoopProxy<DesktopWakeEvent<E>>,
}

/// Cohesive bidirectional table owning all live OS windows and their logical [`WindowHandle`]s.
pub(super) struct WindowTable {
    windows: HashMap<WindowId, HostWindow>,
    handle_to_id: BTreeMap<WindowHandle, WindowId>,
    primary_handle: Option<WindowHandle>,
    next_handle: u64,
    next_drop_handle: u64,
}

impl WindowTable {
    pub(super) fn new() -> Self {
        Self {
            windows: HashMap::new(),
            handle_to_id: BTreeMap::new(),
            primary_handle: None,
            next_handle: 1,
            next_drop_handle: 1,
        }
    }

    pub(super) fn allocate_handle(&mut self) -> WindowHandle {
        let handle = WindowHandle(self.next_handle);
        self.next_handle += 1;
        handle
    }

    pub(super) fn allocate_drop_handle(&mut self) -> u64 {
        let handle = self.next_drop_handle;
        self.next_drop_handle += 1;
        handle
    }

    pub(super) fn insert(&mut self, win: HostWindow) {
        let id = win.window.id();
        let handle = win.handle;
        if win.is_primary {
            self.primary_handle = Some(handle);
        }
        self.handle_to_id.insert(handle, id);
        self.windows.insert(id, win);
    }

    pub(super) fn primary_handle(&self) -> Option<WindowHandle> {
        self.primary_handle
    }

    pub(super) fn handles(&self) -> Vec<WindowHandle> {
        self.handle_to_id.keys().copied().collect()
    }

    pub(super) fn window_ids(&self) -> Vec<WindowId> {
        self.windows.keys().copied().collect()
    }

    pub(super) fn get(&self, id: WindowId) -> Option<&HostWindow> {
        self.windows.get(&id)
    }

    pub(super) fn get_mut(&mut self, id: WindowId) -> Option<&mut HostWindow> {
        self.windows.get_mut(&id)
    }

    pub(super) fn get_by_handle(&self, handle: WindowHandle) -> Option<&HostWindow> {
        let id = self.handle_to_id.get(&handle)?;
        self.windows.get(id)
    }

    pub(super) fn get_mut_by_handle(&mut self, handle: WindowHandle) -> Option<&mut HostWindow> {
        let id = self.handle_to_id.get(&handle).copied()?;
        self.windows.get_mut(&id)
    }

    pub(super) fn values_mut(&mut self) -> impl Iterator<Item = &mut HostWindow> {
        self.windows.values_mut()
    }

    pub(super) fn earliest_deadline(&self) -> Option<Duration> {
        self.windows
            .values()
            .filter_map(|w| w.app.next_deadline())
            .min()
    }

    pub(super) fn flush_all(&mut self) {
        for win in self.windows.values_mut() {
            let _ = win.flush_and_request_redraw();
        }
    }

    /// Unmounts every mounted window cleanly, releases all GPU surfaces, and exits the loop.
    pub(super) fn close_all(&mut self, event_loop: &ActiveEventLoop) {
        for (_, mut win) in self.windows.drain() {
            win.app.runtime_mut().unmount();
        }
        self.handle_to_id.clear();
        self.primary_handle = None;
        event_loop.exit();
    }

    /// Closes a single window by [`WindowHandle`]. Primary window closure destroys all windows and
    /// exits the loop; child window closure unmounts and frees only that window, notifies
    /// `on_window_closed`, and flushes remaining windows so reactive updates paint immediately.
    pub(super) fn close_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        handle: WindowHandle,
        on_window_closed: Option<&mut WindowClosedHook>,
    ) -> bool {
        let Some(window_id) = self.handle_to_id.remove(&handle) else {
            return false;
        };
        let Some(mut removed) = self.windows.remove(&window_id) else {
            return false;
        };
        let was_primary = removed.is_primary;
        removed.app.runtime_mut().unmount();
        drop(removed);
        if was_primary {
            self.close_all(event_loop);
        } else {
            if let Some(cb) = on_window_closed {
                cb(handle);
            }
            self.flush_all();
        }
        true
    }

    pub(super) fn apply_command(
        &mut self,
        event_loop: &ActiveEventLoop,
        cmd: WindowHostCommand,
        on_window_closed: Option<&mut WindowClosedHook>,
    ) {
        match cmd {
            WindowHostCommand::Show(handle) => {
                if let Some(win) = self.get_by_handle(handle) {
                    let _ = win.controller.show();
                    win.window.request_redraw();
                }
            }
            WindowHostCommand::Hide(handle) => {
                if let Some(win) = self.get_by_handle(handle) {
                    let _ = win.controller.hide();
                }
            }
            WindowHostCommand::Focus(handle) => {
                if let Some(win) = self.get_by_handle(handle) {
                    let _ = win.controller.focus();
                }
            }
            WindowHostCommand::Close(handle) => {
                self.close_window(event_loop, handle, on_window_closed);
            }
            WindowHostCommand::SetTitle(handle, title) => {
                if let Some(win) = self.get_by_handle(handle) {
                    let _ = win.controller.set_title(&title);
                }
            }
            WindowHostCommand::SetMinimized(handle, minimized) => {
                if let Some(win) = self.get_by_handle(handle) {
                    let _ = win.controller.set_minimized(minimized);
                }
            }
            WindowHostCommand::SetAlwaysOnTop(handle, always_on_top) => {
                if let Some(win) = self.get_by_handle(handle) {
                    let _ = win.controller.set_always_on_top(always_on_top);
                }
            }
            WindowHostCommand::SetFullscreen(handle, fullscreen) => {
                if let Some(win) = self.get_mut_by_handle(handle) {
                    win.set_fullscreen_and_notify(fullscreen);
                }
            }
            WindowHostCommand::ExitApp => self.close_all(event_loop),
        }
    }
}

pub(super) struct HostWindow {
    pub(super) handle: WindowHandle,
    pub(super) is_primary: bool,
    // Declared before `window` so native child views and the render thread tear down before
    // the parent OS window drops.
    pub(super) native_islands: Option<NativeIslandManager<DesktopNativeViewHost>>,
    pub(super) renderer: WindowRenderer,
    wake_ui_tasks: Arc<dyn Fn() + Send + Sync>,
    pub(super) window: Arc<Window>,
    pub(super) controller: WinitWindowController,
    pub(super) app: DesktopApp,
    pub(super) cursor_pos: (f64, f64),
    applied_window_theme: Option<Option<Theme>>,
    pub(super) is_fullscreen: bool,
    #[cfg(feature = "a11y-accesskit")]
    pub(super) a11y_adapter: Option<WinitAccessKitAdapter>,
}

impl HostWindow {
    pub(super) fn create<E: Send + 'static>(
        event_loop: &ActiveEventLoop,
        params: CreateWindowParams<'_, E>,
    ) -> Result<Self, Error> {
        let attrs = build_window_attributes(params.config);
        let window = event_loop
            .create_window(attrs)
            .map(Arc::new)
            .map_err(|err| Error::PlatformError(format!("failed to create window: {err}")))?;

        // Sync host OS color scheme before mounting the root component so the first frame uses
        // the active system palette without a redundant initial rebuild.
        if let Some(theme) = window.theme() {
            set_system_color_scheme(map_winit_theme(theme));
        }

        let scale = window.scale_factor() as f32;
        let phys = window.inner_size();
        let logical = Size::new(
            (phys.width as f32) / sanitize_scale(scale),
            (phys.height as f32) / sanitize_scale(scale),
        );

        static TEXT_ENGINE_INIT: Once = Once::new();
        TEXT_ENGINE_INIT.call_once(|| {
            set_active_text_layout_engine(CosmicTextLayoutEngine::shared());
        });

        let gpu_renderer = GpuRenderer::new_with_surface(Arc::clone(&window), logical, scale)?;

        let mut app = match params.sync {
            Some(sync) => {
                DesktopApp::with_kernel_sync(BoxedRoot(params.root), sync, logical, scale)
            }
            None => DesktopApp::new(BoxedRoot(params.root), logical, scale),
        };
        if let Some(registry) = params.shared_bitmaps {
            app.set_bitmap_registry(registry);
        }
        // On macOS, render directly on the winit UI thread to eliminate 1-slot RenderThreadHost
        // mailbox conflation under 60/120 Hz ProMotion VSync pacing.
        let renderer =
            WindowRenderer::try_new_prefer_threaded(gpu_renderer, cfg!(target_os = "macos"))?;
        let wake_proxy = params.proxy.clone();
        let wake_ui_tasks: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = wake_proxy.wake_ui_tasks();
        });
        let wake_for_app = Arc::clone(&wake_ui_tasks);
        app.ui_proxy().set_wakeup(move || wake_for_app());
        app.focus_next();

        #[cfg(feature = "a11y-accesskit")]
        let a11y_adapter = Some(WinitAccessKitAdapter::new(
            event_loop,
            &window,
            params.a11y_proxy.clone(),
        ));

        if params.config.start_minimized {
            window.set_minimized(true);
            window.set_visible(true);
        } else {
            #[cfg(feature = "a11y-accesskit")]
            window.set_visible(true);
            window.request_redraw();
        }

        let controller = WinitWindowController::new(Arc::clone(&window));
        let is_fullscreen = controller.is_fullscreen().unwrap_or(false);

        let mut host_window = Self {
            handle: params.handle,
            is_primary: params.is_primary,
            native_islands: None,
            wake_ui_tasks,
            window,
            controller,
            renderer,
            app,
            cursor_pos: (0.0, 0.0),
            applied_window_theme: None,
            is_fullscreen,
            #[cfg(feature = "a11y-accesskit")]
            a11y_adapter,
        };
        host_window.sync_window_theme();
        Ok(host_window)
    }

    pub(super) fn sync_fullscreen_state(&mut self) {
        let current = self
            .controller
            .is_fullscreen()
            .unwrap_or(self.is_fullscreen);
        if current != self.is_fullscreen {
            self.is_fullscreen = current;
            if self.app.handle_fullscreen_changed(current) {
                self.window.request_redraw();
                self.sync_a11y_if_active();
            }
        }
    }

    pub(super) fn set_fullscreen_and_notify(&mut self, fullscreen: bool) {
        if self.controller.set_fullscreen(fullscreen).is_ok() && fullscreen != self.is_fullscreen {
            self.is_fullscreen = fullscreen;
            if self.app.handle_fullscreen_changed(fullscreen) {
                self.window.request_redraw();
                self.sync_a11y_if_active();
            }
        }
    }

    pub(super) fn sync_window_theme(&mut self) {
        let desired = match theme_signal().get_untracked().mode {
            ThemeMode::Light => Some(Theme::Light),
            ThemeMode::Dark => Some(Theme::Dark),
            ThemeMode::System => None,
        };
        if self.applied_window_theme != Some(desired) {
            self.applied_window_theme = Some(desired);
            self.window.set_theme(desired);
        }
    }

    pub(super) fn sync_ime(&self) {
        if let Some(rect) = self.app.ime_cursor_area() {
            self.window.set_ime_allowed(true);
            self.window.set_ime_cursor_area(
                LogicalPosition::new(rect.x, rect.y),
                LogicalSize::new(rect.width.max(1.0), rect.height.max(1.0)),
            );
        } else {
            self.window.set_ime_allowed(false);
        }
    }

    pub(super) fn sync_a11y_if_active(&mut self) {
        #[cfg(feature = "a11y-accesskit")]
        if let Some(adapter) = self.a11y_adapter.as_mut() {
            adapter.update_if_active(|| self.app.take_a11y_update(false));
        }
    }

    /// Lazily attaches [`DesktopNativeViewHost`] to this window and wires native edit wakeups into
    /// the host event loop.
    pub(super) fn attach_native_islands(&mut self) -> NativeIslandCapability {
        if let Some(manager) = self.native_islands.as_ref() {
            return manager.capability();
        }
        let (mut host, cap) = DesktopNativeViewHost::attach_or_fallback(
            &self.controller,
            &self.controller,
            self.app.logical_size(),
            self.app.scale_factor(),
        );
        let wake = Arc::clone(&self.wake_ui_tasks);
        host.set_wake_callback(move || wake());
        self.native_islands = Some(NativeIslandManager::new(host));
        cap
    }

    /// Synchronizes Native View Islands against `desired`, hiding islands occluded by active
    /// modal or intersecting non-modal overlays (ADR-0017 §9).
    pub(super) fn sync_native_islands(
        &mut self,
        desired: &[NativeTextInputState],
    ) -> NativeIslandCapability {
        let cap = self.attach_native_islands();
        if let Some(manager) = self.native_islands.as_mut() {
            self.app.sync_native_islands(manager, desired);
        }
        cap
    }

    pub(super) fn poll_native_island_events(&mut self) -> Vec<(WidgetId, String)> {
        self.native_islands
            .as_mut()
            .map_or_else(Vec::new, NativeIslandManager::process_host_events)
    }

    pub(super) fn update_native_islands_viewport(&mut self, logical: Size<f32>, scale: f32) {
        if let Some(manager) = self.native_islands.as_mut() {
            manager.update_viewport(logical, scale);
        }
    }

    /// Automatically synchronizes unified `.native()` controls when the mounted tree contains
    /// any `.native()` widget (or once `native_islands` is attached), and routes inbound OS
    /// control events back into [`DesktopApp`].
    pub(super) fn sync_native_controls_auto(&mut self) -> bool {
        let snapshots = self.app.collect_native_controls();
        if snapshots.is_empty() && self.native_islands.is_none() {
            return false;
        }
        let _ = self.attach_native_islands();
        let Some(manager) = self.native_islands.as_mut() else {
            return false;
        };
        !self
            .app
            .sync_native_control_snapshots(manager, snapshots)
            .is_empty()
    }

    pub(super) fn flush_and_request_redraw(&mut self) -> bool {
        let changed = self.app.flush_external_updates() || self.app.has_pending_bitmap_sync();
        if changed {
            self.window.request_redraw();
            self.sync_a11y_if_active();
        }
        changed
    }

    pub(super) fn advance_time_and_redraw(&mut self, elapsed: Duration) {
        if self.app.advance_time(elapsed) || self.app.has_pending_bitmap_sync() {
            self.window.request_redraw();
            self.sync_a11y_if_active();
        }
    }

    pub(super) fn render_if_needed(&mut self) {
        self.sync_window_theme();
        self.renderer.render_if_needed(&mut self.app);
        self.sync_a11y_if_active();
    }
}
