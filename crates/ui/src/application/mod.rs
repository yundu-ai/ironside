//! High-level `Application` facade driving `PlatformHost` events through `Runtime`,
//! `LayoutTree`, `SceneBuilder`, and optional `Renderer` frames.

mod run_window;

pub use run_window::{is_headless_environment, run_window};

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::{
    Component, DropPayload, DroppedFile, Event, ExternalDropEvent, ExternalDropKind, ImeEvent,
    ImeEventKind, Key, KeyboardEvent, Modifiers as KeyModifiers, PointerButton, PointerEvent,
    PointerEventKind, ScrollDelta, WheelEvent, WindowEvent,
};
use ironside_core::geometry::{Point, Size};
use ironside_core::render::Renderer;
use ironside_core::scene::RenderScene;
use ironside_core::types::Error;
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer, SceneBuilder, TextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_platform::{
    Event as PlatformEvent, InputEvent, LifecycleEvent, Modifiers as PlatformModifiers,
    PlatformFileDrop, PlatformHost, PlatformImeEvent, PointerButton as PlatformPointerButton,
    PointerKind, WindowEvent as PlatformWindowEvent,
};

/// Result of processing a single [`PlatformEvent`] inside [`Application`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApplicationStep {
    /// `true` to continue running the host event loop; `false` when close was requested.
    pub keep_running: bool,
    /// `true` when widget state, layout, or viewport changed and a new frame should be drawn.
    pub needs_redraw: bool,
}

/// High-level application runner connecting a mounted [`Component`] tree to a [`PlatformHost`].
pub struct Application {
    runtime: Runtime,
    layout: LayoutTree,
    measurer: Box<dyn TextMeasurer>,
    viewport: Size<f32>,
    layout_synced: bool,
    dirty: Rc<Cell<bool>>,
    _change_sub: ironside_engine::runtime::ChangeSubscription,
}

impl Application {
    /// Creates an empty application with a default monospace text measurer.
    pub fn new() -> Self {
        let runtime = Runtime::new();
        let dirty = Rc::new(Cell::new(true));
        let dirty_flag = Rc::clone(&dirty);
        let change_sub = runtime.subscribe_changes(move |changes| {
            if !changes.is_empty() {
                dirty_flag.set(true);
            }
        });
        Self {
            runtime,
            layout: LayoutTree::new(),
            measurer: Box::new(MonospaceTextMeasurer::default()),
            viewport: Size::new(800.0, 600.0),
            layout_synced: false,
            dirty,
            _change_sub: change_sub,
        }
    }

    /// Mounts the root component onto the application runtime.
    pub fn with_component<C: Component>(mut self, component: C) -> Self {
        self.runtime.mount(component);
        self.layout_synced = false;
        self.dirty.set(true);
        self
    }

