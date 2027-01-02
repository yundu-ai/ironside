use std::collections::HashSet;
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorSelector,
    CapabilityPolicy, CapabilityRule, Revision,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_core::style::{FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_debug::{DebugEvent, DebugEventKind, DebugLayer, DebugSeverity, DebugSink};
use ironside_devtools::cli_commands::{cmd_doctor, run_mcp_stdio_io};
#[cfg(unix)]
use ironside_devtools::{
    DebugModeConfig, DebugModeGuard, flush_frame, highlighted_widget, publish_ui_snapshot,
    query_live_endpoint_with_params, send_raw_jsonrpc_to_endpoint, set_highlighted_widget,
};
use ironside_devtools::{
    DiscoveryEntry, DiscoveryRegistry, DoctorSeverity, FrameAnalyzer, InspectorRpcState,
    InspectorViewData, TerminalPrettySink, TimeTravelReplayer, TraceRecord, TraceRecorder,
    TreeDoctor, URI_DEBUG_DOCTOR, URI_DEBUG_EVENTS, URI_DEBUG_FRAMES, URI_DEBUG_SUMMARY,
    URI_DEBUG_TREE, UiDebugSnapshot, UiNodeSnapshot, capture_ui_snapshot, explain_frame,
    export_chrome_trace_json, handle_inspector_jsonrpc, read_trace_ndjson,
    render_inspector_headless, summarize_trace, write_trace_ndjson,
};
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig};
use ironside_widget::Button;
use serde_json::{Value, json};

mod part_1;
mod part_2;
mod part_3;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn unique_temp_dir(prefix: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("id-{prefix}-{}-{seq}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Minimal deterministic headless `KernelApp` used to test Revision time-travel replay.
#[derive(Default)]
struct CounterApp {
    count: i64,
    last_label: String,
}

impl KernelApp for CounterApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("counter-demo", "Counter Demo", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![ActionDescriptor::new(
            "counter.add",
            "Add",
            "Adds delta to counter and updates label",
            ActionRisk::Write,
            json!({
                "type": "object",
                "properties": {
                    "delta": { "type": "integer" },
                    "label": { "type": "string" }
                },
                "required": ["delta"]
            }),
        )]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        if request.action != "counter.add" {
            return Err(ActionError::UnknownAction {
                action: request.action.clone(),
            });
        }
        let delta = request
            .params
            .get("delta")
            .and_then(Value::as_i64)
            .ok_or_else(|| ActionError::InvalidParams {
                reason: "missing integer `delta`".into(),
            })?;
        self.count += delta;
        if let Some(label) = request.params.get("label").and_then(Value::as_str) {
            self.last_label = label.to_string();
        }
        Ok(json!({ "count": self.count }))
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut builder = SemanticTreeBuilder::new();
        let root = builder.set_root(
            SemanticNodeDraft::new(SemanticKey::new("counter/root")?, SemanticRole::Region)
                .with_label(format!("count={}", self.count)),
        )?;
        builder.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("counter/value")?, SemanticRole::Status)
                .with_label(self.last_label.clone())
                .with_value(self.count.to_string()),
        )?;
        builder.build()
    }
}

fn permissive_config() -> KernelConfig {
    let policy = CapabilityPolicy::default().with_rule(CapabilityRule::allow(ActorSelector::Any));
    KernelConfig {
        policy,
        ..KernelConfig::default()
    }
}

struct SampleUiApp;

impl Component for SampleUiApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("Inspector Demo"),
            WidgetNode::component(Button::new("Save")),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 6.0,
                ..FlexLayout::default()
            })),
            ..Style::empty()
        })
    }
}

fn sample_buggy_snapshot() -> UiDebugSnapshot {
    UiDebugSnapshot {
        viewport: [800.0, 600.0],
        widget_count: 6,
        focused_widget: Some(999), // STALE_FOCUS_TARGET
        hovered_widgets: vec![2],
        overlay_count: 0,
        nodes: vec![
            UiNodeSnapshot {
                id: 1,
                parent_id: None,
                kind: "Container".into(),
                bounds: Some([0.0, 0.0, 800.0, 600.0]),
                focusable: false,
                semantic_key: Some("app/root".into()),
                semantic_role: Some("Region".into()),
                semantic_label: Some("Root".into()),
                text: None,
                has_event_handlers: false,
                visible: true,
            },
            UiNodeSnapshot {
                id: 2,
                parent_id: Some(1),
                kind: "Container".into(),
                bounds: Some([10.0, 10.0, 0.0, 32.0]), // ZERO_SIZE_VISIBLE
                focusable: false,
                semantic_key: Some("dup/key".into()), // DUPLICATE_SEMANTIC_KEY
                semantic_role: None,
                semantic_label: None,
                text: None,
                has_event_handlers: false,
                visible: true,
            },
            UiNodeSnapshot {
                id: 3,
                parent_id: Some(1),
                kind: "Text".into(),
                bounds: Some([900.0, 10.0, 120.0, 20.0]), // CLIPPED_OUT_OF_VIEWPORT
                focusable: false,
                semantic_key: Some("dup/key".into()), // DUPLICATE_SEMANTIC_KEY
                semantic_role: None,
                semantic_label: None,
                text: Some("Offscreen".into()),
                has_event_handlers: false,
                visible: true,
            },
            UiNodeSnapshot {
                id: 4,
                parent_id: Some(1),
                kind: "Container".into(),
                bounds: Some([20.0, 40.0, 100.0, 36.0]),
                focusable: false, // INTERACTIVE_NOT_FOCUSABLE
                semantic_key: Some("btn/unlabeled".into()),
                semantic_role: Some("Button".into()),
                semantic_label: None, // MISSING_A11Y_LABEL
                text: None,
                has_event_handlers: true,
                visible: true,
            },
            UiNodeSnapshot {
                id: 5,
                parent_id: Some(1),
                kind: "Component".into(),
                bounds: Some([0.0, 0.0, 0.0, 0.0]), // Component wrapper excluded from ZERO_SIZE_VISIBLE
                focusable: false,
                semantic_key: None,
                semantic_role: None,
                semantic_label: None,
                text: None,
                has_event_handlers: false,
                visible: true,
            },
            UiNodeSnapshot {
                id: 6,
                parent_id: Some(1),
                kind: "Empty".into(),
                bounds: Some([0.0, 0.0, 0.0, 0.0]), // Empty excluded from ZERO_SIZE_VISIBLE
                focusable: false,
                semantic_key: None,
                semantic_role: None,
                semantic_label: None,
                text: None,
                has_event_handlers: false,
                visible: false,
            },
        ],
    }
}
