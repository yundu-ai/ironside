//! Ironside 独立 Terminal Cell Renderer
//!
//! 提供零 TTY 依赖的纯内存二维 [`CellBuffer`]、中文宽字符宽度计算、
//! 三档终端颜色编码、面向布局引擎的 [`TerminalTextMeasurer`]、消费统一
//! `RenderScene` 的 [`TerminalRenderer`]，以及离线协调器 [`TerminalApp`] 与
//! 基于 `crossterm` 的终端宿主 [`TerminalHost`]。

mod cell;
mod color;
mod host;
mod measurer;
mod renderer;

pub use cell::{Cell, CellBuffer, CellRect};
pub use color::{ANSI_RESET, TerminalColorMode, encode_bg, encode_fg};
pub use host::{TerminalApp, TerminalHost, TerminalInput, map_crossterm_event};
pub use measurer::TerminalTextMeasurer;
pub use renderer::TerminalRenderer;
