use std::io::{self, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crossterm::event::{
    self, Event as CrosstermEvent, KeyCode, KeyEventKind, KeyModifiers, KeyboardEnhancementFlags,
    MouseButton, MouseEvent, MouseEventKind, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use crossterm::{cursor, execute, terminal};
use ironside_core::component::Component;
use ironside_engine::runtime::{Key, Modifiers, PointerButton};

use crate::color::{ANSI_CURSOR_STYLE_RESET, TerminalColorMode};

use super::{
    TerminalApp, TerminalExitPolicy, TerminalHostConfig, TerminalInput, TerminalViewportMode,
};

const MAX_POLL_INTERVAL: Duration = Duration::from_millis(16);

/// Maps a `crossterm` event into [`TerminalInput`], returning `None` for unsupported events.
///
/// Accepts both [`KeyEventKind::Press`] and [`KeyEventKind::Repeat`] so held keys (such as
/// `Backspace` or arrow navigation) repeat naturally while still filtering Windows `Release` events.
pub fn map_crossterm_event(event: CrosstermEvent) -> Option<TerminalInput> {
    match event {
        CrosstermEvent::Key(key_event) => {
            if !matches!(key_event.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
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
            kind,
            column,
            row,
            modifiers,
        }) => {
            let mods = Modifiers {
                shift: modifiers.contains(KeyModifiers::SHIFT),
                ctrl: modifiers.contains(KeyModifiers::CONTROL),
                alt: modifiers.contains(KeyModifiers::ALT),
                meta: modifiers.contains(KeyModifiers::SUPER),
            };
            match kind {
                MouseEventKind::Down(btn) => {
                    if mods == Modifiers::default() {
                        Some(TerminalInput::Click {
                            col: column,
                            row,
                            button: map_mouse_btn(btn),
                        })
                    } else {
                        Some(TerminalInput::ModifiedClick {
                            col: column,
                            row,
                            button: map_mouse_btn(btn),
                            modifiers: mods,
                        })
                    }
                }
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
                MouseEventKind::ScrollLeft => Some(TerminalInput::ScrollHorizontal {
                    col: column,
                    row,
                    delta_x: -1,
                }),
                MouseEventKind::ScrollRight => Some(TerminalInput::ScrollHorizontal {
                    col: column,
                    row,
                    delta_x: 1,
                }),
            }
        }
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

struct TtyGuard {
    config: TerminalHostConfig,
    kitty_enabled: bool,
    origin_row: u16,
    viewport_rows: u16,
}

impl TtyGuard {
    fn enter(config: TerminalHostConfig) -> io::Result<(Self, u16, u16)> {
        terminal::enable_raw_mode()?;
        let (term_cols, term_rows) = terminal::size().inspect_err(|_| {
            let _ = terminal::disable_raw_mode();
        })?;

        let mut stdout = io::stdout();
        let (origin_row, viewport_rows) = match config.viewport {
            TerminalViewportMode::AlternateScreen => {
                if let Err(err) = execute!(
                    stdout,
                    terminal::EnterAlternateScreen,
                    terminal::Clear(terminal::ClearType::All),
                    cursor::Hide
                ) {
                    let _ = terminal::disable_raw_mode();
                    return Err(err);
                }
                (0, term_rows)
            }
            TerminalViewportMode::Inline { height } => {
                let h = height.clamp(1, term_rows.max(1));
                let cur_row = cursor::position().map(|(_, r)| r).unwrap_or(0);
                // Reserve `h` lines in place so existing scrollback stays intact.
                let needed_scroll = (cur_row.saturating_add(h)).saturating_sub(term_rows);
                if needed_scroll > 0 {
                    let _ = execute!(stdout, terminal::ScrollUp(needed_scroll));
                }
                let origin = cur_row.saturating_sub(needed_scroll);
                if let Err(err) = execute!(stdout, cursor::Hide) {
                    let _ = terminal::disable_raw_mode();
                    return Err(err);
                }
                (origin, h)
            }
        };

        if config.mouse_capture {
            let _ = execute!(stdout, event::EnableMouseCapture);
        }
        if config.bracketed_paste {
            let _ = execute!(stdout, event::EnableBracketedPaste);
        }

        let kitty_enabled = if config.kitty_keyboard {
            execute!(
                stdout,
                PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
            )
            .is_ok()
        } else {
            false
        };

        Ok((
            Self {
                config,
                kitty_enabled,
                origin_row,
                viewport_rows,
            },
            term_cols,
            viewport_rows,
        ))
    }
}

impl Drop for TtyGuard {
    fn drop(&mut self) {
        let mut stdout = io::stdout();
        let _ = stdout.write_all(ANSI_CURSOR_STYLE_RESET.as_bytes());
        if self.kitty_enabled {
            let _ = execute!(stdout, PopKeyboardEnhancementFlags);
        }
        if self.config.bracketed_paste {
            let _ = execute!(stdout, event::DisableBracketedPaste);
        }
        if self.config.mouse_capture {
            let _ = execute!(stdout, event::DisableMouseCapture);
        }
        match self.config.viewport {
            TerminalViewportMode::AlternateScreen => {
                let _ = execute!(stdout, cursor::Show, terminal::LeaveAlternateScreen);
            }
            TerminalViewportMode::Inline { .. } => {
                let end_row = self.origin_row.saturating_add(self.viewport_rows);
                let _ = execute!(stdout, cursor::MoveTo(0, end_row), cursor::Show);
                let _ = stdout.write_all(b"\r\n");
            }
        }
        let _ = stdout.flush();
        let _ = terminal::disable_raw_mode();
    }
}

/// Interactive TTY host backed by `crossterm` with differential ANSI flushes, DEC Mode 2026
/// synchronized output, hardware cursor positioning, runtime clock ticking, and inline viewports.
pub struct TerminalHost;

impl TerminalHost {
    /// Runs an interactive terminal loop with [`TerminalHostConfig::default`].
    pub fn run<C: Component>(root: C) -> io::Result<()> {
        Self::run_with_config(root, TerminalHostConfig::default())
    }

    /// Runs an interactive terminal loop with custom [`TerminalHostConfig`].
    pub fn run_with_config<C: Component>(root: C, config: TerminalHostConfig) -> io::Result<()> {
        let (_tx, rx) = mpsc::channel::<()>();
        Self::run_with_wakeup_and_config(root, rx, || false, config)
    }

    /// Runs the interactive terminal loop while polling `wakeup_rx` for external state updates.
    pub fn run_with_wakeup<C, F>(
        root: C,
        wakeup_rx: mpsc::Receiver<()>,
        on_external_wake: F,
    ) -> io::Result<()>
    where
        C: Component,
        F: FnMut() -> bool,
    {
        Self::run_with_wakeup_and_config(
            root,
            wakeup_rx,
            on_external_wake,
            TerminalHostConfig::default(),
        )
    }

    /// Runs the interactive terminal loop with external wakeups and explicit [`TerminalHostConfig`].
    pub fn run_with_wakeup_and_config<C, F>(
        root: C,
        wakeup_rx: mpsc::Receiver<()>,
        mut on_external_wake: F,
        config: TerminalHostConfig,
    ) -> io::Result<()>
    where
        C: Component,
        F: FnMut() -> bool,
    {
        let (mut guard, cols, rows) = TtyGuard::enter(config)?;
        let mut app = TerminalApp::new(root, cols, rows, TerminalColorMode::detect_from_env());
        app.focus_next();

        let started_at = Instant::now();
        let mut stdout = io::stdout();
        write_diff_frame(&mut stdout, &mut app, guard.origin_row, config)?;

        loop {
            let mut woke = false;
            while wakeup_rx.try_recv().is_ok() {
                woke = true;
            }
            if woke && on_external_wake() && app.flush_frame() {
                write_diff_frame(&mut stdout, &mut app, guard.origin_row, config)?;
            }

            if app.drain_ui_tasks() {
                write_diff_frame(&mut stdout, &mut app, guard.origin_row, config)?;
            }

            if app.advance_time(started_at.elapsed()) {
                write_diff_frame(&mut stdout, &mut app, guard.origin_row, config)?;
            }

            let poll_timeout = compute_poll_timeout(&app, started_at.elapsed());
            if !event::poll(poll_timeout)? {
                continue;
            }
            let raw_event = event::read()?;
            let Some(raw_input) = map_crossterm_event(raw_event) else {
                continue;
            };
            let Some(input) = translate_input_for_viewport(raw_input, &mut guard, config.viewport)
            else {
                continue;
            };

            if is_ctrl_c(&input) {
                break;
            }
            if is_escape(&input) && config.exit_policy == TerminalExitPolicy::CtrlCOrEsc {
                break;
            }

            let was_resize = matches!(input, TerminalInput::Resize { .. });
            let is_esc = is_escape(&input);
            let outcome = app.handle_input_with_outcome(input);

            if is_esc
                && config.exit_policy == TerminalExitPolicy::CtrlCOrUnhandledEsc
                && !outcome.handled
            {
                break;
            }

            if was_resize && config.viewport == TerminalViewportMode::AlternateScreen {
                let _ = execute!(stdout, terminal::Clear(terminal::ClearType::All));
                app.renderer_mut().invalidate_diff();
            }
            if outcome.rendered {
                write_diff_frame(&mut stdout, &mut app, guard.origin_row, config)?;
            }
        }

        Ok(())
    }
}

fn translate_input_for_viewport(
    input: TerminalInput,
    guard: &mut TtyGuard,
    viewport: TerminalViewportMode,
) -> Option<TerminalInput> {
    translate_input_for_inline_bounds(
        input,
        &mut guard.origin_row,
        &mut guard.viewport_rows,
        viewport,
    )
}

pub(super) fn translate_input_for_inline_bounds(
    input: TerminalInput,
    origin_row: &mut u16,
    viewport_rows: &mut u16,
    viewport: TerminalViewportMode,
) -> Option<TerminalInput> {
    let map_row = |row: u16, origin: u16, height: u16| -> Option<u16> {
        let end = origin.saturating_add(height);
        (row >= origin && row < end).then(|| row - origin)
    };
    match (viewport, input) {
        (TerminalViewportMode::Inline { height }, TerminalInput::Resize { cols, rows }) => {
            let clamped = height.clamp(1, rows.max(1));
            *origin_row = (*origin_row).min(rows.saturating_sub(clamped));
            *viewport_rows = clamped;
            Some(TerminalInput::Resize {
                cols,
                rows: clamped,
            })
        }
        (TerminalViewportMode::Inline { .. }, TerminalInput::Click { col, row, button }) => {
            map_row(row, *origin_row, *viewport_rows).map(|r| TerminalInput::Click {
                col,
                row: r,
                button,
            })
        }
        (TerminalViewportMode::Inline { .. }, TerminalInput::PointerUp { col, row, button }) => {
            map_row(row, *origin_row, *viewport_rows).map(|r| TerminalInput::PointerUp {
                col,
                row: r,
                button,
            })
        }
        (TerminalViewportMode::Inline { .. }, TerminalInput::PointerMove { col, row }) => {
            map_row(row, *origin_row, *viewport_rows)
                .map(|r| TerminalInput::PointerMove { col, row: r })
        }
        (
            TerminalViewportMode::Inline { .. },
            TerminalInput::ModifiedClick {
                col,
                row,
                button,
                modifiers,
            },
        ) => map_row(row, *origin_row, *viewport_rows).map(|r| TerminalInput::ModifiedClick {
            col,
            row: r,
            button,
            modifiers,
        }),
        (TerminalViewportMode::Inline { .. }, TerminalInput::Scroll { col, row, delta_y }) => {
            map_row(row, *origin_row, *viewport_rows).map(|r| TerminalInput::Scroll {
                col,
                row: r,
                delta_y,
            })
        }
        (
            TerminalViewportMode::Inline { .. },
            TerminalInput::ScrollHorizontal { col, row, delta_x },
        ) => map_row(row, *origin_row, *viewport_rows).map(|r| TerminalInput::ScrollHorizontal {
            col,
            row: r,
            delta_x,
        }),
        (_, other) => Some(other),
    }
}

fn compute_poll_timeout(app: &TerminalApp, elapsed: Duration) -> Duration {
    match app.next_deadline() {
        Some(deadline) => deadline.saturating_sub(elapsed).min(MAX_POLL_INTERVAL),
        None => MAX_POLL_INTERVAL,
    }
}

pub(super) fn is_ctrl_c(input: &TerminalInput) -> bool {
    matches!(
        input,
        TerminalInput::Key {
            key: Key::Character(ch),
            modifiers,
        } if modifiers.ctrl && ch.eq_ignore_ascii_case("c")
    )
}

pub(super) fn is_escape(input: &TerminalInput) -> bool {
    matches!(
        input,
        TerminalInput::Key {
            key: Key::Escape,
            ..
        }
    )
}

pub(super) fn write_diff_frame(
    out: &mut impl Write,
    app: &mut TerminalApp,
    origin_row: u16,
    config: TerminalHostConfig,
) -> io::Result<()> {
    let payload = if config.hardware_cursor {
        app.flush_ansi_diff_at_origin(origin_row, config.synchronized_output)
    } else {
        let mut s = app.flush_ansi_diff_at_origin(origin_row, config.synchronized_output);
        if app.cursor().is_some() {
            s.push_str("\x1b[?25l");
        }
        s
    };
    if payload.is_empty() {
        return Ok(());
    }
    out.write_all(payload.as_bytes())?;
    out.flush()
}
