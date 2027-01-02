use std::fs;
use std::sync::Arc;
use std::time::Duration;

use ironside_core::component::{Key, Modifiers, ScrollDelta};
use ironside_core::geometry::Size;
use ironside_devtools::{
    HarnessConfig, Locator, TestHarness, TraceAction, UI_TRACE_FORMAT_VERSION, UiInteractionTrace,
};
use ironside_engine::runtime::{DisplayRefreshRate, MemoryClipboard};

use crate::fixtures::{
    PlaygroundApp, PlaygroundState, TaskKernelApp, kernel_config_with_destructive_approval,
    temp_trace_path,
};

// ===========================================================================
// Fixture 6: Deterministic Trace Record, Disk Persistence & One-Call Replay
// ===========================================================================

#[test]
fn e2e_deterministic_trace_serialization_and_headless_replay() {
    // Part A: Pure-Component rich interaction trace record -> save -> replay -> exact digest match.
    let cb_a = Arc::new(MemoryClipboard::new());
    let state_a = PlaygroundState::new(Arc::clone(&cb_a));
    let mut harness_a = TestHarness::mount_with_config(
        PlaygroundApp {
            state: state_a.clone(),
        },
        HarnessConfig::desktop(640.0, 480.0).with_clipboard(cb_a),
    );

    harness_a.set_display_refresh_rate(DisplayRefreshRate::Hz120);
    harness_a.click("play/input").expect("click input");
    harness_a.type_text("Alpha ").expect("type text");
    harness_a
        .ime_preedit("linshi", Some((0, 6)))
        .expect("preedit");
    harness_a.ime_cancel().expect("cancel preedit");
    harness_a
        .ime_compose("zhongwen", "中文")
        .expect("commit CJK");
    harness_a.advance(Duration::from_millis(45));
    harness_a
        .click(Locator::label("Submit"))
        .expect("click submit");
    harness_a
        .click(Locator::label("Accept Terms"))
        .expect("toggle terms");
    harness_a.double_click("play/canvas").expect("double click");
    harness_a
        .drag_between("play/canvas", "play/submit", 4)
        .expect("drag between");
    harness_a
        .scroll("play/list", ScrollDelta::Pixels(0.0, 64.0))
        .expect("scroll list");
    harness_a.pinch("play/canvas", 0.2).expect("pinch");
    harness_a.resize(Size::new(700.0, 500.0));
    harness_a.advance(Duration::from_millis(30));

    let trace_path = temp_trace_path("playground_replay");
    harness_a.save_trace(&trace_path).expect("save trace file");
    let trace_json = harness_a.export_trace_json().expect("export json");

    let parsed = UiInteractionTrace::from_json(&trace_json).expect("parse trace json");
    assert_eq!(parsed.version, UI_TRACE_FORMAT_VERSION);
    assert!(
        parsed
            .actions
            .iter()
            .any(|a| matches!(a, TraceAction::ImeCommit { text } if text == "中文"))
    );

    // Replay from disk into fresh harness_b and from JSON into fresh harness_c.
    let cb_b = Arc::new(MemoryClipboard::new());
    let state_b = PlaygroundState::new(Arc::clone(&cb_b));
    let mut harness_b = TestHarness::mount_with_config(
        PlaygroundApp {
            state: state_b.clone(),
        },
        HarnessConfig::desktop(640.0, 480.0).with_clipboard(cb_b),
    );
    let report_b = harness_b
        .replay_trace_file(&trace_path)
        .expect("replay trace file");
    assert_eq!(report_b.actions_replayed, parsed.actions.len());
    assert_eq!(report_b.final_clock, harness_a.now());
    assert_eq!(
        harness_b.trace().actions.len(),
        0,
        "replay must not pollute recorder"
    );

    let cb_c = Arc::new(MemoryClipboard::new());
    let state_c = PlaygroundState::new(Arc::clone(&cb_c));
    let mut harness_c = TestHarness::mount_with_config(
        PlaygroundApp {
            state: state_c.clone(),
        },
        HarnessConfig::desktop(640.0, 480.0).with_clipboard(cb_c),
    );
    let report_c = harness_c
        .replay_trace_json(&trace_json)
        .expect("replay trace json");
    assert_eq!(report_c, report_b);

    let digest_a = harness_a.digest().expect("digest a");
    let digest_b = harness_b.digest().expect("digest b");
    let digest_c = harness_c.digest().expect("digest c");
    assert_eq!(
        digest_b, digest_a,
        "disk trace replay must match bit-for-bit"
    );
    assert_eq!(
        digest_c, digest_a,
        "JSON trace replay must match bit-for-bit"
    );
    assert_eq!(state_b.submitted.get(), "Alpha 中文");
    assert_eq!(state_c.submitted.get(), "Alpha 中文");
    assert_eq!(
        state_b.telemetry.borrow().double_clicks,
        state_a.telemetry.borrow().double_clicks
    );

    let _ = fs::remove_dir_all(trace_path.parent().expect("temp parent"));

    // Part B: KernelApp trace replay reproduces exact Revision, ActionLog, A11y, and pixels.
    let mut k_a = TestHarness::mount_kernel_app(
        TaskKernelApp::default(),
        kernel_config_with_destructive_approval(),
        HarnessConfig::desktop(680.0, 420.0),
    )
    .expect("mount kernel A");
    k_a.click("tasks/input").expect("focus input");
    k_a.type_text("Task One").expect("type first");
    k_a.press_key(Key::Enter, Modifiers::default())
        .expect("submit first");
    k_a.advance(Duration::from_millis(50));
    k_a.ime_compose("dier", "第二项").expect("commit second");
    k_a.press_key(Key::Enter, Modifiers::default())
        .expect("submit second");
    k_a.sync_kernel().expect("sync kernel A");

    let k_trace_json = k_a.export_trace_json().expect("export kernel trace");

    let mut k_b = TestHarness::mount_kernel_app(
        TaskKernelApp::default(),
        kernel_config_with_destructive_approval(),
        HarnessConfig::desktop(680.0, 420.0),
    )
    .expect("mount kernel B");
    let k_report = k_b
        .replay_trace_json(&k_trace_json)
        .expect("replay kernel trace");
    assert_eq!(k_report.final_clock, k_a.now());

    assert_eq!(
        k_b.digest().expect("k_b digest"),
        k_a.digest().expect("k_a digest")
    );
    let log_a: Vec<String> = k_a
        .action_log()
        .expect("log A")
        .into_iter()
        .map(|e| e.action)
        .collect();
    let log_b: Vec<String> = k_b
        .action_log()
        .expect("log B")
        .into_iter()
        .map(|e| e.action)
        .collect();
    assert_eq!(log_b, log_a);
    assert_eq!(log_b, vec!["task.add", "task.add"]);
}
