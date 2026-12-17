//! Browser GPU host (`WebHost`) symmetric with `WinitHost` (ADR-0018 §§0, 4, 5).
//!
//! Runs strictly on `wasm32-unknown-unknown`: uses `winit::platform::web::EventLoopExtWebSys::spawn_app`,
//! awaits async GPU initialization via `wasm_bindgen_futures::spawn_local`, drives the Sans-I/O
//! clock via `performance.now()`, and returns explicit errors for desktop-only features.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_core::types::Error;
use ironside_engine::runtime::{
    Modifiers as KeyModifiers, PointerButton, PointerEventKind, PointerType, ScrollDelta,
};
use ironside_platform::web::{
    WebClipboard, WebUnsupportedCapability, ensure_canvas, performance_now, unsupported_error,
};
use ironside_platform::{
    TaskbarProgressState, WebWindowController, WindowConfig, WindowControlError, WindowController,
    map_winit_modifiers, map_winit_mouse_button,
};
use ironside_render_gpu::GpuRenderer;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::platform::web::{EventLoopExtWebSys, WindowAttributesExtWebSys};
use winit::window::{Window, WindowId};

use super::{DesktopApp, map_winit_key_event, sanitize_scale};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebWakeEvent {
    GpuReady,
    UiTasksPending,
}

/// Browser `<canvas>` GPU host (ADR-0018).
pub struct WebHost;

