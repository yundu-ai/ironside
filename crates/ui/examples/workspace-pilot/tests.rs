use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use ironside_core::agent::{
    ActionRequest, Actor, ApprovalDecision, ApprovalStatus, DispatchOutcome,
};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::text::TextEditor;
use ironside_kernel::{AgentKernel, KernelHandle, replay_action_log_ndjson};
use ironside_widget::UiTestHarness;
use serde_json::json;

use crate::kernel_app::{WorkspacePilotKernelApp, pilot_default_kernel_config};
use crate::parse_args;
use crate::scanner::{build_markdown_report, read_file_preview, scan_workspace, search_workspace};
use crate::state::{PilotState, PilotTab};
use crate::view::PilotRoot;

fn make_temp_workspace(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ironside-pilot-test-{tag}-{nanos}"));
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("target")).unwrap();

    fs::write(
        dir.join("src/main.rs"),
        "fn main() {\n    println!(\"hello workspace pilot\");\n}\n",
    )
    .unwrap();
    let big_file: String = (1..=620)
        .map(|i| format!("pub fn line_{i}() -> usize {{ {i} }}\n"))
        .collect();
    fs::write(dir.join("src/oversized.rs"), big_file).unwrap();
    fs::write(
        dir.join("README.md"),
        "# Sample Project\n\nIronside test.\n",
    )
    .unwrap();
    fs::write(dir.join("target/cache.bin"), vec![0u8, 1, 2, 3, 4]).unwrap();
    dir
}

