//! Terminal input types, configuration, and offline [`TerminalApp`] coordinator.
//!
//! Live `crossterm` TTY hosting lives in [`tty`] behind `cfg(not(target_arch = "wasm32"))`.

mod config;
#[cfg(not(target_arch = "wasm32"))]
mod tty;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tty_tests;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::Component;
use ironside_core::geometry::{Point, Size};
use ironside_core::render::Renderer;
use ironside_core::types::WidgetId;
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::{
    ChangeSubscription, Event, ImeEvent, ImeEventKind, Key, Modifiers, PointerButton, PointerEvent,
    PointerEventKind, Runtime, RuntimeDirtyFlags, ScrollDelta, UiProxy, UiTaskQueue, WheelEvent,
    WidgetChanges, ui_channel,
};

use crate::color::TerminalColorMode;
use crate::measurer::TerminalTextMeasurer;
use crate::renderer::{TerminalCursor, TerminalRenderer};

pub use config::{InputOutcome, TerminalExitPolicy, TerminalHostConfig, TerminalViewportMode};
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
    /// Mouse click carrying keyboard modifiers (e.g., Shift+Click or Ctrl+Click multi-select).
    ModifiedClick {
        col: u16,
        row: u16,
        button: PointerButton,
        modifiers: Modifiers,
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
    ScrollHorizontal {
        col: u16,
        row: u16,
        delta_x: i16,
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
            let scene = SceneBuilder::build_for_runtime_with_measurer(&runtime, &layout, &measurer)
                .unwrap_or_else(|| SceneBuilder::build_with_measurer(tree, &layout, &measurer));
            renderer.render(&scene);
        }
        let _ = runtime.take_dirty_flags();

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
                self.recompute_and_render();
            }
        }
        ran > 0 || flushed
    }

    /// Advances the Sans-I/O runtime clock to `elapsed`, firing timers, transitions, and caret
    /// blinks, and returns `true` when the cell buffer was re-rendered.
    pub fn advance_time(&mut self, elapsed: Duration) -> bool {
        let _ = self.runtime.advance_time(elapsed);
        self.flush_frame()
    }

    /// Returns the next runtime deadline (timers, transitions, or caret blink), if any.
    pub fn next_deadline(&self) -> Option<Duration> {
        self.runtime.next_deadline()
    }

    pub fn focus_next(&mut self) -> Option<WidgetId> {
        let next = self.runtime.focus_next_with_layout(&self.layout);
        let _ = self.flush_frame();
        next
    }

    /// Dispatches a terminal input event; returns `true` when the cell buffer was re-rendered.
    pub fn handle_input(&mut self, input: TerminalInput) -> bool {
        self.handle_input_with_outcome(input).rendered
    }

    /// Dispatches a terminal input event and reports both propagation handling and render status.
    pub fn handle_input_with_outcome(&mut self, input: TerminalInput) -> InputOutcome {
        match input {
            TerminalInput::Resize { cols, rows } => {
                self.viewport = Size::new(f32::from(cols), f32::from(rows));
                self.renderer.resize(usize::from(cols), usize::from(rows));
                self.runtime.update();
                let changes = std::mem::take(&mut *self.pending_changes.borrow_mut());
                let _ = self.runtime.take_dirty_flags();
                if let Some(tree) = self.runtime.widget_tree() {
                    if !changes.is_empty() {
                        self.layout.sync_changes(tree, &changes);
                    }
                    self.recompute_and_render();
                }
                InputOutcome {
                    handled: true,
                    rendered: true,
                }
            }
            TerminalInput::Click { col, row, button } => {
                self.dispatch_click(col, row, button, Modifiers::default())
            }
            TerminalInput::ModifiedClick {
                col,
                row,
                button,
                modifiers,
            } => self.dispatch_click(col, row, button, modifiers),
            TerminalInput::PointerUp { col, row, button } => {
                let hit = self.hit_test_cell(col, row);
                let target_id = hit.unwrap_or_else(|| self.fallback_root_id());
                let _ = self.runtime.dispatch_pointer_with_layout(
                    &self.layout,
                    hit,
                    PointerEvent {
                        kind: PointerEventKind::Up,
                        ..PointerEvent::down(target_id, (f32::from(col), f32::from(row)), button)
                    },
                );
                InputOutcome {
                    handled: hit.is_some(),
                    rendered: self.flush_frame(),
                }
            }
            TerminalInput::PointerMove { col, row } => {
                let hit = self.hit_test_cell(col, row);
                let target_id = hit.unwrap_or_else(|| self.fallback_root_id());
                let _ = self.runtime.dispatch_pointer_with_layout(
                    &self.layout,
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
                InputOutcome {
                    handled: hit.is_some(),
                    rendered: self.flush_frame(),
                }
            }
            TerminalInput::Scroll { col, row, delta_y } => {
                let hit = self.hit_test_cell(col, row);
                let mut scrolled = false;
                if let Some(hit_id) = hit {
                    let _ = self.runtime.dispatch_event(Event::Wheel(WheelEvent {
                        widget_id: hit_id,
                        delta: ScrollDelta::Lines(0.0, f32::from(delta_y)),
                        position: (f32::from(col), f32::from(row)),
                        modifiers: Modifiers::default(),
                    }));
                    // Terminal layout uses 1.0 unit per cell row.
                    scrolled = self.runtime.handle_wheel(
                        &self.layout,
                        hit_id,
                        ScrollDelta::Pixels(0.0, f32::from(delta_y)),
                    );
                }
                InputOutcome {
                    handled: scrolled || hit.is_some(),
                    rendered: self.flush_frame(),
                }
            }
            TerminalInput::ScrollHorizontal { col, row, delta_x } => {
                let hit = self.hit_test_cell(col, row);
                let mut scrolled = false;
                if let Some(hit_id) = hit {
                    let _ = self.runtime.dispatch_event(Event::Wheel(WheelEvent {
                        widget_id: hit_id,
                        delta: ScrollDelta::Lines(f32::from(delta_x), 0.0),
                        position: (f32::from(col), f32::from(row)),
                        modifiers: Modifiers::default(),
                    }));
                    scrolled = self.runtime.handle_wheel(
                        &self.layout,
                        hit_id,
                        ScrollDelta::Pixels(f32::from(delta_x), 0.0),
                    );
                }
                InputOutcome {
                    handled: scrolled || hit.is_some(),
                    rendered: self.flush_frame(),
                }
            }
            TerminalInput::Paste(text) => {
                let focused = self.runtime.focused_widget();
                if let Some(focused_id) = focused {
                    let _ = self.runtime.dispatch_event(Event::Ime(ImeEvent {
                        widget_id: focused_id,
                        kind: ImeEventKind::Commit(text),
                    }));
                }
                InputOutcome {
                    handled: focused.is_some(),
                    rendered: self.flush_frame(),
                }
            }
            TerminalInput::Key { key, modifiers } => {
                let handled = self
                    .runtime
                    .dispatch_keyboard_handled_with_layout(&self.layout, key, modifiers)
                    .unwrap_or(false);
                InputOutcome {
                    handled,
                    rendered: self.flush_frame(),
                }
            }
        }
    }

    fn dispatch_click(
        &mut self,
        col: u16,
        row: u16,
        button: PointerButton,
        modifiers: Modifiers,
    ) -> InputOutcome {
        let point = Point::new(f32::from(col) + 0.5, f32::from(row) + 0.5);
        if self
            .runtime
            .handle_overlay_pointer_down(&self.layout, point)
            .unwrap_or(false)
        {
            return InputOutcome {
                handled: true,
                rendered: self.flush_frame(),
            };
        }
        let hit = self.hit_test_cell(col, row);
        let focus_target = hit.and_then(|id| self.runtime.nearest_focusable(id));
        let _ = self
            .runtime
            .set_focus_with_layout(&self.layout, focus_target);
        let target_id = hit.unwrap_or_else(|| self.fallback_root_id());
        let mut ev = PointerEvent::down(target_id, (f32::from(col), f32::from(row)), button);
        ev.modifiers = modifiers;
        let _ = self
            .runtime
            .dispatch_pointer_with_layout(&self.layout, hit, ev);
        InputOutcome {
            handled: hit.is_some(),
            rendered: self.flush_frame(),
        }
    }

    fn hit_test_cell(&self, col: u16, row: u16) -> Option<WidgetId> {
        self.runtime.hit_test_with_overlays(
            &self.layout,
            Point::new(f32::from(col) + 0.5, f32::from(row) + 0.5),
        )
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
        if self.runtime.dirty_flags().intersects(
            RuntimeDirtyFlags::WIDGET_TREE
                | RuntimeDirtyFlags::INTERACTION_STATE
                | RuntimeDirtyFlags::FOCUS,
        ) {
            self.runtime.sync_declarative_transitions();
        }
        let dirty = self.runtime.take_dirty_flags();
        if changes.is_empty() && dirty.is_empty() {
            return false;
        }
        let Some(tree) = self.runtime.widget_tree() else {
            return false;
        };
        if !changes.is_empty() || dirty.needs_layout() {
            if changes.is_empty() {
                self.layout.sync_widget_tree(tree);
            } else {
                self.layout.sync_changes(tree, &changes);
            }
            self.layout.compute(self.viewport, &self.measurer);
            if self.runtime.clamp_scroll_offsets(&self.layout) {
                let _ = self.runtime.take_dirty_flags();
            }
        }
        self.render_current_scene();
        true
    }

    fn recompute_and_render(&mut self) {
        if self.runtime.widget_tree().is_some() {
            self.layout.compute(self.viewport, &self.measurer);
            if self.runtime.clamp_scroll_offsets(&self.layout) {
                let _ = self.runtime.take_dirty_flags();
            }
            self.render_current_scene();
        }
    }

    fn render_current_scene(&mut self) {
        if let Some(tree) = self.runtime.widget_tree() {
            let scene = SceneBuilder::build_for_runtime_with_measurer(
                &self.runtime,
                &self.layout,
                &self.measurer,
            )
            .unwrap_or_else(|| {
                SceneBuilder::build_with_measurer(tree, &self.layout, &self.measurer)
            });
            self.renderer.render(&scene);
        }
    }

    /// Computes and commits the minimal ANSI diff from the previously flushed frame.
    pub fn flush_ansi_diff(&mut self, synchronized: bool) -> String {
        self.renderer.flush_ansi_diff(synchronized)
    }

    /// Computes and commits the minimal ANSI diff anchored at `origin_row` (inline viewports).
    pub fn flush_ansi_diff_at_origin(&mut self, origin_row: u16, synchronized: bool) -> String {
        self.renderer
            .flush_ansi_diff_at_origin(origin_row, synchronized)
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

    pub fn renderer_mut(&mut self) -> &mut TerminalRenderer {
        &mut self.renderer
    }

    pub const fn cursor(&self) -> Option<TerminalCursor> {
        self.renderer.cursor()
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
