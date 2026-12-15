//! 桌面 GPU 宿主（`WinitHost`）与离线可测的按需重绘协调器（`DesktopApp`）。
//!
//! 遵守 ADR-0010：由平台宿主管理 `winit 0.30` 窗口与 `Surface`，`GpuRenderer` 仅负责消费 `RenderScene` 提交绘制。

mod winit_host;

use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::Component;
use ironside_core::geometry::{Point, Size};
use ironside_core::scene::RenderScene;
use ironside_core::types::WidgetId;
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::{
    ChangeSubscription, Event, Key, Modifiers as KeyModifiers, PointerButton, PointerEvent,
    Runtime, WidgetChanges,
};
use ironside_render_gpu::CosmicTextMeasurer;
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{Key as WinitKey, NamedKey};

pub use winit_host::{DesktopWakeEvent, WinitHost};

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

    /// 刷新由外部异步变更（如后台 AI Agent 更新 `AgentKernel` 快照信号）触发的重绘。
    pub fn flush_external_updates(&mut self) -> bool {
        self.flush_changes()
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

    pub fn needs_redraw(&self) -> bool {
        self.needs_redraw
    }

    pub fn logical_size(&self) -> Size<f32> {
        self.logical_size
    }

    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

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

pub(super) fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}
