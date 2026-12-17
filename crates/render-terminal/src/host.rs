//! Terminal input mapping, offline [`TerminalApp`] coordinator, and `crossterm`-backed [`TerminalHost`].

use std::cell::RefCell;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{self, Write};
use std::rc::Rc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
use crossterm::event::{
    self, Event as CrosstermEvent, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
#[cfg(not(target_arch = "wasm32"))]
use crossterm::{cursor, execute, terminal};
use ironside_core::component::Component;
use ironside_core::geometry::{Point, Size};
use ironside_core::render::Renderer;
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::{
    ChangeSubscription, Event, Key, Modifiers, PointerButton, PointerEvent, Runtime, WidgetChanges,
};

use crate::color::TerminalColorMode;
use crate::measurer::TerminalTextMeasurer;
use crate::renderer::TerminalRenderer;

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
    Resize {
        cols: u16,
        rows: u16,
    },
}

/// Maps a `crossterm` event into [`TerminalInput`], returning `None` for unsupported events.
///
/// Only [`KeyEventKind::Press`] and [`MouseEventKind::Down`] are accepted to avoid duplicate
/// key-release events emitted by `crossterm` on Windows.
#[cfg(not(target_arch = "wasm32"))]
pub fn map_crossterm_event(event: CrosstermEvent) -> Option<TerminalInput> {
    match event {
        CrosstermEvent::Key(key_event) => {
            if key_event.kind != KeyEventKind::Press {
                return None;
            }
            let mut modifiers = Modifiers {
                shift: key_event.modifiers.contains(KeyModifiers::SHIFT),
                ctrl: key_event.modifiers.contains(KeyModifiers::CONTROL),
                alt: key_event.modifiers.contains(KeyModifiers::ALT),
                meta: key_event.modifiers.contains(KeyModifiers::SUPER),
            };
            let key = match key_event.code {
                KeyCode::Char(c) => Key::Character(c.to_string()),
                KeyCode::Enter => Key::Enter,
                KeyCode::Esc => Key::Escape,
                KeyCode::Backspace => Key::Backspace,
                KeyCode::Tab => Key::Tab,
                KeyCode::BackTab => {
                    modifiers.shift = true;
                    Key::Tab
                }
                KeyCode::Up => Key::ArrowUp,
                KeyCode::Down => Key::ArrowDown,
                KeyCode::Left => Key::ArrowLeft,
                KeyCode::Right => Key::ArrowRight,
                _ => return None,
            };
            Some(TerminalInput::Key { key, modifiers })
        }
        CrosstermEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(btn),
            column,
            row,
            ..
        }) => {
            let button = match btn {
                MouseButton::Left => PointerButton::Left,
                MouseButton::Middle => PointerButton::Middle,
                MouseButton::Right => PointerButton::Right,
            };
            Some(TerminalInput::Click {
                col: column,
                row,
                button,
            })
        }
        CrosstermEvent::Resize(cols, rows) => Some(TerminalInput::Resize { cols, rows }),
        _ => None,
    }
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
        let layout = LayoutTree::new();
        let renderer =
            TerminalRenderer::new(usize::from(cols), usize::from(rows)).with_color_mode(color_mode);

        let mut app = Self {
            runtime,
            layout,
            renderer,
            measurer,
            pending_changes,
            _change_sub,
            viewport,
        };
        if let Some(tree) = app.runtime.widget_tree() {
            app.layout.sync_widget_tree(tree);
            app.recompute_and_render();
        }
        app
    }

    /// Advances focus to the next focusable widget and flushes the frame if anything changed.
    pub fn focus_next(&mut self) -> Option<ironside_core::types::WidgetId> {
        let next = self.runtime.focus_next();
        self.flush_frame();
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
                let hit = self.runtime.widget_tree().and_then(|tree| {
                    self.layout
                        .hit_test(tree, Point::new(f32::from(col) + 0.5, f32::from(row) + 0.5))
                });
                match hit {
                    Some(hit_id) => {
                        let focus_target = self.runtime.nearest_focusable(hit_id);
                        let _ = self.runtime.set_focus(focus_target);
                        let _ = self
                            .runtime
                            .dispatch_event(Event::Pointer(PointerEvent::down(
                                hit_id,
                                (f32::from(col), f32::from(row)),
                                button,
                            )));
                    }
                    None => {
                        let _ = self.runtime.set_focus(None);
                    }
                }
                self.flush_frame()
            }
            TerminalInput::Key { key, modifiers } => {
                let _ = self.runtime.dispatch_keyboard(key, modifiers);
                self.flush_frame()
            }
        }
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
            let scene = SceneBuilder::build(tree, &self.layout);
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

    /// Returns the viewport size in cell columns and rows.
    pub const fn viewport(&self) -> Size<f32> {
        self.viewport
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct TtyGuard;

#[cfg(not(target_arch = "wasm32"))]
impl TtyGuard {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let mut stdout = io::stdout();
        if let Err(err) = execute!(
            stdout,
            terminal::EnterAlternateScreen,
            event::EnableMouseCapture,
            cursor::Hide
        ) {
            let _ = terminal::disable_raw_mode();
            return Err(err);
        }
        Ok(Self)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for TtyGuard {
    fn drop(&mut self) {
        let mut stdout = io::stdout();
        let _ = execute!(
            stdout,
            cursor::Show,
            event::DisableMouseCapture,
            terminal::LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

/// Interactive TTY host backed by `crossterm`.
#[cfg(not(target_arch = "wasm32"))]
pub struct TerminalHost;

#[cfg(not(target_arch = "wasm32"))]
impl TerminalHost {
    /// Runs an interactive terminal loop until `Esc` or `Ctrl+C`, restoring terminal state on exit.
    pub fn run<C: Component>(root: C) -> io::Result<()> {
        let (_tx, rx) = mpsc::channel::<()>();
        Self::run_with_wakeup(root, rx, || false)
    }

    /// Runs the interactive terminal loop while polling `wakeup_rx` for external state updates.
    ///
    /// When a wakeup signal arrives, `on_external_wake` is invoked; if it returns `true`, the
    /// runtime is flushed and redrawn without waiting for TTY input.
    pub fn run_with_wakeup<C, F>(
        root: C,
        wakeup_rx: mpsc::Receiver<()>,
        mut on_external_wake: F,
    ) -> io::Result<()>
    where
        C: Component,
        F: FnMut() -> bool,
    {
        let _guard = TtyGuard::enter()?;
        let (cols, rows) = terminal::size()?;
        let mut app = TerminalApp::new(root, cols, rows, TerminalColorMode::detect_from_env());
        app.focus_next();

        let mut stdout = io::stdout();
        write_frame(&mut stdout, app.renderer())?;

        loop {
            let mut woke = false;
            while wakeup_rx.try_recv().is_ok() {
                woke = true;
            }
            if woke && on_external_wake() && app.flush_frame() {
                write_frame(&mut stdout, app.renderer())?;
            }

            if !event::poll(Duration::from_millis(16))? {
                continue;
            }
            let raw_event = event::read()?;
            let Some(input) = map_crossterm_event(raw_event) else {
                continue;
            };
            if should_exit(&input) {
                break;
            }
            if app.handle_input(input) {
                write_frame(&mut stdout, app.renderer())?;
            }
        }

        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn should_exit(input: &TerminalInput) -> bool {
    matches!(
        input,
        TerminalInput::Key {
            key: Key::Escape,
            ..
        }
    ) || matches!(
        input,
        TerminalInput::Key {
            key: Key::Character(ch),
            modifiers,
        } if modifiers.ctrl && ch.eq_ignore_ascii_case("c")
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn write_frame(out: &mut impl Write, renderer: &TerminalRenderer) -> io::Result<()> {
    let frame = renderer.to_ansi_string().replace('\n', "\r\n");
    execute!(out, cursor::MoveTo(0, 0))?;
    out.write_all(frame.as_bytes())?;
    out.flush()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn should_exit_matches_escape_and_ctrl_c_only() {
        assert!(should_exit(&TerminalInput::Key {
            key: Key::Escape,
            modifiers: Modifiers::default(),
        }));
        assert!(should_exit(&TerminalInput::Key {
            key: Key::Character("c".into()),
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::default()
            },
        }));
        assert!(should_exit(&TerminalInput::Key {
            key: Key::Character("C".into()),
            modifiers: Modifiers {
                ctrl: true,
                shift: true,
                ..Modifiers::default()
            },
        }));
        assert!(!should_exit(&TerminalInput::Key {
            key: Key::Character("c".into()),
            modifiers: Modifiers::default(),
        }));
        assert!(!should_exit(&TerminalInput::Resize { cols: 80, rows: 24 }));
    }

    #[test]
    fn write_frame_moves_cursor_home_and_converts_newlines_to_crlf() {
        let renderer = TerminalRenderer::new(3, 2);
        let mut out = Vec::new();
        write_frame(&mut out, &renderer).unwrap();
        let written = String::from_utf8(out).unwrap();
        assert!(written.starts_with("\x1b[1;1H"));
        assert!(written.ends_with("   \r\n   "));
    }
}
