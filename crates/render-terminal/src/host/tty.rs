use std::io::{self, Write};
use std::sync::mpsc;
use std::time::Duration;

use crossterm::event::{
    self, Event as CrosstermEvent, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use crossterm::{cursor, execute, terminal};
use ironside_core::component::Component;
use ironside_engine::runtime::{Key, Modifiers, PointerButton};

use crate::color::TerminalColorMode;
use crate::renderer::TerminalRenderer;

use super::{TerminalApp, TerminalInput};

/// Maps a `crossterm` event into [`TerminalInput`], returning `None` for unsupported events.
///
/// Only [`KeyEventKind::Press`] is accepted for keyboard events to avoid duplicate key-release
/// events emitted by `crossterm` on Windows.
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
                KeyCode::Char(' ') => Key::Space,
                KeyCode::Char(c) => Key::Character(c.to_string()),
                KeyCode::Enter => Key::Enter,
                KeyCode::Esc => Key::Escape,
                KeyCode::Backspace => Key::Backspace,
                KeyCode::Delete => Key::Delete,
                KeyCode::Home => Key::Home,
                KeyCode::End => Key::End,
                KeyCode::PageUp => Key::PageUp,
                KeyCode::PageDown => Key::PageDown,
                KeyCode::Insert => Key::Insert,
                KeyCode::F(n) => Key::F(n),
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
            kind, column, row, ..
        }) => match kind {
            MouseEventKind::Down(btn) => Some(TerminalInput::Click {
                col: column,
                row,
                button: map_mouse_btn(btn),
            }),
            MouseEventKind::Up(btn) => Some(TerminalInput::PointerUp {
                col: column,
                row,
                button: map_mouse_btn(btn),
            }),
            MouseEventKind::Moved | MouseEventKind::Drag(_) => {
                Some(TerminalInput::PointerMove { col: column, row })
            }
            MouseEventKind::ScrollUp => Some(TerminalInput::Scroll {
                col: column,
                row,
                delta_y: -1,
            }),
            MouseEventKind::ScrollDown => Some(TerminalInput::Scroll {
                col: column,
                row,
                delta_y: 1,
            }),
            _ => None,
        },
        CrosstermEvent::Paste(text) => Some(TerminalInput::Paste(text)),
        CrosstermEvent::Resize(cols, rows) => Some(TerminalInput::Resize { cols, rows }),
        _ => None,
    }
}

fn map_mouse_btn(btn: MouseButton) -> PointerButton {
    match btn {
        MouseButton::Left => PointerButton::Left,
        MouseButton::Middle => PointerButton::Middle,
        MouseButton::Right => PointerButton::Right,
    }
}

struct TtyGuard;

impl TtyGuard {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let mut stdout = io::stdout();
        if let Err(err) = execute!(
            stdout,
            terminal::EnterAlternateScreen,
            event::EnableMouseCapture,
            event::EnableBracketedPaste,
            cursor::Hide
        ) {
            let _ = terminal::disable_raw_mode();
            return Err(err);
        }
        Ok(Self)
    }
}

impl Drop for TtyGuard {
    fn drop(&mut self) {
        let mut stdout = io::stdout();
        let _ = execute!(
            stdout,
            cursor::Show,
            event::DisableBracketedPaste,
            event::DisableMouseCapture,
            terminal::LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

/// Interactive TTY host backed by `crossterm`.
pub struct TerminalHost;

impl TerminalHost {
    /// Runs an interactive terminal loop until `Esc` or `Ctrl+C`, restoring terminal state on exit.
    pub fn run<C: Component>(root: C) -> io::Result<()> {
        let (_tx, rx) = mpsc::channel::<()>();
        Self::run_with_wakeup(root, rx, || false)
    }

    /// Runs the interactive terminal loop while polling `wakeup_rx` for external state updates.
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

fn write_frame(out: &mut impl Write, renderer: &TerminalRenderer) -> io::Result<()> {
    let frame = renderer.to_ansi_string().replace('\n', "\r\n");
    execute!(out, cursor::MoveTo(0, 0))?;
    out.write_all(frame.as_bytes())?;
    out.flush()
}

#[cfg(test)]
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