impl WebHost {
    /// Spawns the non-blocking browser event loop and asynchronously initializes `GpuRenderer`
    /// before mounting `root`.
    pub fn run<C: Component + 'static>(
        canvas_id: impl Into<String>,
        config: WindowConfig,
        root: C,
    ) -> Result<(), Error> {
        let event_loop = EventLoop::<WebWakeEvent>::with_user_event()
            .build()
            .map_err(|err| {
                Error::PlatformError(format!("failed to create web event loop: {err}"))
            })?;
        event_loop.set_control_flow(ControlFlow::Wait);
        let proxy = event_loop.create_proxy();

        let runner = WebRunner {
            canvas_id: canvas_id.into(),
            config,
            proxy,
            pending_root: Some(Box::new(root)),
            pending_gpu: Rc::new(RefCell::new(None)),
            window: None,
            renderer: None,
            app: None,
            cursor_pos: (0.0, 0.0),
            modifiers: KeyModifiers::default(),
        };
        event_loop.spawn_app(runner);
        Ok(())
    }

    pub fn open_window() -> Result<(), Error> {
        Err(unsupported_error(WebUnsupportedCapability::MultiWindow))
    }

    pub fn hide_window() -> Result<(), Error> {
        Err(unsupported_error(WebUnsupportedCapability::WindowHide))
    }

    pub fn attach_native_island() -> Result<(), Error> {
        Err(unsupported_error(
            WebUnsupportedCapability::NativeViewIsland,
        ))
    }

    pub fn set_tray_icon() -> Result<(), Error> {
        Err(unsupported_error(WebUnsupportedCapability::SystemTray))
    }

    pub fn set_native_menu() -> Result<(), Error> {
        Err(unsupported_error(WebUnsupportedCapability::NativeMenu))
    }

    pub fn window_controller() -> WebWindowController {
        WebWindowController
    }

    pub fn set_taskbar_progress(state: TaskbarProgressState) -> Result<(), WindowControlError> {
        WebWindowController.set_taskbar_progress(state)
    }

    pub fn raw_window_handle()
    -> Result<ironside_platform::raw_window_handle::RawWindowHandle, WindowControlError> {
        WebWindowController.raw_window_handle()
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

struct WebRunner {
    canvas_id: String,
    config: WindowConfig,
    proxy: EventLoopProxy<WebWakeEvent>,
    pending_root: Option<Box<dyn Component>>,
    pending_gpu: Rc<RefCell<Option<Result<GpuRenderer, Error>>>>,
    window: Option<Arc<Window>>,
    renderer: Option<GpuRenderer>,
    app: Option<DesktopApp>,
    cursor_pos: (f64, f64),
    modifiers: KeyModifiers,
}

impl ApplicationHandler<WebWakeEvent> for WebRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let Ok(canvas) = ensure_canvas(&self.canvas_id) else {
            return;
        };
        let attrs = Window::default_attributes()
            .with_title(self.config.title.clone())
            .with_canvas(Some(canvas));
        let Ok(window) = event_loop.create_window(attrs) else {
            return;
        };
        let window = Arc::new(window);
        let scale = sanitize_scale(window.scale_factor() as f32);
        let phys = window.inner_size();
        let logical = Size::new(
            (phys.width.max(1) as f32) / scale,
            (phys.height.max(1) as f32) / scale,
        );

        let init_win = Arc::clone(&window);
        let proxy = self.proxy.clone();
        let pending_gpu = Rc::clone(&self.pending_gpu);
        wasm_bindgen_futures::spawn_local(async move {
            let res = GpuRenderer::new_with_surface_async(init_win, logical, scale).await;
            *pending_gpu.borrow_mut() = Some(res);
            let _ = proxy.send_event(WebWakeEvent::GpuReady);
        });

        self.window = Some(window);
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: WebWakeEvent) {
        match event {
            WebWakeEvent::GpuReady => {
                let Some(Ok(renderer)) = self.pending_gpu.borrow_mut().take() else {
                    return;
                };
                self.renderer = Some(renderer);
                if let (Some(root), Some(window)) = (self.pending_root.take(), self.window.as_ref())
                {
                    let scale = sanitize_scale(window.scale_factor() as f32);
                    let phys = window.inner_size();
                    let logical = Size::new(
                        (phys.width.max(1) as f32) / scale,
                        (phys.height.max(1) as f32) / scale,
                    );
                    let mut app = DesktopApp::new(BoxedRoot(root), logical, scale);
                    app.runtime_mut().set_clipboard(Arc::new(WebClipboard));
                    let wake_proxy = Mutex::new(self.proxy.clone());
                    app.ui_proxy().set_wakeup(move || {
                        if let Ok(p) = wake_proxy.lock() {
                            let _ = p.send_event(WebWakeEvent::UiTasksPending);
                        }
                    });
                    app.focus_next();
                    self.app = Some(app);
                    window.request_redraw();
                }
            }
            WebWakeEvent::UiTasksPending => {
                if let (Some(app), Some(window)) = (self.app.as_mut(), self.window.as_ref())
                    && app.drain_ui_tasks()
                {
                    window.request_redraw();
                }
            }
        }
    }

    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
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
                    let _ = app.advance_time(performance_now());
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
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let (Some(btn), Some(app), Some(window)) = (
                    map_winit_mouse_button(button),
                    self.app.as_mut(),
                    self.window.as_ref(),
                ) {
                    let _ = app.advance_time(performance_now());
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
            WindowEvent::KeyboardInput { event, .. } => {
                if let (Some(key), Some(app), Some(window)) = (
                    map_winit_key_event(&event),
                    self.app.as_mut(),
                    self.window.as_ref(),
                ) && app.handle_keyboard(key, self.modifiers)
                {
                    window.request_redraw();
                }
            }
            WindowEvent::Resized(new_size) => {
                if let (Some(app), Some(renderer), Some(window)) = (
                    self.app.as_mut(),
                    self.renderer.as_mut(),
                    self.window.as_ref(),
                ) {
                    let scale = sanitize_scale(window.scale_factor() as f32);
                    app.handle_resize(new_size.width, new_size.height, scale);
                    renderer.resize(app.logical_size(), scale);
                    window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(app), Some(renderer)) = (self.app.as_mut(), self.renderer.as_mut())
                    && let Some(scene) = app.take_scene_if_needed()
                {
                    let _ = renderer.render_to_surface(&scene);
                }
            }
            _ => {}
        }
    }
}
