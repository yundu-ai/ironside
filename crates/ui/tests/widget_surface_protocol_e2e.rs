use ironside_core::agent::{
    ActionRisk, Actor, ActorKind, ActorSelector, CapabilityPolicy, CapabilityRule,
};
use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::semantic::{ActionBinding, SemanticKey, SemanticRole};
use ironside_kernel::{AgentKernel, KernelAppMetadata, KernelConfig, KernelHandle};
use ironside_ui::protocol::cli::{CliReplaySummary, EXIT_OK, execute_cli};
use ironside_ui::protocol::jsonrpc::JsonRpcRequest;
use ironside_ui::protocol::mcp::{MCP_PROTOCOL_VERSION, McpServerAdapter};
use ironside_ui::widget::{
    ACTION_PRESS, WidgetSurfaceApp, WidgetSurfaceBridge, WidgetSurfaceQueue,
};
use ironside_ui::{Runtime, signal};
use serde_json::{Value, json};

struct PureButtonApp {
    clicks: ironside_ui::Signal<u64>,
}

impl Component for PureButtonApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text(format!("Clicks: {}", self.clicks.get())).semantics(
                WidgetSemantics::new(SemanticKey::new("demo/btn").unwrap(), SemanticRole::Button)
                    .with_label("Go")
                    .with_value(self.clicks.get().to_string())
                    .with_action(ActionBinding::new(ACTION_PRESS)),
            ),
        ])
    }
}

#[test]
fn headless_cli_json_observe_and_mcp_work_on_pure_component_widget_surface_app() {
    let clicks = signal(0u64);
    let mut rt = Runtime::new();
    rt.mount(PureButtonApp {
        clicks: clicks.clone(),
    });

    let queue = WidgetSurfaceQueue::new();
    let root_key = SemanticKey::new("demo").unwrap();
    let app = WidgetSurfaceApp::new(
        KernelAppMetadata::new("demo.pure", "Pure Button", "0.1.0"),
        root_key.clone(),
        "Pure Button",
        queue.clone(),
    )
    .unwrap();
    let policy = CapabilityPolicy::human_and_system_default().with_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("widget.*")
        .with_max_risk(ActionRisk::Write),
    );
    let kernel =
        AgentKernel::mount_with_config(app, KernelConfig::default().with_policy(policy)).unwrap();
    let handle = KernelHandle::local(kernel);
    let mut bridge = WidgetSurfaceBridge::new(handle.clone(), queue, root_key, "Pure Button");
    bridge.sync_from_runtime(&rt).unwrap();

    // 1. Verify `--json observe` CLI observes the pure-component semantic tree.
    type ReplayFn = fn(&str) -> Result<CliReplaySummary, String>;
    let mut out = Vec::new();
    let mut err = Vec::new();
    let no_replay: Option<ReplayFn> = None;
    let code = execute_cli(
        ["ironside-demo", "--json", "observe"],
        &handle,
        no_replay,
        &mut out,
        &mut err,
    );
    assert_eq!(code.code(), EXIT_OK);
    let env: Value = serde_json::from_slice(&out).expect("valid JSON envelope");
    assert_eq!(env["ok"], json!(true));
    assert!(String::from_utf8_lossy(&out).contains("demo/btn"));

    // 2. Verify MCP `initialize` + `tools/call` works on the pure-component app.
    let mut mcp = McpServerAdapter::new(handle.clone(), Actor::agent("mcp-agent"));
    let init_req: JsonRpcRequest = serde_json::from_value(json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "clientInfo": { "name": "test", "version": "0.1" }
        }
    }))
    .unwrap();
    let init_resp = mcp.handle_request(init_req).expect("init response");
    let init_json = serde_json::to_string(&init_resp).unwrap();
    assert!(init_json.contains(MCP_PROTOCOL_VERSION));

    let call_req: JsonRpcRequest = serde_json::from_value(json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": ACTION_PRESS,
            "arguments": {},
            "_meta": { "target": "demo/btn" }
        }
    }))
    .unwrap();
    let call_resp = mcp.handle_request(call_req).expect("tools/call response");
    let call_json = serde_json::to_string(&call_resp).unwrap();
    assert!(call_json.contains("queued"));
    assert_eq!(bridge.drain_actions().len(), 1);
}
