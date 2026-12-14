//! Ironside 独立 Terminal Cell Renderer
//!
//! 提供零 TTY 依赖的纯内存二维 [`CellBuffer`]、中文宽字符宽度计算、
//! 三档终端颜色编码、面向布局引擎的 [`TerminalTextMeasurer`] 以及消费统一
//! `RenderScene` 的 [`TerminalRenderer`]。

mod cell;
mod color;
mod measurer;
mod renderer;

pub use cell::{Cell, CellBuffer, CellRect};
pub use color::{ANSI_RESET, TerminalColorMode, encode_bg, encode_fg};
pub use measurer::TerminalTextMeasurer;
pub use renderer::TerminalRenderer;
