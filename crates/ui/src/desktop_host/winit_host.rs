use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_core::types::Error;
use ironside_engine::runtime::{
    DropPayload, DroppedFile, ExternalDropKind, ImeEventKind, Modifiers as KeyModifiers,
    PointerButton, PointerEventKind, PointerType, ScrollDelta,
};
use ironside_kernel::KernelSubscription;
#[cfg(feature = "a11y-accesskit")]
use ironside_platform::{AccessKitAdapterEvent, WinitAccessKitAdapter, from_accesskit_action};
use ironside_platform::{
    WindowConfig, WinitWindowController, map_winit_modifiers, map_winit_mouse_button,
};
use ironside_render_gpu::GpuRenderer;
use ironside_widget::semantic_surface::KernelSurfaceSync;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, Ime, MouseScrollDelta, WindowEvent};
#[cfg(feature = "a11y-accesskit")]
use winit::event_loop::EventLoopProxy;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use super::extensions::{DesktopEventProxy, DesktopWakeEvent, HostExtensionHooks, map_cursor_icon};
use super::{DesktopApp, map_winit_key_event, sanitize_scale};

pub struct WinitHost;

impl WinitHost {
    pub fn run<C: Component>(config: WindowConfig, root: C) -> std::result::Result<(), Error> {
        Self::run_with_extensions::<C, ()>(config, root, None, HostExtensionHooks::default())
    }

    /// Runs the desktop GPU window with `EventLoopProxy` wakeups bound to external `AgentKernel`
    /// updates and (when compiled with `a11y-accesskit`) native OS accessibility.
    pub fn run_with_kernel_sync<C: Component>(
        config: WindowConfig,
        root: C,
        sync: KernelSurfaceSync,
    ) -> std::result::Result<(), Error> {
        Self::run_with_extensions::<C, ()>(config, root, Some(sync), HostExtensionHooks::default())
    }

    /// Runs the desktop GPU window with custom event injection, raw window handles, and window
    /// control hooks (issue 27).
    pub fn run_with_extensions<C: Component, E: Send + 'static>(
        config: WindowConfig,
        root: C,
        sync: Option<KernelSurfaceSync>,
        hooks: HostExtensionHooks<E>,
    ) -> std::result::Result<(), Error> {
        let event_loop = EventLoop::<DesktopWakeEvent<E>>::with_user_event()
            .build()
            .map_err(|err| Error::PlatformError(format!("failed to create event loop: {err}")))?;
        event_loop.set_control_flow(ControlFlow::Wait);

        let raw_proxy = event_loop.create_proxy();
        let proxy = DesktopEventProxy {
            proxy: raw_proxy.clone(),
        };
        #[cfg(feature = "a11y-accesskit")]
        let a11y_proxy = raw_proxy;

        let _kernel_sub: Option<KernelSubscription> = sync.as_ref().map(|handle| {
            let wake = proxy.clone();
            handle.bind_wakeup(move |_change| {
                let _ = wake.wake_kernel();
            })
        });

        let mut runner = WinitRunner {
            config,
            pending_root: Some(Box::new(root)),
            sync,
            proxy,
            hooks,
            #[cfg(feature = "a11y-accesskit")]
            a11y_proxy,
            #[cfg(feature = "a11y-accesskit")]
            a11y_adapter: None,
            window: None,
            controller: None,
            renderer: None,
            app: None,
            cursor_pos: (0.0, 0.0),
            modifiers: KeyModifiers::default(),
            started_at: Instant::now(),
            next_drop_handle: 1,
            startup_error: None,
        };

        event_loop
            .run_app(&mut runner)
            .map_err(|err| Error::PlatformError(format!("event loop error: {err}")))?;

        if let Some(err) = runner.startup_error {
            return Err(err);
        }
        Ok(())
    }
}

struct WinitRunner<E: Send + 'static> {
    config: WindowConfig,
    pending_root: Option<Box<dyn Component>>,
    sync: Option<KernelSurfaceSync>,
    proxy: DesktopEventProxy<E>,
    hooks: HostExtensionHooks<E>,
    #[cfg(feature = "a11y-accesskit")]
    a11y_proxy: EventLoopProxy<DesktopWakeEvent<E>>,
    #[cfg(feature = "a11y-accesskit")]
    a11y_adapter: Option<WinitAccessKitAdapter>,
    window: Option<Arc<Window>>,
    controller: Option<WinitWindowController>,
    renderer: Option<GpuRenderer>,
    app: Option<DesktopApp>,
    cursor_pos: (f64, f64),
    modifiers: KeyModifiers,
    started_at: Instant,
    next_drop_handle: u64,
    startup_error: Option<Error>,
}

