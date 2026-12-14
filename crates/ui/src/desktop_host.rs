//! 桌面 GPU 宿主（`WinitHost`）与离线可测的按需重绘协调器（`DesktopApp`）。
//!
//! 遵守 ADR-0010：由平台宿主管理 `winit 0.30` 窗口与 `Surface`，`GpuRenderer` 仅负责消费 `RenderScene` 提交绘制。

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use ironside_core::component::Component;
use ironside_core::geometry::{Point, Size};
use ironside_core::scene::RenderScene;
use ironside_core::types::{Error, WidgetId};
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::{
    ChangeSubscription, Event, Key, Modifiers as KeyModifiers, PointerButton, PointerEvent,
    Runtime, WidgetChanges,
};
use ironside_platform::{WindowConfig, map_winit_modifiers, map_winit_mouse_button};
use ironside_render_gpu::{CosmicTextMeasurer, GpuRenderer};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WinitKey, NamedKey};
use winit::window::{Window, WindowId};

/// 零窗口依赖的桌面端按需重绘应用协调器。
///
/// 串联 `Runtime`、`LayoutTree(CosmicTextMeasurer)` 与 `SceneBuilder`，
/// 负责物理像素到逻辑像素的 `scale_factor` 换算、坐标 `Hit Test` 派发与按需重绘标记。
pub struct DesktopApp {
    runtime: Runtime,
    layout: LayoutTree,
    measurer: CosmicTextMeasurer,
    pending_changes: Rc<RefCell<WidgetChanges>>,
    _change_sub: ChangeSubscription,
    logical_size: Size<f32>,
    scale_factor: f32,
    needs_redraw: bool,
}

impl DesktopApp {
    /// 挂载根组件并计算首帧布局（标记首帧需要重绘）。
    pub fn new<C: Component>(root: C, logical_size: Size<f32>, scale_factor: f32) -> Self {
        let mut runtime = Runtime::new();
        let pending_changes = Rc::new(RefCell::new(WidgetChanges::default()));
        let sink = Rc::clone(&pending_changes);
        let _change_sub = runtime.subscribe_changes(move |changes| {
            sink.borrow_mut().merge(
                changes.added.iter().copied(),
                changes.removed.iter().copied(),
                changes.rebuilt.iter().copied(),
            );
        });

        runtime.mount(root);

        let scale = sanitize_scale(scale_factor);
        let measurer = CosmicTextMeasurer::new();
        let mut layout = LayoutTree::new();
        if let Some(tree) = runtime.widget_tree() {
            layout.sync_widget_tree(tree);
            layout.compute(logical_size, &measurer);
        }

        Self {
            runtime,
            layout,
            measurer,
            pending_changes,
            _change_sub,
            logical_size,
            scale_factor: scale,
            needs_redraw: true,
        }
    }

    /// 移动焦点至下一个可聚焦节点并在产生状态变更时标记重绘。
    pub fn focus_next(&mut self) -> Option<WidgetId> {
        let next = self.runtime.focus_next();
        self.flush_changes();
        next
    }

    /// 处理物理像素坐标的鼠标点击：换算逻辑坐标 → `Hit Test` → 切焦点 → 派发 `PointerEvent` → 按需标脏。
    pub fn handle_physical_click(
        &mut self,
        physical_x: f64,
        physical_y: f64,
        button: PointerButton,
    ) -> bool {
        let logical = Point::new(
            (physical_x as f32) / self.scale_factor,
            (physical_y as f32) / self.scale_factor,
        );
        let hit = self
            .runtime
            .widget_tree()
            .and_then(|tree| self.layout.hit_test(tree, logical));

        match hit {
            Some(hit_id) => {
                let focus_target = self.runtime.nearest_focusable(hit_id);
                let _ = self.runtime.set_focus(focus_target);
                let _ = self.runtime.dispatch_event(Event::Pointer(PointerEvent {
                    widget_id: hit_id,
                    position: (logical.x, logical.y),
                    button,
                }));
            }
            None => {
                let _ = self.runtime.set_focus(None);
            }
        }
        self.flush_changes()
    }

    /// 处理键盘按键按下事件并按需标记重绘。
    pub fn handle_keyboard(&mut self, key: Key, modifiers: KeyModifiers) -> bool {
        let _ = self.runtime.dispatch_keyboard(key, modifiers);
        self.flush_changes()
    }

