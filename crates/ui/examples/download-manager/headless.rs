//! Terminal degradation and `--json observe` through the pure-component `WidgetSurfaceApp`.

use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::agent::{
    ActionRisk, ActorKind, ActorSelector, CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::SemanticKey;
use ironside_engine::runtime::Runtime;
use ironside_kernel::{AgentKernel, KernelAppMetadata, KernelConfig, KernelHandle};
use ironside_protocol::cli::{CliReplaySummary, execute_cli};
use ironside_ui::TerminalHost;
use ironside_widget::{WidgetSurfaceApp, WidgetSurfaceBridge, WidgetSurfaceQueue};

use crate::state::AppState;

/// Runs the same component tree in the terminal renderer (Esc / Ctrl+C exits).
pub fn run_terminal() -> ExitCode {
    let state = AppState::new(None);
    let state_tick = Rc::clone(&state);
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    // 1 Hz refresh: the terminal loop polls the wakeup channel every 16 ms.
    let _ticker = std::thread::spawn(move || {
        while tx.send(()).is_ok() {
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    let root = crate::new_root(&state, 14.0);
    match TerminalHost::run_with_wakeup(root, rx, move || {
        state_tick.tick();
        true
    }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("terminal host error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Mounts the UI headlessly, projects its `SemanticTree` into an `AgentKernel`, and executes the
/// standard CLI (`--json observe`, `--json actions`, ...).
pub fn run_cli(args: &[String]) -> ExitCode {
    let state = AppState::new(None);
    let mut runtime = Runtime::new();
    runtime.mount(crate::new_root(&state, 14.0));

    let queue = WidgetSurfaceQueue::new();
    let root_key = SemanticKey::new("dm").expect("valid key");
    let app = WidgetSurfaceApp::new(
        KernelAppMetadata::new("ironside.download-manager", "Download Manager", "0.1.0"),
        root_key.clone(),
        "Download Manager",
        queue.clone(),
    )
    .expect("surface app");
    let policy = CapabilityPolicy::human_and_system_default().with_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("widget.*")
        .with_max_risk(ActionRisk::Write),
    );
    let kernel = AgentKernel::mount_with_config(app, KernelConfig::default().with_policy(policy))
        .expect("mount kernel");
    let handle = KernelHandle::local(kernel);
    let mut bridge = WidgetSurfaceBridge::new(handle.clone(), queue, root_key, "Download Manager");
    if let Err(err) = bridge.sync_from_runtime(&runtime) {
        eprintln!("projection failed: {err}");
        return ExitCode::FAILURE;
    }

    // Drop a leading `--json` so `execute_cli` sees `--json observe` as documented.
    let mut argv = vec!["download-manager".to_string()];
    argv.extend(args.iter().skip(1).filter(|a| *a != "--terminal").cloned());
    type ReplayFn = fn(&str) -> Result<CliReplaySummary, String>;
    let no_replay: Option<ReplayFn> = None;
    let exit = execute_cli(
        argv,
        &handle,
        no_replay,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    ExitCode::from(exit.code())
}