    /// Overrides the text measurer used for layout computation.
    pub fn with_measurer<M: TextMeasurer + 'static>(mut self, measurer: M) -> Self {
        self.measurer = Box::new(measurer);
        self.dirty.set(true);
        self
    }

    /// Returns a shared reference to the underlying [`Runtime`].
    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    /// Returns a mutable reference to the underlying [`Runtime`].
    pub fn runtime_mut(&mut self) -> &mut Runtime {
        &mut self.runtime
    }

    /// Synchronizes layout with the current widget tree and builds a [`RenderScene`].
    pub fn build_scene(&mut self) -> Option<RenderScene> {
        self.runtime.update();
        self.sync_and_compute_layout();
        self.dirty.set(false);
        self.runtime
            .widget_tree()
            .map(|tree| SceneBuilder::build(tree, &self.layout))
    }

    /// Processes a single [`PlatformEvent`], dispatching hit-tested pointer/keyboard events,
    /// updating reactive state, and refreshing layout when needed.
    pub fn handle_platform_event(&mut self, event: PlatformEvent) -> ApplicationStep {
        match event {
            PlatformEvent::Window(PlatformWindowEvent::CloseRequested) => {
                let _ = self
                    .runtime
                    .dispatch_event(Event::Window(WindowEvent::Close));
                ApplicationStep {
                    keep_running: false,
                    needs_redraw: false,
                }
            }
            PlatformEvent::Window(PlatformWindowEvent::Resize(width, height)) => {
                self.set_viewport(width, height);
                let _ = self
                    .runtime
                    .dispatch_event(Event::Window(WindowEvent::Resize(width, height)));
                self.flush_updates(true);
                ApplicationStep {
                    keep_running: true,
                    needs_redraw: true,
                }
            }
            PlatformEvent::Window(PlatformWindowEvent::Focused(focused)) => {
                let win_evt = if focused {
                    WindowEvent::Focus
                } else {
                    WindowEvent::Blur
                };
                let _ = self.runtime.dispatch_event(Event::Window(win_evt));
                let changed = self.flush_updates(false);
                ApplicationStep {
                    keep_running: true,
                    needs_redraw: changed,
                }
            }
            PlatformEvent::Window(PlatformWindowEvent::Moved(_, _)) => ApplicationStep {
                keep_running: true,
                needs_redraw: false,
            },
            PlatformEvent::Input(InputEvent::Pointer(ptr)) => {
                self.ensure_layout_ready();
                let hit = self
                    .runtime
                    .widget_tree()
                    .and_then(|tree| self.layout.hit_test(tree, Point::new(ptr.x, ptr.y)));
                let fallback_id = self
                    .runtime
                    .widget_tree()
                    .map_or(ironside_core::types::WidgetId::new(0), |t| t.root().id());
                let target_id = hit.unwrap_or(fallback_id);

                match ptr.kind {
                    PointerKind::Down(button) => {
                        let focus_target = hit.and_then(|id| self.runtime.nearest_focusable(id));
                        let _ = self.runtime.set_focus(focus_target);
                        let _ = self.runtime.dispatch_pointer(
                            hit,
                            PointerEvent::down(
                                target_id,
                                (ptr.x, ptr.y),
                                map_pointer_button(button),
                            ),
                        );
                        let changed = self.flush_updates(false);
                        return ApplicationStep {
                            keep_running: true,
                            needs_redraw: changed || hit.is_some(),
                        };
                    }
                    PointerKind::Up(button) => {
                        let _ = self.runtime.dispatch_pointer_with_layout(
                            &self.layout,
                            hit,
                            PointerEvent {
                                kind: PointerEventKind::Up,
                                ..PointerEvent::down(
                                    target_id,
                                    (ptr.x, ptr.y),
                                    map_pointer_button(button),
                                )
                            },
                        );
                    }
                    PointerKind::Move | PointerKind::Entered => {
                        let _ = self.runtime.dispatch_pointer_with_layout(
                            &self.layout,
                            hit,
                            PointerEvent {
                                kind: PointerEventKind::Move,
                                click_count: 0,
                                ..PointerEvent::down(target_id, (ptr.x, ptr.y), PointerButton::Left)
                            },
                        );
                    }
                    PointerKind::Left => {
                        let _ = self.runtime.dispatch_pointer_with_layout(
                            &self.layout,
                            None,
                            PointerEvent {
                                kind: PointerEventKind::Move,
                                click_count: 0,
                                ..PointerEvent::down(
                                    fallback_id,
                                    (ptr.x, ptr.y),
                                    PointerButton::Left,
                                )
                            },
                        );
                    }
                    PointerKind::Scroll(dx, dy) => {
                        if let Some(id) = hit {
                            let _ = self.runtime.dispatch_event(Event::Wheel(WheelEvent {
                                widget_id: id,
                                delta: ScrollDelta::Lines(dx as f32, dy as f32),
                                position: (ptr.x, ptr.y),
                                modifiers: KeyModifiers::default(),
                            }));
                        }
                    }
                }
                let changed = self.flush_updates(false);
                ApplicationStep {
                    keep_running: true,
                    needs_redraw: changed,
                }
            }
            PlatformEvent::Input(InputEvent::Ime(ime)) => {
                let handled = if let Some(focused) = self.runtime.focused_widget() {
                    let kind = match ime {
                        PlatformImeEvent::Enabled => ImeEventKind::Enabled,
                        PlatformImeEvent::Preedit { text, cursor } => {
                            ImeEventKind::Preedit { text, cursor }
                        }
                        PlatformImeEvent::Commit(text) => ImeEventKind::Commit(text),
                        PlatformImeEvent::Disabled => ImeEventKind::Disabled,
                    };
                    self.runtime
                        .dispatch_event(Event::Ime(ImeEvent {
                            widget_id: focused,
                            kind,
                        }))
                        .is_ok()
                } else {
                    false
                };
                let changed = self.flush_updates(false);
                ApplicationStep {
                    keep_running: true,
                    needs_redraw: changed || handled,
                }
            }
            PlatformEvent::Input(InputEvent::FileDrop(drop_evt)) => {
                let target_id = self
                    .runtime
                    .focused_widget()
                    .or_else(|| self.runtime.widget_tree().map(|t| t.root().id()));
                if let Some(widget_id) = target_id {
                    let kind = match drop_evt {
                        PlatformFileDrop::Hovered(path) => ExternalDropKind::Hover {
                            payload: DropPayload::Files(vec![dropped_file_from_path(path, 1)]),
                            position: (0.0, 0.0),
                        },
                        PlatformFileDrop::Dropped(path) => ExternalDropKind::Drop {
                            payload: DropPayload::Files(vec![dropped_file_from_path(path, 1)]),
                            position: (0.0, 0.0),
                        },
                        PlatformFileDrop::HoveredUrl(url) => ExternalDropKind::Hover {
                            payload: DropPayload::Url(url),
                            position: (0.0, 0.0),
                        },
                        PlatformFileDrop::DroppedUrl(url) => ExternalDropKind::Drop {
                            payload: DropPayload::Url(url),
                            position: (0.0, 0.0),
                        },
                        PlatformFileDrop::HoveredText(text) => ExternalDropKind::Hover {
                            payload: DropPayload::Text(text),
                            position: (0.0, 0.0),
                        },
                        PlatformFileDrop::DroppedText(text) => ExternalDropKind::Drop {
                            payload: DropPayload::Text(text),
                            position: (0.0, 0.0),
                        },
                        PlatformFileDrop::Cancelled => ExternalDropKind::Cancel,
                    };
                    let _ = self
                        .runtime
                        .dispatch_event(Event::ExternalDrop(ExternalDropEvent { widget_id, kind }));
                }
                let changed = self.flush_updates(false);
                ApplicationStep {
                    keep_running: true,
                    needs_redraw: changed,
                }
            }
            PlatformEvent::Input(InputEvent::Keyboard(kb)) => {
                if !kb.pressed {
                    return ApplicationStep {
                        keep_running: true,
                        needs_redraw: false,
                    };
                }
                let modifiers = map_modifiers(kb.modifiers);
                let Some(key) = map_platform_key(&kb.key) else {
                    return ApplicationStep {
                        keep_running: true,
                        needs_redraw: false,
                    };
                };
                let handled = if key == Key::Tab {
                    if modifiers.shift {
                        self.runtime.focus_prev().is_some()
                    } else {
                        self.runtime.focus_next().is_some()
                    }
                } else if let Some(focused) = self.runtime.focused_widget() {
                    self.runtime
                        .dispatch_event(Event::Keyboard(KeyboardEvent {
                            widget_id: focused,
                            key,
                            modifiers,
                        }))
                        .is_ok()
                } else {
                    false
                };
                let changed = self.flush_updates(false);
                ApplicationStep {
                    keep_running: true,
                    needs_redraw: changed || handled,
                }
            }
            PlatformEvent::Lifecycle(LifecycleEvent::Resumed) => {
                self.flush_updates(true);
                ApplicationStep {
                    keep_running: true,
                    needs_redraw: true,
                }
            }
            PlatformEvent::Lifecycle(LifecycleEvent::Suspended | LifecycleEvent::MemoryWarning) => {
                ApplicationStep {
                    keep_running: true,
                    needs_redraw: false,
                }
            }
        }
    }

    /// Shows the host window, computes initial layout, and runs the platform event loop.
    pub fn run<H: PlatformHost>(mut self, host: &mut H) -> Result<(), Error> {
        host.show_window()?;
        let (width, height) = host.window_size();
        self.set_viewport(width, height);
        self.flush_updates(true);
        host.request_redraw();

        host.run_event_loop(|event| self.handle_platform_event(event).keep_running)
    }

    /// Shows the host window, renders the initial frame into `renderer`, and re-renders
    /// whenever handled events mutate state or resize the viewport.
    pub fn run_with_renderer<H: PlatformHost, R: Renderer>(
        mut self,
        host: &mut H,
        renderer: &mut R,
    ) -> Result<(), Error> {
        host.show_window()?;
        let (width, height) = host.window_size();
        self.set_viewport(width, height);
        if let Some(scene) = self.build_scene() {
            renderer.render(&scene);
        }
        host.request_redraw();

        host.run_event_loop(|event| {
            let step = self.handle_platform_event(event);
            if step.keep_running
                && step.needs_redraw
                && let Some(scene) = self.build_scene()
            {
                renderer.render(&scene);
            }
            step.keep_running
        })
    }

    fn set_viewport(&mut self, width: u32, height: u32) {
        self.viewport = Size::new(width.max(1) as f32, height.max(1) as f32);
    }

    fn ensure_layout_ready(&mut self) {
        if !self.layout_synced || self.dirty.get() {
            self.sync_and_compute_layout();
            self.dirty.set(false);
        }
    }

    fn flush_updates(&mut self, force_layout: bool) -> bool {
        self.runtime.update();
        let dirty = self.dirty.replace(false);
        if force_layout || dirty || !self.layout_synced {
            self.sync_and_compute_layout();
        }
        dirty
    }

    pub fn advance_time(&mut self, now: Duration) -> bool {
        let fired = self.runtime.advance_time(now);
        self.flush_updates(false) || fired > 0
    }

    pub fn next_deadline(&self) -> Option<Duration> {
        self.runtime.next_deadline()
    }

    fn sync_and_compute_layout(&mut self) {
        let Some(tree) = self.runtime.widget_tree() else {
            return;
        };
        self.layout.sync_widget_tree(tree);
        self.layout.compute(self.viewport, self.measurer.as_ref());
        self.runtime.clamp_scroll_offsets(&self.layout);
        self.layout_synced = true;
    }
}

