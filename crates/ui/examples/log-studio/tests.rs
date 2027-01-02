use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use ironside_core::agent::{
    ActionRequest, Actor, ApprovalDecision, ApprovalStatus, DispatchOutcome,
};
use ironside_core::geometry::Size;
use ironside_core::text::TextEditor;
use ironside_kernel::{AgentKernel, KernelHandle, replay_action_log_ndjson};
use ironside_widget::UiTestHarness;
use serde_json::json;

use crate::kernel_app::{LogStudioKernelApp, studio_default_kernel_config};
use crate::parser::{
    LogLevel, TailCursor, compute_stats, ensure_live_sample_log, export_incident_markdown,
    json_to_tree_nodes, parse_log_line,
};
use crate::state::StudioState;
use crate::view::StudioRoot;

fn temp_log_path(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("ironside-log-studio-{tag}-{nanos}.ndjson"))
}

#[test]
fn parses_json_action_log_and_plain_text_lines_and_builds_json_tree() {
    let plain = parse_log_line(
        1,
        "2026-12-20T09:00:04Z WARN [render.gpu] Swapchain rebuilt",
    );
    assert_eq!(plain.level, LogLevel::Warn);
    assert_eq!(plain.source, "render.gpu");

    let json_line = parse_log_line(
        2,
        r#"{"timestamp":"2026-12-20T09:00:09Z","level":"ERROR","target":"http","message":"broken pipe","meta":{"retry":3}}"#,
    );
    assert_eq!(json_line.level, LogLevel::Error);
    assert_eq!(json_line.source, "http");
    let tree = json_to_tree_nodes(json_line.json_fields.as_ref().unwrap());
    assert!(tree.iter().any(|n| n.id == "meta" && n.is_branch()));

    let action_line = parse_log_line(
        3,
        r#"{"seq":7,"revision_before":4,"revision_after":5,"tick":9,"actor":{"kind":"agent","id":"bot"},"action":"deploy.run","outcome":{"status":"pending_approval"}}"#,
    );
    let meta = action_line.action_meta.expect("action audit meta");
    assert_eq!(meta.seq, 7);
    assert_eq!(meta.revision_after, 5);
    assert_eq!(action_line.level, LogLevel::Warn);
}

#[test]
fn live_tail_cursor_reads_appended_lines_incrementally_and_exports_postmortem() {
    let path = temp_log_path("tail");
    ensure_live_sample_log(&path).expect("seed log");

    let mut cursor = TailCursor::default();
    let initial = cursor.read_initial(&path).expect("initial");
    assert_eq!(initial.len(), 10);
    assert!(cursor.read_delta(&path).expect("no delta").is_empty());

    {
        let mut f = OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(
            f,
            r#"{{"timestamp":"2026-12-20T09:01:00Z","level":"ERROR","target":"tail.test","message":"fresh error line"}}"#
        )
        .unwrap();
    }

    let delta = cursor.read_delta(&path).expect("delta");
    assert_eq!(delta.len(), 1);
    assert_eq!(delta[0].line_no, 11);
    assert_eq!(delta[0].level, LogLevel::Error);

    let mut all = initial;
    all.extend(delta);
    let stats = compute_stats(&all);
    assert_eq!(stats.total, 11);
    assert_eq!(stats.action_entries, 3);

    let mut bms = BTreeMap::new();
    bms.insert(11, "确认此处为下游超时引发".to_string());
    let md = export_incident_markdown("live.ndjson", &all, &bms);
    assert!(md.contains("fresh error line"));
    assert!(md.contains("确认此处为下游超时引发"));

    let _ = fs::remove_file(&path);
}

#[test]
fn agent_clear_bookmarks_requires_human_approval_and_replays() {
    let path = temp_log_path("kernel");
    ensure_live_sample_log(&path).expect("seed");
    let mut cursor = TailCursor::default();
    let entries = cursor.read_initial(&path).expect("load");

    let kernel = AgentKernel::mount_with_config(
        LogStudioKernelApp::new("sample.ndjson".into(), entries.clone()),
        studio_default_kernel_config(),
    )
    .expect("mount");
    let handle = KernelHandle::local(kernel);

    handle
        .dispatch(ActionRequest::new(
            Actor::agent("triage-bot"),
            "log.bookmark_line",
            json!({ "line_no": 6, "note": "SSE broken pipe" }),
        ))
        .wait()
        .expect("bookmark");

    let pending = handle
        .dispatch(ActionRequest::new(
            Actor::agent("triage-bot"),
            "log.clear_bookmarks",
            json!({}),
        ))
        .wait()
        .expect("clear pending");
    let id = match pending {
        DispatchOutcome::PendingApproval(rec) => {
            assert_eq!(rec.status, ApprovalStatus::Pending);
            rec.id
        }
        other => panic!("expected PendingApproval, got {other:?}"),
    };

    handle
        .decide_approval(
            id,
            Actor::human("lead"),
            ApprovalDecision::Approve { reason: None },
        )
        .wait()
        .expect("approve");

    let ndjson = handle.export_action_log_ndjson().wait().expect("ndjson");
    let replayed = replay_action_log_ndjson(
        LogStudioKernelApp::new("sample.ndjson".into(), entries),
        studio_default_kernel_config(),
        &ndjson,
    )
    .expect("replay");
    assert_eq!(replayed.revision(), handle.snapshot().wait().revision);

    let _ = fs::remove_file(&path);
}

#[test]
fn ui_harness_renders_log_table_json_tree_live_probe_and_postmortem_modal() {
    let path = temp_log_path("ui");
    ensure_live_sample_log(&path).expect("seed");
    let mut cursor = TailCursor::default();
    let entries = cursor.read_initial(&path).expect("load");

    let kernel = AgentKernel::mount_with_config(
        LogStudioKernelApp::new(path.display().to_string(), entries.clone()),
        studio_default_kernel_config(),
    )
    .expect("mount");
    let handle = KernelHandle::local(kernel);
    let state = StudioState::new(path.clone(), entries, cursor, handle, None);

    let mut harness = UiTestHarness::mount(
        StudioRoot {
            state: Rc::clone(&state),
            table_height: 600.0,
        },
        Size::new(1320.0, 800.0),
    );
    let texts = harness.rendered_texts();
    assert!(texts.iter().any(|t| t.contains("Log Studio")));
    assert!(texts.iter().any(|t| t.contains("ERROR")));

    // Append real line via live probe and verify Live Tail picks it up.
    state.append_live_probe_line();
    harness.update();
    assert_eq!(state.entries.get().len(), 11);

    // Bookmark line 6 with a forensic note and verify modal report overlay.
    state.inspect_line(6);
    state
        .note_editor
        .set(TextEditor::with_text("定位到 SSE 断连"));
    state.save_bookmark_note();
    let md = state.generate_incident_report();
    assert!(md.contains("定位到 SSE 断连"));

    state.report_modal_open.set(true);
    harness.update();
    assert!(harness.runtime().has_modal_overlay());

    let _ = fs::remove_file(&path);
}
