//! Download-manager acceptance example (ADM adoption, phase 6). Fictional data only.
//!
//! - default: desktop GPU window (tray, `rfd` folder picker, file drag-and-drop, close-to-tray)
//! - `--terminal`: same UI degraded to the terminal renderer
//! - `--json observe`: prints the semantic tree as the headless CLI envelope and exits

mod desktop;
mod headless;
mod model;
mod state;
mod view;

#[cfg(test)]
mod tests;

use std::process::ExitCode;
use std::rc::Rc;

use state::AppState;
use view::Root;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--terminal") {
        return headless::run_terminal();
    }
    if args.iter().any(|a| a == "--json" || a == "observe") {
        return headless::run_cli(&args);
    }
    desktop::run()
}

pub fn new_root(state: &Rc<AppState>, rows_visible: f32) -> Root {
    Root {
        state: Rc::clone(state),
        rows_visible,
    }
}