impl Default for Application {
    fn default() -> Self {
        Self::new()
    }
}

fn map_pointer_button(button: PlatformPointerButton) -> PointerButton {
    match button {
        PlatformPointerButton::Left => PointerButton::Left,
        PlatformPointerButton::Middle => PointerButton::Middle,
        PlatformPointerButton::Right => PointerButton::Right,
    }
}

fn map_modifiers(modifiers: PlatformModifiers) -> KeyModifiers {
    KeyModifiers {
        shift: modifiers.shift,
        ctrl: modifiers.ctrl,
        alt: modifiers.alt,
        meta: modifiers.meta,
    }
}

fn dropped_file_from_path(path: std::path::PathBuf, handle: u64) -> DroppedFile {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    DroppedFile {
        name,
        path: Some(path),
        size: None,
        handle,
    }
}

fn map_platform_key(raw: &str) -> Option<Key> {
    match raw {
        "" => None,
        " " | "Space" => Some(Key::Space),
        "Enter" | "\n" | "\r" => Some(Key::Enter),
        "Escape" => Some(Key::Escape),
        "Backspace" => Some(Key::Backspace),
        "Delete" => Some(Key::Delete),
        "Home" => Some(Key::Home),
        "End" => Some(Key::End),
        "PageUp" => Some(Key::PageUp),
        "PageDown" => Some(Key::PageDown),
        "Insert" => Some(Key::Insert),
        "Tab" | "\t" => Some(Key::Tab),
        "ArrowUp" => Some(Key::ArrowUp),
        "ArrowDown" => Some(Key::ArrowDown),
        "ArrowLeft" => Some(Key::ArrowLeft),
        "ArrowRight" => Some(Key::ArrowRight),
        other => {
            if let Some(num) = other.strip_prefix('F').and_then(|s| s.parse::<u8>().ok())
                && (1..=24).contains(&num)
            {
                return Some(Key::F(num));
            }
            Some(Key::Character(other.to_string()))
        }
    }
}

#[cfg(test)]
mod tests;
