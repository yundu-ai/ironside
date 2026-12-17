//! Desktop GPU host (`WinitHost`) and windowless on-demand redraw coordinator (`DesktopApp`).
//!
//! Per ADR-0010, the host owns the `winit` window and surface while `GpuRenderer` only consumes
//! `RenderScene`.

#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(not(target_arch = "wasm32"))]
pub use winit_host::{DesktopWakeEvent, WinitHost};

/// Windowless on-demand redraw coordinator bridging `Runtime`, `LayoutTree`, and `SceneBuilder`.
///
/// Handles physical-to-logical coordinate scaling, hit testing, and dirty-redraw tracking.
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
    /// Mounts `root`, computes the initial layout, and marks the first frame for redraw.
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

    pub fn focus_next(&mut self) -> Option<WidgetId> {
        let next = self.runtime.focus_next();
        self.flush_changes();
        next
    }

    /// Flushes runtime changes triggered outside input handlers (such as background `AgentKernel`
    /// updates).
    pub fn flush_external_updates(&mut self) -> bool {
        self.flush_changes()
    }

    /// Dispatches a pointer click at physical pixel coordinates and returns whether a redraw is
    /// needed.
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
                let _ = self
                    .runtime
                    .dispatch_event(Event::Pointer(PointerEvent::down(
                        hit_id,
                        (logical.x, logical.y),
                        button,
                    )));
            }
            None => {
                let _ = self.runtime.set_focus(None);
            }
        }
        self.flush_changes()
    }

    pub fn handle_keyboard(&mut self, key: Key, modifiers: KeyModifiers) -> bool {
        let _ = self.runtime.dispatch_keyboard(key, modifiers);
        self.flush_changes()
    }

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

    pub fn request_redraw(&mut self) {
        self.needs_redraw = true;
    }

    /// Builds a `RenderScene` and clears the redraw flag, returning `None` when no redraw is
    /// pending.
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

    /// Clears the runtime's currently focused widget (if any) and flushes resulting updates.
    pub fn clear_focus(&mut self) -> bool {
        if self.runtime.focused_widget().is_none() {
            return false;
        }
        let _ = self.runtime.set_focus(None);
        self.flush_changes()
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

/// Maps pressed `winit` key events to engine [`Key`] values, ignoring releases and control-only
/// text.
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
