//! Ironside 终端交互式 Todo List 示例
//!
//! 在 macOS / Linux / Windows 终端运行：
//! `cargo run -p ironside-ui --example todo-list --locked`

use ironside_ui::TerminalHost;
use ironside_ui::todo_app::TodoApp;

fn main() -> std::io::Result<()> {
    TerminalHost::run(TodoApp::with_sample_items())
}
