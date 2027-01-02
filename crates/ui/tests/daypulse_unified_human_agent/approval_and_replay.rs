use ironside_core::agent::{
    ActionRequest, Actor, ActorKind, ApprovalDecision, ApprovalStatus, DispatchOutcome,
};
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;
use ironside_protocol::jsonrpc::{JSONRPC_VERSION, JsonRpcRequest};
use ironside_protocol::mcp::McpServerAdapter;
use ironside_ui::flagship::{DaypulseApp, DaypulseKernelApp};
use serde_json::json;

use super::{click_semantic_key, scene_texts, sync_layout};

#[test]
fn destructive_export_archive_requires_human_approval_for_agents_and_executes_after_approve() {
    let app = DaypulseApp::new();
    let handle = app.kernel_handle();
    let shared = app.shared_state();
    assert_eq!(shared.read().unwrap().export_count, 0);

    // 1. Direct Agent call to destructive `daypulse.export_archive` is held in PendingApproval.
    let outcome = handle
        .dispatch(ActionRequest::new(
            Actor::agent("export-bot"),
            "daypulse.export_archive",
            json!({}),
        ))
        .wait()
        .expect("dispatch export_archive");
    let approval = match outcome {
        DispatchOutcome::PendingApproval(record) => record,
        other => panic!("expected PendingApproval for agent export_archive, got {other:?}"),
    };
    assert_eq!(
        shared.read().unwrap().export_count,
        0,
        "archive must NOT be exported before human approval"
    );

    // 2. Human approves the pending request -> destructive action executes and returns stats.
    let resolution = handle
        .decide_approval(
            approval.id,
            Actor::human("owner"),
            ApprovalDecision::Approve { reason: None },
        )
        .wait()
        .expect("approve export");
    assert_eq!(resolution.approval.status, ApprovalStatus::Approved);
    let outcome = resolution
        .outcome
        .expect("approved destructive action must produce an outcome");
    assert_eq!(outcome.output["export_count"], json!(1));
    assert_eq!(outcome.output["archive_total"], json!(10_000));
    assert!(outcome.output["exported_sessions"].as_u64().unwrap_or(0) >= 7);

    let rev = app.sync_from_kernel();
    assert!(rev >= 1);
    assert_eq!(shared.read().unwrap().export_count, 1);
}