#[test]
fn scans_real_workspace_detects_oversized_and_cache_and_searches() {
    let root = make_temp_workspace("scan");
    let snap = scan_workspace(&root, false);

    assert_eq!(snap.files.len(), 3);
    assert_eq!(snap.oversized_count(500), 1);
    assert!(
        snap.cleanup_candidates
            .iter()
            .any(|c| c.rel_path == "target")
    );
    assert!(snap.languages.iter().any(|l| l.language == "Rust"));

    let hits = search_workspace(&root, &snap.files, "workspace pilot", false, Some("Rust"));
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].rel_path, "src/main.rs");
    assert_eq!(hits[0].line_number, 2);

    let preview = read_file_preview(&root, "src/main.rs");
    assert!(preview.contains("hello workspace pilot"));

    let md = build_markdown_report(&snap, 500, &["target".to_string()]);
    assert!(md.contains("src/oversized.rs"));
    assert!(md.contains("target"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn agent_destructive_cleanup_requires_approval_and_replays_deterministically() {
    let root = make_temp_workspace("kernel");
    let snap = scan_workspace(&root, false);

    let kernel = AgentKernel::mount_with_config(
        WorkspacePilotKernelApp::new(snap.clone(), 500),
        pilot_default_kernel_config(),
    )
    .expect("mount");
    let handle = KernelHandle::local(kernel);

    // Agent can queue cleanup targets (`Write`).
    let queued = handle
        .dispatch(ActionRequest::new(
            Actor::agent("janitor"),
            "pilot.queue_cleanup",
            json!({ "path": "target" }),
        ))
        .wait()
        .expect("queue");
    assert!(matches!(queued, DispatchOutcome::Applied(_)));

    // Destructive cleanup by agent must park for human Approval.
    let pending = handle
        .dispatch(ActionRequest::new(
            Actor::agent("janitor"),
            "pilot.execute_cleanup",
            json!({ "reason": "clean target cache" }),
        ))
        .wait()
        .expect("pending");
    let approval_id = match pending {
        DispatchOutcome::PendingApproval(rec) => {
            assert_eq!(rec.status, ApprovalStatus::Pending);
            rec.id
        }
        other => panic!("expected PendingApproval, got {other:?}"),
    };

    // Human approves and executes.
    handle
        .decide_approval(
            approval_id,
            Actor::human("reviewer"),
            ApprovalDecision::Approve {
                reason: Some("looks safe".into()),
            },
        )
        .wait()
        .expect("approve");

    let ndjson = handle.export_action_log_ndjson().wait().expect("ndjson");
    let replayed = replay_action_log_ndjson(
        WorkspacePilotKernelApp::new(snap, 500),
        pilot_default_kernel_config(),
        &ndjson,
    )
    .expect("replay");
    assert_eq!(replayed.revision(), handle.snapshot().wait().revision);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn ui_harness_renders_workbench_tabs_search_and_approval_flow() {
    let root = make_temp_workspace("ui");
    let snap = scan_workspace(&root, false);
    let kernel = AgentKernel::mount_with_config(
        WorkspacePilotKernelApp::new(snap.clone(), 500),
        pilot_default_kernel_config(),
    )
    .expect("mount");
    let handle = KernelHandle::local(kernel);
    let state = PilotState::new(root.clone(), snap, 500, handle, None);

    let mut harness = UiTestHarness::mount(
        PilotRoot {
            state: std::rc::Rc::clone(&state),
            table_height: 600.0,
        },
        Size::new(1280.0, 800.0),
    );
    let texts = harness.rendered_texts();
    assert!(texts.iter().any(|t| t.contains("Workspace Pilot")));
    assert!(texts.iter().any(|t| t.contains("src/oversized.rs")));

    // Full-text search tab.
    state.active_tab.set(PilotTab::Search);
    state
        .search_editor
        .set(TextEditor::with_text("hello workspace pilot"));
    state.run_search();
    harness.update();
    assert!(
        harness
            .rendered_texts()
            .iter()
            .any(|t| t.contains("src/main.rs:2"))
    );

    // Trigger Agent cleanup approval and verify Approvals console shows pending record.
    state.request_agent_cleanup_approval();
    harness.update();
    assert_eq!(state.pending_approval_count(), 1);
    assert!(
        harness
            .rendered_texts()
            .iter()
            .any(|t| t.contains("批准执行"))
    );

    // Modal report view.
    let _ = state.generate_report();
    state.report_modal_open.set(true);
    harness.update();
    assert!(harness.runtime().has_modal_overlay());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn flagship_dock_streaming_markdown_rich_text_edit_lease_and_replay_work_end_to_end() {
    let root = make_temp_workspace("flagship");
    let snap = scan_workspace(&root, false);
    let kernel = AgentKernel::mount_with_config(
        WorkspacePilotKernelApp::new(snap.clone(), 500),
        pilot_default_kernel_config(),
    )
    .expect("mount");
    let handle = KernelHandle::local(kernel);
    let state = PilotState::new(root.clone(), snap, 500, handle, None);

    let mut harness = UiTestHarness::mount(
        PilotRoot {
            state: std::rc::Rc::clone(&state),
            table_height: 600.0,
        },
        Size::new(1320.0, 820.0),
    );

    // 1. StreamingMarkdownView & governance status bar emit real native DrawCall::RichText spans.
    let scene = harness.scene();
    let rich_spans: Vec<_> = scene
        .draw_calls
        .iter()
        .filter_map(|c| match c {
            DrawCall::RichText { spans, .. } => Some(spans),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(rich_spans.iter().any(|s| s.style.bold));
    assert!(rich_spans.iter().any(|s| s.style.italic));
    assert!(rich_spans.iter().any(|s| s.style.strikethrough));
    assert!(rich_spans.iter().any(|s| s.style.monospace));

    // 2. Human toggles EditLease lock on `pilot/cleanup` and sees live status update.
    state.toggle_cleanup_lease();
    harness.update();
    assert_eq!(state.active_leases.get().len(), 1);
    assert!(
        harness
            .rendered_texts()
            .iter()
            .any(|t| t.contains("EditLease: pilot/cleanup"))
    );
    state.toggle_cleanup_lease();
    harness.update();
    assert!(state.active_leases.get().is_empty());

    // 3. Agent cleanup proposal -> inline approval -> approve -> verify deterministic replay.
    state.request_agent_cleanup_approval();
    harness.update();
    let pending_id = state
        .approvals
        .get()
        .iter()
        .find(|a| a.status == ApprovalStatus::Pending)
        .expect("pending approval")
        .id;
    state.decide_approval(pending_id, true);
    state.verify_time_travel_replay();
    harness.update();
    assert!(state.last_replay_status.get().contains("100% 一致"));
    assert!(!state.last_exported_ndjson.get().is_empty());

    // 4. CLI mode flags parse cleanly.
    let opts = parse_args(&[
        "workspace-pilot".into(),
        "--gpu".into(),
        "--replay".into(),
        "demo.ndjson".into(),
    ])
    .expect("parse args");
    assert!(opts.gpu);
    assert_eq!(opts.replay.as_deref(), Some("demo.ndjson"));

    let _ = fs::remove_dir_all(&root);
}
