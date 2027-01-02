//! Terminal cell renderer and host for Ironside.
//!
//! Provides an in-memory, TTY-free [`CellBuffer`] with wide-character invariants, SGR text
//! modifiers, Porter-Duff alpha compositing, 16/256/TrueColor ANSI encoding, DEC Mode 2026
//! synchronized double-buffered diff flushes, hardware cursor placement, [`TerminalTextMeasurer`],
//! [`TerminalRenderer`], the offline [`TerminalApp`] coordinator, and the `crossterm`-backed
//! [`TerminalHost`] (supporting both alternate-screen and inline viewport modes).
//!
//! **Stability Tier:** Tier 2 (0.x convergence toward 1.0 freeze — see `docs/STABILITY.md`).

mod cell;
mod color;
mod host;
mod measurer;
#[cfg(test)]
mod measurer_tests;
mod renderer;

pub use cell::{Cell, CellBuffer, CellPatch, CellRect};
pub use color::{
    ANSI_BSU, ANSI_CURSOR_STYLE_RESET, ANSI_ESU, ANSI_RESET, TerminalColorMode, encode_bg,
    encode_cursor_shape, encode_fg, encode_modifiers,
};
pub use host::{
    InputOutcome, TerminalApp, TerminalExitPolicy, TerminalHostConfig, TerminalInput,
    TerminalViewportMode,
};
#[cfg(not(target_arch = "wasm32"))]
pub use host::{TerminalHost, map_crossterm_event};
pub use measurer::{TerminalTextLayoutEngine, TerminalTextMeasurer};
pub use renderer::{TerminalCursor, TerminalRenderer};
