//! Terminal input types and offline [`TerminalApp`] coordinator.
//!
//! Live `crossterm` TTY hosting lives in [`tty`] behind `cfg(not(target_arch = "wasm32"))`.

#[cfg(not(target_arch = "wasm32"))]
mod tty;

use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::Component;
use ironside_core::geometry::{Point, Size};
use ironside_core::render::Renderer;
use ironside_core::types::WidgetId;
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::{
    ChangeSubscription, Event, ImeEvent, ImeEventKind, Key, Modifiers, PointerButton, PointerEvent,
    PointerEventKind, Runtime, ScrollDelta, UiProxy, UiTaskQueue, WheelEvent, WidgetChanges,
    ui_channel,
};

use crate::color::TerminalColorMode;
use crate::measurer::TerminalTextMeasurer;
use crate::renderer::TerminalRenderer;

#[cfg(not(target_arch = "wasm32"))]
pub use tty::{TerminalHost, map_crossterm_event};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalInput {
    Key {
        key: Key,
        modifiers: Modifiers,
    },
    /// Mouse click at terminal cell coordinates `(col, row)`.
    Click {
        col: u16,
        row: u16,
        button: PointerButton,
    },
    PointerUp {
        col: u16,
        row: u16,
        button: PointerButton,
    },
    PointerMove {
        col: u16,
        row: u16,
    },
    Scroll {
        col: u16,
        row: u16,
        delta_y: i16,
    },
    Paste(String),
    Resize {
        cols: u16,
        rows: u16,
    },
}

/// In-memory, TTY-free terminal application coordinator connecting `Runtime`,
/// `LayoutTree`, `SceneBuilder`, and [`TerminalRenderer`].
pub struct TerminalApp {
    runtime: Runtime,
    layout: LayoutTree,
    renderer: TerminalRenderer,
    measurer: TerminalTextMeasurer,
    pending_changes: Rc<RefCell<WidgetChanges>>,
    _change_sub: ChangeSubscription,
    ui_proxy: UiProxy,
    ui_queue: UiTaskQueue,
    viewport: Size<f32>,
}

impl TerminalApp {
    /// Mounts `root` and renders the initial frame.
    pub fn new<C: Component>(root: C, cols: u16, rows: u16, color_mode: TerminalColorMode) -> Self {
        let mut runtime = Runtime::new();
        let pending_changes = Rc::new(RefCell::new(WidgetChanges::default()));
        let changes_sink = Rc::clone(&pending_changes);
        let _change_sub = runtime.subscribe_changes(move |changes| {
            changes_sink.borrow_mut().merge(
                changes.added.iter().copied(),
                changes.removed.iter().copied(),
                changes.rebuilt.iter().copied(),
            );
        });

        runtime.mount(root);

        let viewport = Size::new(f32::from(cols), f32::from(rows));
        let measurer = TerminalTextMeasurer;
        let mut layout = LayoutTree::new();
        let mut renderer =
            TerminalRenderer::new(usize::from(cols), usize::from(rows)).with_color_mode(color_mode);

        if let Some(tree) = runtime.widget_tree() {
            layout.sync_widget_tree(tree);
            layout.compute(viewport, &measurer);
            let scene = SceneBuilder::build_for_runtime(&runtime, &layout)
                .unwrap_or_else(|| SceneBuilder::build(tree, &layout));
            renderer.render(&scene);
        }

        let (ui_proxy, ui_queue) = ui_channel();
        Self {
            runtime,
            layout,
            renderer,
            measurer,
            pending_changes,
            _change_sub,
            ui_proxy,
            ui_queue,
            viewport,
        }
    }

    /// Returns a `Send + Clone` proxy that posts closures onto this terminal app's UI thread.
    pub fn ui_proxy(&self) -> UiProxy {
        self.ui_proxy.clone()
    }

    /// Drains queued cross-thread tasks and re-renders the terminal buffer if the tree changed.
    pub fn drain_ui_tasks(&mut self) -> bool {
        let ran = self.ui_queue.drain_into(&mut self.runtime);
        let flushed = self.flush_frame();
        if ran > 0 && !flushed {
            if let Some(tree) = self.runtime.widget_tree() {
                self.layout.sync_widget_tree(tree);
                self.layout.compute(self.viewport, &self.measurer);
                let scene = SceneBuilder::build_for_runtime(&self.runtime, &self.layout)
                    .unwrap_or_else(|| SceneBuilder::build(tree, &self.layout));
                self.renderer.render(&scene);
            }
        }
        ran > 0 || flushed
    }

    pub fn focus_next(&mut self) -> Option<WidgetId> {
        let next = self.runtime.focus_next();
        let _ = self.flush_frame();
        next
    }

