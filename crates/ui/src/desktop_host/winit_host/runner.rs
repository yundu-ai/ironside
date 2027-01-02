//! Multi-window `winit::application::ApplicationHandler` event routing and lifecycle runner.

#[cfg(feature = "debug")]
use std::time::Duration;
use std::time::Instant;

use ironside_core::component::Component;
use ironside_core::types::Error;
use ironside_engine::runtime::Modifiers as KeyModifiers;
use ironside_platform::{
    DesktopNativeViewHost, NativeIslandManager, VisualPreferencesWatcher, WindowConfig,
    WindowController, WindowHandle, map_winit_modifiers,
};
use ironside_widget::semantic_surface::KernelSurfaceSync;
use ironside_widget::set_system_color_scheme;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
#[cfg(feature = "a11y-accesskit")]
use winit::event_loop::EventLoopProxy;
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::WindowId;

use super::map_winit_theme;
use super::window_state::{CreateWindowParams, HostWindow, WindowTable};
#[cfg(feature = "debug")]
use crate::desktop_host::PreviewIpcBridge;
use crate::desktop_host::extensions::{DesktopEventProxy, DesktopWakeEvent, HostExtensionHooks};
use crate::desktop_host::{CloseAction, DesktopApp};

pub(super) type NativeIslandSyncHook =
    Box<dyn FnMut(WindowHandle, &mut DesktopApp, &mut NativeIslandManager<DesktopNativeViewHost>)>;

pub(super) struct WinitRunner<E: Send + 'static> {
    pub(super) primary_config: WindowConfig,
    pub(super) pending_root: Option<Box<dyn Component>>,
    pub(super) sync: Option<KernelSurfaceSync>,
    pub(super) proxy: DesktopEventProxy<E>,
    pub(super) hooks: HostExtensionHooks<E>,
    pub(super) native_island_sync: Option<NativeIslandSyncHook>,
    #[cfg(feature = "debug")]
    pub(super) preview_ipc: Option<PreviewIpcBridge>,
    #[cfg(feature = "a11y-accesskit")]
    pub(super) a11y_proxy: EventLoopProxy<DesktopWakeEvent<E>>,
    pub(super) table: WindowTable,
    pub(super) modifiers: KeyModifiers,
    pub(super) visual_prefs_watcher: VisualPreferencesWatcher,
    pub(super) started_at: Instant,
    pub(super) startup_error: Option<Error>,
}

impl<E: Send + 'static> WinitRunner<E> {
    pub(super) fn dispatch_primary_hook(
        &mut self,
        f: impl FnOnce(&mut HostExtensionHooks<E>, &mut DesktopApp) -> bool,
    ) {
        if let Some(primary) = self.table.primary_handle()
            && let Some(win) = self.table.get_mut_by_handle(primary)
            && f(&mut self.hooks, &mut win.app)
        {
            win.window.request_redraw();
            win.sync_a11y_if_active();
        }
    }

    fn poll_visual_preferences(&mut self) {
        if let Some(prefs) = self.visual_prefs_watcher.poll_changed() {
            self.dispatch_primary_hook(|hooks, app| {
                hooks
                    .on_visual_preferences
                    .as_mut()
                    .is_some_and(|h| h(prefs, app))
            });
        }
    }

    fn sync_control_flow(&self, event_loop: &ActiveEventLoop) {
        #[cfg_attr(not(feature = "debug"), allow(unused_mut))]
        let mut wake_at = self
            .table
            .earliest_deadline()
            .map(|deadline| self.started_at + deadline);
        #[cfg(feature = "debug")]
        if self.preview_ipc.is_some() {
            let ipc_wake = Instant::now() + Duration::from_millis(16);
            wake_at = Some(wake_at.map_or(ipc_wake, |prev| prev.min(ipc_wake)));
        }
        if let Some(target) = wake_at {
            event_loop.set_control_flow(ControlFlow::WaitUntil(target));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }

    fn handle_window_resize(
        &mut self,
        window_id: WindowId,
        physical_width: u32,
        physical_height: u32,
        scale: f32,
    ) {
        let resized = if let Some(win) = self.table.get_mut(window_id) {
            win.app
                .handle_resize(physical_width, physical_height, scale);
            let sanitized_scale = win.app.scale_factor();
            let logical = win.app.logical_size();
            win.renderer.resize(logical, sanitized_scale);
            win.update_native_islands_viewport(logical, sanitized_scale);
            Some((win.handle, logical, sanitized_scale))
        } else {
            None
        };
        if let (Some((handle, logical, sanitized_scale)), Some(hook)) =
            (resized, self.hooks.on_window_resized.as_mut())
        {
            hook(handle, logical, sanitized_scale);
        }
        if let Some(win) = self.table.get_mut(window_id) {
            win.sync_fullscreen_state();
            let _ = win.app.flush_external_updates();
            win.window.request_redraw();
            win.sync_a11y_if_active();
        }
        self.sync_window_native_islands(window_id);
    }
}