impl<E: Send + 'static> WinitRunner<E> {
    fn sync_ime(&self) {
        let (Some(app), Some(window)) = (self.app.as_ref(), self.window.as_ref()) else {
            return;
        };
        if let Some(rect) = app.ime_cursor_area() {
            window.set_ime_allowed(true);
            window.set_ime_cursor_area(
                LogicalPosition::new(rect.x, rect.y),
                LogicalSize::new(rect.width.max(1.0), rect.height.max(1.0)),
            );
        } else {
            window.set_ime_allowed(false);
        }
    }

    fn sync_control_flow(&self, event_loop: &ActiveEventLoop) {
        if let Some(deadline) = self.app.as_ref().and_then(DesktopApp::next_deadline) {
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.started_at + deadline));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }

    fn sync_a11y_if_active(&mut self) {
        #[cfg(feature = "a11y-accesskit")]
        if let (Some(adapter), Some(app)) = (self.a11y_adapter.as_mut(), self.app.as_mut()) {
            adapter.update_if_active(|| app.take_a11y_update(false));
        }
    }

    fn dispatch_file_drop(&mut self, path: PathBuf, is_drop: bool) {
        let handle = self.next_drop_handle;
        self.next_drop_handle += 1;
        let (Some(app), Some(window)) = (self.app.as_mut(), self.window.as_ref()) else {
            return;
        };
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let pos = (
            self.cursor_pos.0 as f32 / app.scale_factor(),
            self.cursor_pos.1 as f32 / app.scale_factor(),
        );
        let payload = DropPayload::Files(vec![DroppedFile {
            name,
            path: Some(path),
            size: None,
            handle,
        }]);
        let kind = if is_drop {
            ExternalDropKind::Drop {
                payload,
                position: pos,
            }
        } else {
            ExternalDropKind::Hover {
                payload,
                position: pos,
            }
        };
        if app.handle_external_drop(self.cursor_pos.0, self.cursor_pos.1, kind) {
            window.request_redraw();
        }
    }
}

struct BoxedRoot(Box<dyn Component>);

impl Component for BoxedRoot {
    fn build(
        &self,
        ctx: &mut ironside_core::component::BuildContext,
    ) -> ironside_core::component::WidgetNode {
        self.0.build(ctx)
    }

    fn on_mount(&mut self) {
        self.0.on_mount();
    }

    fn on_unmount(&mut self) {
        self.0.on_unmount();
    }
}