    /// Dispatches a terminal input event; returns `true` when the cell buffer was re-rendered.
    pub fn handle_input(&mut self, input: TerminalInput) -> bool {
        match input {
            TerminalInput::Resize { cols, rows } => {
                self.viewport = Size::new(f32::from(cols), f32::from(rows));
                self.renderer.resize(usize::from(cols), usize::from(rows));
                self.runtime.update();
                let changes = std::mem::take(&mut *self.pending_changes.borrow_mut());
                if let Some(tree) = self.runtime.widget_tree() {
                    if !changes.is_empty() {
                        self.layout.sync_changes(tree, &changes);
                    }
                    self.recompute_and_render();
                }
                true
            }
            TerminalInput::Click { col, row, button } => {
                let hit = self.hit_test_cell(col, row);
                let focus_target = hit.and_then(|id| self.runtime.nearest_focusable(id));
                let _ = self.runtime.set_focus(focus_target);
                let target_id = hit.unwrap_or_else(|| self.fallback_root_id());
                let _ = self.runtime.dispatch_pointer(
                    hit,
                    PointerEvent::down(target_id, (f32::from(col), f32::from(row)), button),
                );
                self.flush_frame()
            }
            TerminalInput::PointerUp { col, row, button } => {
                let hit = self.hit_test_cell(col, row);
                let target_id = hit.unwrap_or_else(|| self.fallback_root_id());
                let _ = self.runtime.dispatch_pointer(
                    hit,
                    PointerEvent {
                        kind: PointerEventKind::Up,
                        ..PointerEvent::down(target_id, (f32::from(col), f32::from(row)), button)
                    },
                );
                self.flush_frame()
            }
            TerminalInput::PointerMove { col, row } => {
                let hit = self.hit_test_cell(col, row);
                let target_id = hit.unwrap_or_else(|| self.fallback_root_id());
                let _ = self.runtime.dispatch_pointer(
                    hit,
                    PointerEvent {
                        kind: PointerEventKind::Move,
                        click_count: 0,
                        ..PointerEvent::down(
                            target_id,
                            (f32::from(col), f32::from(row)),
                            PointerButton::Left,
                        )
                    },
                );
                self.flush_frame()
            }
            TerminalInput::Scroll { col, row, delta_y } => {
                if let Some(hit_id) = self.hit_test_cell(col, row) {
                    let _ = self.runtime.dispatch_event(Event::Wheel(WheelEvent {
                        widget_id: hit_id,
                        delta: ScrollDelta::Lines(0.0, f32::from(delta_y)),
                        position: (f32::from(col), f32::from(row)),
                        modifiers: Modifiers::default(),
                    }));
                }
                self.flush_frame()
            }
            TerminalInput::Paste(text) => {
                if let Some(focused) = self.runtime.focused_widget() {
                    let _ = self.runtime.dispatch_event(Event::Ime(ImeEvent {
                        widget_id: focused,
                        kind: ImeEventKind::Commit(text),
                    }));
                }
                self.flush_frame()
            }
            TerminalInput::Key { key, modifiers } => {
                let _ = self.runtime.dispatch_keyboard(key, modifiers);
                self.flush_frame()
            }
        }
    }

    fn hit_test_cell(&self, col: u16, row: u16) -> Option<WidgetId> {
        self.runtime.widget_tree().and_then(|tree| {
            self.layout
                .hit_test(tree, Point::new(f32::from(col) + 0.5, f32::from(row) + 0.5))
        })
    }

    fn fallback_root_id(&self) -> WidgetId {
        self.runtime
            .widget_tree()
            .map_or(WidgetId::new(0), |t| t.root().id())
    }

    /// Runs `Runtime::update()`, incrementally syncs layout on changes, and returns `true` if re-rendered.
    pub fn flush_frame(&mut self) -> bool {
        self.runtime.update();
        let changes = std::mem::take(&mut *self.pending_changes.borrow_mut());
        if changes.is_empty() {
            return false;
        }
        let Some(tree) = self.runtime.widget_tree() else {
            return false;
        };
        self.layout.sync_changes(tree, &changes);
        self.recompute_and_render();
        true
    }

    fn recompute_and_render(&mut self) {
        if let Some(tree) = self.runtime.widget_tree() {
            self.layout.compute(self.viewport, &self.measurer);
            let scene = SceneBuilder::build_for_runtime(&self.runtime, &self.layout)
                .unwrap_or_else(|| SceneBuilder::build(tree, &self.layout));
            self.renderer.render(&scene);
        }
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    pub fn layout(&self) -> &LayoutTree {
        &self.layout
    }

    pub fn renderer(&self) -> &TerminalRenderer {
        &self.renderer
    }

    pub fn viewport(&self) -> Size<f32> {
        self.viewport
    }

    pub fn to_plain_text(&self) -> String {
        self.renderer.to_plain_text()
    }

    pub fn to_ansi_string(&self) -> String {
        self.renderer.to_ansi_string()
    }
}
