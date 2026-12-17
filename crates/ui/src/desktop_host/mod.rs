//! Desktop GPU host (`WinitHost`) and windowless on-demand redraw coordinator (`DesktopApp`).
//!
//! Per ADR-0010, the host owns the `winit` window and surface while `GpuRenderer` only consumes
//! `RenderScene`.

mod a11y;
#[cfg(not(target_arch = "wasm32"))]
mod extensions;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod web_host;
pub mod window_registry;
#[cfg(not(target_arch = "wasm32"))]
mod winit_host;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::Component;
use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::RenderScene;
use ironside_core::types::WidgetId;
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::{
    ChangeSubscription, Event, ExternalDropEvent, ExternalDropKind, ImeEvent, ImeEventKind, Key,
    Modifiers as KeyModifiers, PointerButton, PointerEvent, PointerEventKind, PointerType, Runtime,
    ScrollDelta, UiProxy, UiTaskQueue, WheelEvent, WidgetChanges, ui_channel,
};
use ironside_render_gpu::CosmicTextMeasurer;
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{Key as WinitKey, NamedKey};

#[cfg(not(target_arch = "wasm32"))]
pub use extensions::{DesktopEventProxy, DesktopWakeEvent, HostExtensionHooks};
pub use ironside_platform::{
    TaskbarProgressState, WebWindowController, WindowControlError, WindowController,
    WinitWindowController,
};
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub use web_host::{WebHost, WebWakeEvent};
pub use window_registry::{CloseAction, WindowEntry, WindowRegistry, WindowRegistryError};
#[cfg(not(target_arch = "wasm32"))]
pub use winit_host::WinitHost;

use a11y::DesktopA11yBridge;

/// Windowless on-demand redraw coordinator bridging `Runtime`, `LayoutTree`, and `SceneBuilder`.
///
/// Handles physical-to-logical coordinate scaling, hit testing, and dirty-redraw tracking.
pub struct DesktopApp {
    runtime: Runtime,
    layout: LayoutTree,
    measurer: CosmicTextMeasurer,
    pending_changes: Rc<RefCell<WidgetChanges>>,
    _change_sub: ChangeSubscription,
    ui_proxy: UiProxy,
    ui_queue: UiTaskQueue,
    logical_size: Size<f32>,
    scale_factor: f32,
    needs_redraw: bool,
    a11y: Option<DesktopA11yBridge>,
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

