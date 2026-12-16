//! Terminal interactive Todo List example.
//!
//! Run: `cargo run -p ironside-ui --example todo-list --locked`

use ironside_ui::TerminalHost;
use ironside_ui::todo_app::TodoApp;

fn main() -> std::io::Result<()> {
    TerminalHost::run(TodoApp::with_sample_items())
}