impl<E: Send + 'static> ApplicationHandler<DesktopWakeEvent<E>> for WinitRunner<E> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        #[allow(unused_mut)]
        let mut attrs = Window::default_attributes()
            .with_title(self.config.title.clone())
            .with_inner_size(LogicalSize::new(
                f64::from(self.config.width),
                f64::from(self.config.height),
            ))
            .with_resizable(self.config.resizable);
        #[cfg(feature = "a11y-accesskit")]
        {
            attrs = attrs.with_visible(false);
        }

        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                self.startup_error = Some(Error::PlatformError(format!(
                    "failed to create window: {err}"
                )));
                event_loop.exit();
                return;
            }
        };

        let scale = window.scale_factor() as f32;
        let phys = window.inner_size();
        let logical = Size::new(
            (phys.width as f32) / sanitize_scale(scale),
            (phys.height as f32) / sanitize_scale(scale),
        );

        let renderer = match GpuRenderer::new_with_surface(Arc::clone(&window), logical, scale) {
            Ok(r) => r,
            Err(err) => {
                self.startup_error = Some(err);
                event_loop.exit();
                return;
            }
        };

        if let Some(root) = self.pending_root.take() {
            let mut app = match self.sync.clone() {
                Some(sync) => DesktopApp::with_kernel_sync(BoxedRoot(root), sync, logical, scale),
                None => DesktopApp::new(BoxedRoot(root), logical, scale),
            };
            let wake = self.proxy.clone();
            app.ui_proxy().set_wakeup(move || {
                let _ = wake.wake_ui_tasks();
            });
            app.focus_next();
            self.app = Some(app);
        }

        #[cfg(feature = "a11y-accesskit")]
        {
            self.a11y_adapter = Some(WinitAccessKitAdapter::new(
                event_loop,
                &window,
                self.a11y_proxy.clone(),
            ));
            window.set_visible(true);
        }

        let controller = WinitWindowController::new(Arc::clone(&window));
        if let Some(hook) = self.hooks.on_window_ready.as_mut() {
            hook(&controller, self.proxy.clone());
        }
        window.request_redraw();
        self.renderer = Some(renderer);
        self.controller = Some(controller);
        self.window = Some(window);
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: DesktopWakeEvent<E>) {
        match event {
            DesktopWakeEvent::KernelChanged => {
                let mut changed = false;
                if let (Some(sync), Some(app), Some(window)) =
                    (self.sync.as_ref(), self.app.as_mut(), self.window.as_ref())
                    && sync.sync_if_dirty()
                {
                    changed = true;
                    if app.flush_external_updates() {
                        window.request_redraw();
                    }
                }
                if changed {
                    self.sync_a11y_if_active();
                }
            }
            DesktopWakeEvent::UiTasksPending => {
                if let (Some(app), Some(window)) = (self.app.as_mut(), self.window.as_ref())
                    && app.drain_ui_tasks()
                {
                    window.request_redraw();
                }
            }
            DesktopWakeEvent::Custom(custom) => {
                if let (Some(hook), Some(controller), Some(app), Some(window)) = (
                    self.hooks.on_custom_event.as_mut(),
                    self.controller.as_ref(),
                    self.app.as_mut(),
                    self.window.as_ref(),
                ) && hook(custom, controller, app)
                {
                    window.request_redraw();
                }
            }
            #[cfg(feature = "a11y-accesskit")]
            DesktopWakeEvent::AccessKit(ak_event) => {
                let Some(adapter) = self.a11y_adapter.as_mut() else {
                    return;
                };
                match adapter.handle_accesskit_event(ak_event) {
                    AccessKitAdapterEvent::Activated => {
                        if let Some(app) = self.app.as_mut() {
                            adapter.update_if_active(|| app.take_a11y_update(true));
                        }
                    }
                    AccessKitAdapterEvent::Deactivated => {
                        if let Some(app) = self.app.as_mut() {
                            app.reset_a11y_baseline();
                        }
                    }
                    AccessKitAdapterEvent::Action(req) => {
                        if let Some(app) = self.app.as_mut() {
                            let tree = app.current_a11y_tree().cloned().or_else(|| app.a11y_tree());
                            if let Some(tree) = tree
                                && let Some(dto) = from_accesskit_action(&req, &tree)
                            {
                                let _ = app.dispatch_a11y_action(dto);
                                if app.needs_redraw()
                                    && let Some(window) = self.window.as_ref()
                                {
                                    window.request_redraw();
                                }
                                adapter.update_if_active(|| app.take_a11y_update(false));
                            }
                        }
                    }
                }
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        #[cfg(feature = "a11y-accesskit")]
        if let (Some(adapter), Some(window)) = (self.a11y_adapter.as_mut(), self.window.as_ref()) {
            adapter.process_window_event(window, &event);
        }

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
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
                self.cursor_pos = (position.x, position.y);
                if let (Some(app), Some(window)) = (self.app.as_mut(), self.window.as_ref()) {
                    let _ = app.advance_time(self.started_at.elapsed());
                    if app.handle_physical_pointer(
                        PointerEventKind::Move,
                        position.x,
                        position.y,
                        PointerButton::Left,
                        PointerType::Mouse,
                        self.modifiers,
                    ) {
                        window.request_redraw();
                    }
                    window.set_cursor(map_cursor_icon(app.cursor_shape()));
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if let (Some(app), Some(window)) = (self.app.as_mut(), self.window.as_ref())
                    && app.handle_physical_pointer(
                        PointerEventKind::Leave,
                        self.cursor_pos.0,
                        self.cursor_pos.1,
                        PointerButton::Left,
                        PointerType::Mouse,
                        self.modifiers,
                    )
                {
                    window.request_redraw();
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let mut updated = false;
                if let (Some(btn), Some(app), Some(window)) = (
                    map_winit_mouse_button(button),
                    self.app.as_mut(),
                    self.window.as_ref(),
                ) {
                    let _ = app.advance_time(self.started_at.elapsed());
                    let rt_btn = match btn {
                        ironside_platform::PointerButton::Left => PointerButton::Left,
                        ironside_platform::PointerButton::Middle => PointerButton::Middle,
                        ironside_platform::PointerButton::Right => PointerButton::Right,
                    };
                    let kind = match state {
                        ElementState::Pressed => PointerEventKind::Down,
                        ElementState::Released => PointerEventKind::Up,
                    };
                    if app.handle_physical_pointer(
                        kind,
                        self.cursor_pos.0,
                        self.cursor_pos.1,
                        rt_btn,
                        PointerType::Mouse,
                        self.modifiers,
                    ) {
                        window.request_redraw();
                    }
                    self.sync_ime();
                    updated = true;
                }
                if updated {
                    self.sync_a11y_if_active();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let (Some(app), Some(window)) = (self.app.as_mut(), self.window.as_ref()) {
                    let mapped = match delta {
                        MouseScrollDelta::LineDelta(x, y) => ScrollDelta::Lines(x, y),
                        MouseScrollDelta::PixelDelta(pos) => {
                            let scale = app.scale_factor();
                            ScrollDelta::Pixels(pos.x as f32 / scale, pos.y as f32 / scale)
                        }
                    };
                    if app.handle_physical_wheel(
                        self.cursor_pos.0,
                        self.cursor_pos.1,
                        mapped,
                        self.modifiers,
                    ) {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::Ime(ime) => {
                if let (Some(app), Some(window)) = (self.app.as_mut(), self.window.as_ref()) {
                    let kind = match ime {
                        Ime::Enabled => ImeEventKind::Enabled,
                        Ime::Preedit(text, cursor) => ImeEventKind::Preedit { text, cursor },
                        Ime::Commit(text) => ImeEventKind::Commit(text),
                        Ime::Disabled => ImeEventKind::Disabled,
                    };
                    if app.handle_ime(kind) {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::HoveredFile(path) => self.dispatch_file_drop(path, false),
            WindowEvent::DroppedFile(path) => self.dispatch_file_drop(path, true),
            WindowEvent::HoveredFileCancelled => {
                if let (Some(app), Some(window)) = (self.app.as_mut(), self.window.as_ref())
                    && app.handle_external_drop(
                        self.cursor_pos.0,
                        self.cursor_pos.1,
                        ExternalDropKind::Cancel,
                    )
                {
                    window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let mut updated = false;
                if let (Some(key), Some(app), Some(window)) = (
                    map_winit_key_event(&event),
                    self.app.as_mut(),
                    self.window.as_ref(),
                ) {
                    if app.handle_keyboard(key, self.modifiers) {
                        window.request_redraw();
                    }
                    self.sync_ime();
                    updated = true;
                }
                if updated {
                    self.sync_a11y_if_active();
                }
            }
            WindowEvent::Resized(new_size) => {
                if let (Some(app), Some(renderer), Some(window)) = (
                    self.app.as_mut(),
                    self.renderer.as_mut(),
                    self.window.as_ref(),
                ) {
                    let scale = window.scale_factor() as f32;
                    app.handle_resize(new_size.width, new_size.height, scale);
                    renderer.resize(app.logical_size(), scale);
                    window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let (Some(app), Some(renderer), Some(window)) = (
                    self.app.as_mut(),
                    self.renderer.as_mut(),
                    self.window.as_ref(),
                ) {
                    let phys = window.inner_size();
                    let scale = scale_factor as f32;
                    app.handle_resize(phys.width, phys.height, scale);
                    renderer.resize(app.logical_size(), scale);
                    window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(app), Some(renderer)) = (self.app.as_mut(), self.renderer.as_mut()) {
                    if renderer.surface_lifecycle().needs_full_redraw() {
                        app.request_redraw();
                    }
                    if let Some(scene) = app.take_scene_if_needed() {
                        let _ = renderer.render_to_surface(&scene);
                    }
                }
                self.sync_a11y_if_active();
            }
            _ => {}
        }
        self.sync_control_flow(event_loop);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let (Some(app), Some(window)) = (self.app.as_mut(), self.window.as_ref())
            && app.advance_time(self.started_at.elapsed())
        {
            window.request_redraw();
        }
        self.sync_control_flow(event_loop);
    }
}
