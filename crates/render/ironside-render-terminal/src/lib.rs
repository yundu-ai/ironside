//! Ironside 独立 Terminal Cell Renderer
//!
//! 提供零 TTY 依赖的纯内存二维 [`CellBuffer`]、中文宽字符宽度计算、
//! 三档终端颜色编码以及面向布局引擎的 [`TerminalTextMeasurer`]。

mod cell;
mod color;
mod measurer;

pub use cell::{Cell, CellBuffer, CellRect};
pub use color::{ANSI_RESET, TerminalColorMode, encode_bg, encode_fg};
pub use measurer::TerminalTextMeasurer;