        let (ui_proxy, ui_queue) = ui_channel();
        Self {
            runtime,
            layout,
            measurer,
            pending_changes,
            _change_sub,
            ui_proxy,
            ui_queue,
            logical_size,
            scale_factor: scale,
            needs_redraw: true,
            a11y: None,
        }
    }

    /// Returns a `Send + Clone` proxy that posts closures onto this app's UI thread (issue 28).
    pub fn ui_proxy(&self) -> UiProxy {
        self.ui_proxy.clone()
    }

    /// Drains all tasks posted via [`DesktopApp::ui_proxy`] on the UI thread, marking the app for
    /// redraw when changes occur.
    pub fn drain_ui_tasks(&mut self) -> bool {
        let ran = self.ui_queue.drain_into(&mut self.runtime);
        let changed = self.flush_changes();
        if ran > 0 && !changed {
            if let Some(tree) = self.runtime.widget_tree() {
                self.layout.sync_widget_tree(tree);
                self.layout.compute(self.logical_size, &self.measurer);
            }
            self.needs_redraw = true;
        }
        ran > 0 || changed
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
        self.handle_physical_pointer(
            PointerEventKind::Down,
            physical_x,
            physical_y,
            button,
            PointerType::Mouse,
            KeyModifiers::default(),
        )
    }

    /// Dispatches any full-lifecycle pointer event at physical pixel coordinates.
    pub fn handle_physical_pointer(
        &mut self,
        kind: PointerEventKind,
        physical_x: f64,
        physical_y: f64,
        button: PointerButton,
        pointer_type: PointerType,
        modifiers: KeyModifiers,
    ) -> bool {
        let logical = Point::new(
            (physical_x as f32) / self.scale_factor,
            (physical_y as f32) / self.scale_factor,
        );
        let hit = if kind == PointerEventKind::Leave {
            None
        } else {
            self.runtime
                .widget_tree()
                .and_then(|tree| self.layout.hit_test(tree, logical))
        };
        if kind == PointerEventKind::Down {
            let focus_target = hit.and_then(|id| self.runtime.nearest_focusable(id));
            let _ = self.runtime.set_focus(focus_target);
        }
        let fallback_id = self
            .runtime
            .widget_tree()
            .map_or(WidgetId::new(0), |t| t.root().id());
        let event_kind = if kind == PointerEventKind::Leave {
            PointerEventKind::Move
        } else {
            kind
        };
        let _ = self.runtime.dispatch_pointer(
            hit,
            PointerEvent {
                widget_id: hit.unwrap_or(fallback_id),
                position: (logical.x, logical.y),
                button,
                kind: event_kind,
                pointer_type,
                pointer_id: 0,
                click_count: u8::from(kind == PointerEventKind::Down),
                modifiers,
            },
        );
        self.flush_changes()
    }

    pub fn handle_physical_wheel(
        &mut self,
        physical_x: f64,
        physical_y: f64,
        delta: ScrollDelta,
        modifiers: KeyModifiers,
    ) -> bool {
        let logical = Point::new(
            (physical_x as f32) / self.scale_factor,
            (physical_y as f32) / self.scale_factor,
        );
        let mut scrolled = false;
        if let Some(hit_id) = self
            .runtime
            .widget_tree()
            .and_then(|tree| self.layout.hit_test(tree, logical))
        {
            let _ = self.runtime.dispatch_event(Event::Wheel(WheelEvent {
                widget_id: hit_id,
                delta,
                position: (logical.x, logical.y),
                modifiers,
            }));
            if self.runtime.handle_wheel(&self.layout, hit_id, delta) {
                self.needs_redraw = true;
                scrolled = true;
            }
        }
        self.flush_changes() || scrolled
    }

    pub fn handle_ime(&mut self, kind: ImeEventKind) -> bool {
        if let Some(focused) = self.runtime.focused_widget() {
            let _ = self.runtime.dispatch_event(Event::Ime(ImeEvent {
                widget_id: focused,
                kind,
            }));
        }
        self.flush_changes()
    }

    pub fn handle_external_drop(
        &mut self,
        physical_x: f64,
        physical_y: f64,
        kind: ExternalDropKind,
    ) -> bool {
        let logical = Point::new(
            (physical_x as f32) / self.scale_factor,
            (physical_y as f32) / self.scale_factor,
        );
        let target_id = self
            .runtime
            .widget_tree()
            .and_then(|tree| self.layout.hit_test(tree, logical))
            .or_else(|| self.runtime.focused_widget())
            .or_else(|| self.runtime.widget_tree().map(|t| t.root().id()));
        if let Some(widget_id) = target_id {
            let _ = self
                .runtime
                .dispatch_event(Event::ExternalDrop(ExternalDropEvent { widget_id, kind }));
        }
        self.flush_changes()
    }

    pub fn advance_time(&mut self, now: Duration) -> bool {
        let fired = self.runtime.advance_time(now);
        self.flush_changes() || fired > 0
    }

    pub fn next_deadline(&self) -> Option<Duration> {
        self.runtime.next_deadline()
    }

    /// Returns the logical bounding rectangle of the currently focused widget for IME positioning.
    pub fn ime_cursor_area(&self) -> Option<Rect<f32>> {
        let focused = self.runtime.focused_widget()?;
        self.layout.geometry(focused).map(|g| g.rect)
    }

    pub fn cursor_shape(&self) -> ironside_core::style::CursorShape {
        self.runtime.hovered_cursor()
    }

    /// Returns `true` when at least one modal overlay is currently open (ADR-0017 §9).
    pub fn has_modal_overlay(&self) -> bool {
        self.runtime.has_modal_overlay()
    }

    /// Returns laid-out rectangles of all active non-modal overlays (ADR-0017 §9).
    pub fn non_modal_overlay_rects(&self) -> Vec<Rect<f32>> {
        self.runtime.non_modal_overlay_rects(&self.layout)
    }

    /// Synchronizes native view islands while hiding islands occluded by modal or intersecting
    /// non-modal overlays, returning native focus to the Rust runtime first (ADR-0017 §9).
    pub fn sync_native_islands<H: ironside_platform::NativeViewHost>(
        &self,
        manager: &mut ironside_platform::NativeIslandManager<H>,
        desired: &[ironside_platform::NativeTextInputState],
    ) {
        let has_modal = self.has_modal_overlay();
        let non_modal_rects = self.non_modal_overlay_rects();
        manager.sync_with_overlays(desired, has_modal, &non_modal_rects);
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
        SceneBuilder::build_for_runtime(&self.runtime, &self.layout)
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

    pub fn runtime_mut(&mut self) -> &mut Runtime {
        &mut self.runtime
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
        WinitKey::Named(NamedKey::Delete) => Some(Key::Delete),
        WinitKey::Named(NamedKey::Home) => Some(Key::Home),
        WinitKey::Named(NamedKey::End) => Some(Key::End),
        WinitKey::Named(NamedKey::PageUp) => Some(Key::PageUp),
        WinitKey::Named(NamedKey::PageDown) => Some(Key::PageDown),
        WinitKey::Named(NamedKey::Insert) => Some(Key::Insert),
        WinitKey::Named(NamedKey::Space) => Some(Key::Space),
        WinitKey::Named(NamedKey::Tab) => Some(Key::Tab),
        WinitKey::Named(NamedKey::ArrowUp) => Some(Key::ArrowUp),
        WinitKey::Named(NamedKey::ArrowDown) => Some(Key::ArrowDown),
        WinitKey::Named(NamedKey::ArrowLeft) => Some(Key::ArrowLeft),
        WinitKey::Named(NamedKey::ArrowRight) => Some(Key::ArrowRight),
        WinitKey::Named(NamedKey::F1) => Some(Key::F(1)),
        WinitKey::Named(NamedKey::F2) => Some(Key::F(2)),
        WinitKey::Named(NamedKey::F3) => Some(Key::F(3)),
        WinitKey::Named(NamedKey::F4) => Some(Key::F(4)),
        WinitKey::Named(NamedKey::F5) => Some(Key::F(5)),
        WinitKey::Named(NamedKey::F6) => Some(Key::F(6)),
        WinitKey::Named(NamedKey::F7) => Some(Key::F(7)),
        WinitKey::Named(NamedKey::F8) => Some(Key::F(8)),
        WinitKey::Named(NamedKey::F9) => Some(Key::F(9)),
        WinitKey::Named(NamedKey::F10) => Some(Key::F(10)),
        WinitKey::Named(NamedKey::F11) => Some(Key::F(11)),
        WinitKey::Named(NamedKey::F12) => Some(Key::F(12)),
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
