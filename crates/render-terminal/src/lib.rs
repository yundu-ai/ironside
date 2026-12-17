//! Terminal cell renderer and host for Ironside.
//!
//! Provides an in-memory, TTY-free [`CellBuffer`] with wide-character invariants,
//! 16/256/TrueColor ANSI SGR encoding, [`TerminalTextMeasurer`], [`TerminalRenderer`],
//! the offline [`TerminalApp`] coordinator, and the `crossterm`-backed [`TerminalHost`].

mod cell;
mod color;
mod host;
mod measurer;
mod renderer;

pub use cell::{Cell, CellBuffer, CellRect};
pub use color::{ANSI_RESET, TerminalColorMode, encode_bg, encode_fg};
pub use host::{TerminalApp, TerminalInput};
#[cfg(not(target_arch = "wasm32"))]
pub use host::{TerminalHost, map_crossterm_event};
pub use measurer::TerminalTextMeasurer;
pub use renderer::TerminalRenderer;