#[test]
fn human_mcp_proposal_and_approval_action_log_replays_deterministically_field_for_field() {
    let app = DaypulseApp::new();
    let handle = app.kernel_handle();
    let shared = app.shared_state();

    let mut rt = Runtime::new();
    let mut layout = LayoutTree::new();
    rt.mount(app.clone());
    sync_layout(&mut rt, &mut layout);

    // 1. Human UI actions executed through the unified AgentKernel.
    click_semantic_key(&mut rt, &mut layout, "daypulse/day/5");
    let _ = handle
        .dispatch(ActionRequest::new(
            Actor::human("daypulse-ui"),
            "daypulse.set_draft",
            json!({
                "category": "reading",
                "title": "Human Deterministic Essay",
                "duration_min": 50
            }),
        ))
        .wait()
        .expect("human set_draft");
    let _ = handle
        .dispatch(ActionRequest::new(
            Actor::human("daypulse-ui"),
            "daypulse.log_session",
            json!({
                "category": "reading",
                "title": "Human Deterministic Essay",
                "notes": "Logged via human workflow",
                "duration_min": 50
            }),
        ))
        .wait()
        .expect("human log_session");
    app.sync_from_kernel();

    // 2. AI Agent MCP 2026-07-28 writes a session, then proposes destructive export_archive.
    let mut mcp = McpServerAdapter::new(handle.clone(), Actor::agent("mcp-daypulse-copilot"));
    let write_resp = mcp
        .handle_request(JsonRpcRequest {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id: Some(json!(10)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "daypulse.log_session",
                "arguments": {
                    "category": "photos",
                    "title": "MCP Golden Hour Study",
                    "notes": "Proposed via MCP 2026-07-28",
                    "duration_min": 65
                }
            })),
        })
        .expect("mcp log_session");
    assert!(write_resp.error.is_none());

    // Capture exact intermediate state for point-in-time Revision replay check.
    let mid_snap = handle.snapshot().wait();

    let export_resp = mcp
        .handle_request(JsonRpcRequest {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id: Some(json!(11)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "daypulse.export_archive",
                "arguments": {}
            })),
        })
        .expect("mcp export_archive");
    assert!(export_resp.error.is_none());
    let export_result = export_resp.result.expect("export result");
    assert_eq!(export_result["_meta"]["pendingApproval"], json!(true));
    assert_eq!(
        export_result["structuredContent"]["state"],
        json!("pending_approval")
    );
    let approval_id = export_result["structuredContent"]["id"]
        .as_u64()
        .expect("pending approval id");

    // 3. Human sees the inline approval card in Today view and clicks `✓ Approve`.
    app.sync_from_kernel();
    sync_layout(&mut rt, &mut layout);
    let pending_texts = scene_texts(&rt, &layout);
    assert!(
        pending_texts
            .iter()
            .any(|t| t.contains("APPROVAL REQUIRED") && t.contains("daypulse.export_archive")),
        "Today UI should surface inline pending approval banner: {pending_texts:?}"
    );
    click_semantic_key(
        &mut rt,
        &mut layout,
        &format!("daypulse/approval/approve/{approval_id}"),
    );
    assert_eq!(shared.read().unwrap().export_count, 1);

    // 4. Verify structured ActionLogSummary captures Human vs Agent actors & approval outcome.
    let summary = DaypulseKernelApp::action_log_summary_from_handle(&handle, 16)
        .expect("action_log_summary_from_handle");
    assert_eq!(summary, app.action_log_summary(16));
    assert!(summary.human_actions >= 3);
    assert!(summary.agent_actions >= 2);
    assert_eq!(summary.pending_approvals, 0);
    assert_eq!(summary.approved_count, 1);
    assert!(summary.recent.iter().any(|item| {
        item.actor_kind == ActorKind::Agent
            && item.action == "daypulse.export_archive"
            && item.status == "approved"
            && item.decided_by.as_deref() == Some("daypulse-ui")
            && item.revision_after == item.revision_before + 1
    }));

    // 5. Export NDJSON via both KernelHandle and MCP resource, verify deterministic replay
    // matches live Revision and SemanticTree field-for-field.
    let ndjson = handle
        .export_action_log_ndjson()
        .wait()
        .expect("export ndjson");
    let mcp_log_resp = mcp
        .handle_request(JsonRpcRequest {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id: Some(json!(12)),
            method: "resources/read".to_string(),
            params: Some(json!({ "uri": "ironside://action-log/ndjson" })),
        })
        .expect("mcp action log resource");
    let mcp_ndjson = mcp_log_resp
        .result
        .as_ref()
        .and_then(|r| r["contents"][0]["text"].as_str())
        .unwrap_or_default();
    assert_eq!(mcp_ndjson, ndjson);

    let verified = DaypulseKernelApp::verify_ndjson_replay(&handle, &ndjson)
        .expect("verify_ndjson_replay must match live kernel");
    let live_snap = handle.snapshot().wait();
    assert_eq!(verified.final_revision, live_snap.revision);
    assert_eq!(verified.semantic_tree, live_snap.semantic_tree);
    assert_eq!(verified.summary.approved_count, 1);

    let replayed = DaypulseKernelApp::replay_ndjson(&ndjson).expect("full ndjson replay");
    assert_eq!(replayed.revision(), live_snap.revision);
    assert_eq!(replayed.semantic_tree(), &live_snap.semantic_tree);
    assert_eq!(replayed.app().state().export_count, 1);
    assert_eq!(
        replayed.app().state().sessions,
        shared.read().unwrap().sessions
    );

    // 6. Time-travel replay to exact intermediate Revision before destructive approval.
    let mid_replay = DaypulseKernelApp::replay_ndjson_to_revision(&ndjson, mid_snap.revision)
        .expect("replay to mid_snap revision");
    assert_eq!(mid_replay.final_revision, mid_snap.revision);
    assert_eq!(mid_replay.semantic_tree, mid_snap.semantic_tree);
    let mid_export_node = mid_replay
        .semantic_tree
        .nodes()
        .values()
        .find(|n| n.key.as_str() == "daypulse/export")
        .expect("daypulse/export node");
    assert_eq!(mid_export_node.value.as_deref(), Some("0"));
    let final_export_node = live_snap
        .semantic_tree
        .nodes()
        .values()
        .find(|n| n.key.as_str() == "daypulse/export")
        .expect("daypulse/export node");
    assert_eq!(final_export_node.value.as_deref(), Some("1"));
}