    /// 处理窗口物理尺寸或高分屏倍率变化，重算布局并标记重绘。
    pub fn handle_resize(
        &mut self,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> bool {
        let scale = sanitize_scale(scale_factor);
        self.scale_factor = scale;
        self.logical_size = Size::new(
            (physical_width as f32) / scale,
            (physical_height as f32) / scale,
        );
        self.runtime.update();
        let changes = std::mem::take(&mut *self.pending_changes.borrow_mut());
        if let Some(tree) = self.runtime.widget_tree() {
            if !changes.is_empty() {
                self.layout.sync_changes(tree, &changes);
            }
            if self.logical_size.width > 0.0 && self.logical_size.height > 0.0 {
                self.layout.compute(self.logical_size, &self.measurer);
            }
        }
        self.needs_redraw = true;
        true
    }

    /// 显式标记需要全量重绘（例如 Surface Lost 恢复后）。
    pub fn request_redraw(&mut self) {
        self.needs_redraw = true;
    }

    /// 按需构建 `RenderScene`：无待重绘变化时返回 `None`，避免空转重绘。
    pub fn take_scene_if_needed(&mut self) -> Option<RenderScene> {
        if !self.needs_redraw {
            return None;
        }
        self.needs_redraw = false;
        let tree = self.runtime.widget_tree()?;
        Some(SceneBuilder::build(tree, &self.layout))
    }

    /// 是否待重绘。
    pub fn needs_redraw(&self) -> bool {
        self.needs_redraw
    }

    /// 当前逻辑视口尺寸。
    pub fn logical_size(&self) -> Size<f32> {
        self.logical_size
    }

    /// 当前高分屏倍率。
    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    /// 只读访问底层 `Runtime`。
    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    /// 只读访问底层 `LayoutTree`。
    pub fn layout(&self) -> &LayoutTree {
        &self.layout
    }

    fn flush_changes(&mut self) -> bool {
        self.runtime.update();
        let changes = std::mem::take(&mut *self.pending_changes.borrow_mut());
        if changes.is_empty() {
            return false;
        }
        if let Some(tree) = self.runtime.widget_tree() {
            self.layout.sync_changes(tree, &changes);
            self.layout.compute(self.logical_size, &self.measurer);
        }
        self.needs_redraw = true;
        true
    }
}

/// 将 `winit 0.30` 按键事件映射为 `ironside_engine::runtime::Key`。
pub fn map_winit_key_event(event: &KeyEvent) -> Option<Key> {
    if event.state != ElementState::Pressed {
        return None;
    }
    match &event.logical_key {
        WinitKey::Named(NamedKey::Enter) => Some(Key::Enter),
        WinitKey::Named(NamedKey::Escape) => Some(Key::Escape),
        WinitKey::Named(NamedKey::Backspace) => Some(Key::Backspace),
        WinitKey::Named(NamedKey::Tab) => Some(Key::Tab),
        WinitKey::Named(NamedKey::ArrowUp) => Some(Key::ArrowUp),
        WinitKey::Named(NamedKey::ArrowDown) => Some(Key::ArrowDown),
        WinitKey::Named(NamedKey::ArrowLeft) => Some(Key::ArrowLeft),
        WinitKey::Named(NamedKey::ArrowRight) => Some(Key::ArrowRight),
        WinitKey::Character(text) => {
            let s = text.as_str();
            if s.is_empty() || s.chars().all(char::is_control) {
                None
            } else {
                Some(Key::Character(s.to_string()))
            }
        }
        _ => None,
    }
}

/// 基于 `winit 0.30` 的桌面窗口宿主（macOS / Linux / Windows）。
pub struct WinitHost;

impl WinitHost {
    /// 启动桌面 GPU 窗口并按需驱动指定根 `Component`。
    pub fn run<C: Component>(config: WindowConfig, root: C) -> std::result::Result<(), Error> {
        let event_loop = EventLoop::new()
            .map_err(|err| Error::PlatformError(format!("failed to create event loop: {err}")))?;
        event_loop.set_control_flow(ControlFlow::Wait);

        let mut runner = WinitRunner {
            config,
            pending_root: Some(Box::new(root)),
            window: None,
            renderer: None,
            app: None,
            cursor_pos: (0.0, 0.0),
            modifiers: KeyModifiers::default(),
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

struct WinitRunner {
    config: WindowConfig,
    pending_root: Option<Box<dyn Component>>,
    window: Option<Arc<Window>>,
    renderer: Option<GpuRenderer>,
    app: Option<DesktopApp>,
    cursor_pos: (f64, f64),
    modifiers: KeyModifiers,
    startup_error: Option<Error>,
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

impl ApplicationHandler for WinitRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(self.config.title.clone())
            .with_inner_size(LogicalSize::new(
                f64::from(self.config.width),
                f64::from(self.config.height),
            ))
            .with_resizable(self.config.resizable);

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
            let mut app = DesktopApp::new(BoxedRoot(root), logical, scale);
            app.focus_next();
            self.app = Some(app);
        }
        window.request_redraw();
        self.renderer = Some(renderer);
        self.window = Some(window);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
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
                self.cursor_pos = (position.x, position.y);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                if let (Some(btn), Some(app), Some(window)) = (
                    map_winit_mouse_button(button),
                    self.app.as_mut(),
                    self.window.as_ref(),
                ) {
                    let rt_btn = match btn {
                        ironside_platform::PointerButton::Left => PointerButton::Left,
                        ironside_platform::PointerButton::Middle => PointerButton::Middle,
                        ironside_platform::PointerButton::Right => PointerButton::Right,
                    };
                    if app.handle_physical_click(self.cursor_pos.0, self.cursor_pos.1, rt_btn) {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let (Some(key), Some(app), Some(window)) = (
                    map_winit_key_event(&event),
                    self.app.as_mut(),
                    self.window.as_ref(),
                ) {
                    if app.handle_keyboard(key, self.modifiers) {
                        window.request_redraw();
                    }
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
            }
            _ => {}
        }
    }
}

fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}