impl<E: Send + 'static> ApplicationHandler<DesktopWakeEvent<E>> for WinitRunner<E> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.table.primary_handle().is_some() {
            return;
        }
        let Some(root) = self.pending_root.take() else {
            return;
        };
        let handle = self.table.allocate_handle();

        let mut host_window = match HostWindow::create(
            event_loop,
            CreateWindowParams {
                handle,
                is_primary: true,
                config: &self.primary_config,
                root,
                sync: self.sync.clone(),
                shared_bitmaps: self.hooks.bitmap_registry.clone(),
                proxy: &self.proxy,
                #[cfg(feature = "a11y-accesskit")]
                a11y_proxy: &self.a11y_proxy,
            },
        ) {
            Ok(w) => w,
            Err(err) => {
                self.startup_error = Some(err);
                event_loop.exit();
                return;
            }
        };

        if let Some(hook) = self.hooks.on_visual_preferences.as_mut()
            && hook(self.visual_prefs_watcher.current(), &mut host_window.app)
        {
            host_window.window.request_redraw();
        }
        if let Some(hook) = self.hooks.on_window_ready.as_mut() {
            hook(&host_window.controller, self.proxy.clone());
        }

        self.table.insert(host_window);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: DesktopWakeEvent<E>) {
        self.route_user_event(event_loop, event);
        self.sync_control_flow(event_loop);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        #[cfg(feature = "a11y-accesskit")]
        if let Some(win) = self.table.get_mut(window_id)
            && let Some(adapter) = win.a11y_adapter.as_mut()
        {
            adapter.process_window_event(&win.window, &event);
        }

        match event {
            WindowEvent::CloseRequested => {
                if let Some((handle, action)) = self.resolve_close_action(window_id) {
                    match action {
                        CloseAction::Close => {
                            self.table.close_window(
                                event_loop,
                                handle,
                                self.hooks.on_window_closed.as_mut(),
                            );
                        }
                        CloseAction::Hide => {
                            if let Some(win) = self.table.get(window_id) {
                                let _ = win.controller.hide();
                            }
                        }
                        CloseAction::Ignore => {}
                    }
                }
            }
            WindowEvent::Focused(true) => self.poll_visual_preferences(),
            WindowEvent::ThemeChanged(theme) => {
                set_system_color_scheme(map_winit_theme(theme));
                self.poll_visual_preferences();
                self.table.flush_all();
            }
            WindowEvent::ModifiersChanged(mods) => {
                let mapped = map_winit_modifiers(mods.state());
                self.modifiers = KeyModifiers {
                    shift: mapped.shift,
                    ctrl: mapped.ctrl,
                    alt: mapped.alt,
                    meta: mapped.meta,
                };
            }
            WindowEvent::CursorMoved { position, .. } => {
                let elapsed = self.started_at.elapsed();
                if let Some(win) = self.table.get_mut(window_id) {
                    win.handle_cursor_moved(position.x, position.y, elapsed, self.modifiers);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if let Some(win) = self.table.get_mut(window_id) {
                    win.handle_cursor_left(self.modifiers);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let elapsed = self.started_at.elapsed();
                if let Some(win) = self.table.get_mut(window_id) {
                    win.handle_mouse_input(state, button, elapsed, self.modifiers);
                }
            }
            WindowEvent::Touch(touch) => {
                let elapsed = self.started_at.elapsed();
                if let Some(win) = self.table.get_mut(window_id) {
                    win.handle_touch(touch, elapsed, self.modifiers);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(win) = self.table.get_mut(window_id) {
                    win.handle_mouse_wheel(delta, self.modifiers);
                }
            }
            WindowEvent::PinchGesture { delta, .. } => {
                if let Some(win) = self.table.get_mut(window_id) {
                    win.handle_pinch_gesture(delta, self.modifiers);
                }
            }
            WindowEvent::RotationGesture { delta, .. } => {
                if let Some(win) = self.table.get_mut(window_id) {
                    win.handle_rotation_gesture(delta, self.modifiers);
                }
            }
            WindowEvent::Ime(ime) => {
                if let Some(win) = self.table.get_mut(window_id) {
                    win.handle_ime(ime);
                }
            }
            WindowEvent::HoveredFile(path) => {
                let drop_handle = self.table.allocate_drop_handle();
                if let Some(win) = self.table.get_mut(window_id) {
                    win.dispatch_file_drop(path, false, drop_handle);
                }
            }
            WindowEvent::DroppedFile(path) => {
                let drop_handle = self.table.allocate_drop_handle();
                if let Some(win) = self.table.get_mut(window_id) {
                    win.dispatch_file_drop(path, true, drop_handle);
                }
            }
            WindowEvent::HoveredFileCancelled => {
                if let Some(win) = self.table.get_mut(window_id) {
                    win.handle_drop_cancelled();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let Some(win) = self.table.get_mut(window_id) {
                    win.handle_keyboard(&event, self.modifiers);
                }
            }
            WindowEvent::Resized(new_size) => {
                if let Some(scale) = self
                    .table
                    .get(window_id)
                    .map(|w| w.window.scale_factor() as f32)
                {
                    self.handle_window_resize(window_id, new_size.width, new_size.height, scale);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(phys) = self.table.get(window_id).map(|w| w.window.inner_size()) {
                    self.handle_window_resize(
                        window_id,
                        phys.width,
                        phys.height,
                        scale_factor as f32,
                    );
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(win) = self.table.get_mut(window_id) {
                    win.render_if_needed();
                }
                self.sync_window_native_islands(window_id);
                #[cfg(feature = "debug")]
                self.pump_preview_ipc(event_loop);
            }
            _ => {}
        }
        self.sync_control_flow(event_loop);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(mgr) = self.hooks.global_hotkeys.as_mut() {
            for ev in mgr.poll_events() {
                self.dispatch_primary_hook(|h, app| {
                    h.on_global_hotkey.as_mut().is_some_and(|cb| cb(ev.id, app))
                });
            }
        }
        let elapsed = self.started_at.elapsed();
        for win in self.table.values_mut() {
            win.advance_time_and_redraw(elapsed);
        }
        #[cfg(feature = "debug")]
        self.pump_preview_ipc(event_loop);
        self.sync_control_flow(event_loop);
    }
}
