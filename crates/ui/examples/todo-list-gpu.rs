//! Desktop GPU interactive Todo List example reusing the shared `TodoApp` component.
//!
//! Run: `cargo run -p ironside-ui --example todo-list-gpu --locked`

use ironside_ui::todo_app::{TodoApp, TodoMetrics};
use ironside_ui::{WindowConfig, WinitHost};

fn main() -> Result<(), ironside_ui::Error> {
    WinitHost::run(
        WindowConfig {
            title: "Ironside Todo List (GPU)".to_string(),
            width: 720,
            height: 520,
            resizable: true,
        },
        TodoApp::with_sample_items().with_metrics(TodoMetrics::desktop()),
    )
}
