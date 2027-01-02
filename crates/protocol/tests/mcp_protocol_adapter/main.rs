use std::io::Cursor;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule, SemanticSummary,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle};
use ironside_protocol::jsonrpc::{
    ERR_INVALID_REQUEST, ERR_LEASE_CONFLICT, ERR_METHOD_NOT_FOUND, ERR_PARSE_ERROR,
    ERR_PERMISSION_DENIED, ERR_REVISION_CONFLICT, ERR_SCHEMA_VALIDATION,
};
use ironside_protocol::mcp::{
    ERR_UNSUPPORTED_PROTOCOL_VERSION, MCP_LEGACY_PROTOCOL_VERSION, MCP_PROTOCOL_VERSION,
    MCP_SUPPORTED_VERSIONS, META_PROTOCOL_VERSION, META_SERVER_INFO, McpServerAdapter,
    serve_stream,
};
use ironside_protocol::schema::{
    CoreSchemaName, export_core_schema, validate_instance, validate_meta_schema,
};
use serde_json::{Value, json};

mod part_1;

struct TaskBoardApp {
    tasks: Vec<(u64, String)>,
    next_id: u64,
}

impl TaskBoardApp {
    fn sample() -> Self {
        Self {
            tasks: vec![(1, "Ship Agent Kernel".into())],
            next_id: 2,
        }
    }
}

impl KernelApp for TaskBoardApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("taskboard.mcp", "TaskBoard", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "task.create",
                "Create Task",
                "Create a new task item",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "title": { "type": "string", "minLength": 1 } },
                    "required": ["title"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "task.delete",
                "Delete Task",
                "Delete a task permanently",
                ActionRisk::Destructive,
                json!({
                    "type": "object",
                    "properties": { "id": { "type": "integer", "minimum": 1 } },
                    "required": ["id"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "admin.wipe",
                "Wipe All",
                "Restricted admin action",
                ActionRisk::External,
                json!({ "type": "object", "additionalProperties": false }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "task.create" => {
                let title = request.params["title"].as_str().unwrap().to_string();
                let id = self.next_id;
                self.next_id += 1;
                self.tasks.push((id, title.clone()));
                Ok(json!({ "id": id, "title": title }))
            }
            "task.delete" => {
                let id = request.params["id"].as_u64().unwrap();
                self.tasks.retain(|(tid, _)| *tid != id);
                Ok(json!({ "deleted": id }))
            }
            "admin.wipe" => {
                self.tasks.clear();
                Ok(json!({ "wiped": true }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("board")?, SemanticRole::Document)
                .with_label("TaskBoard"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("board/tasks")?, SemanticRole::List),
        )?;
        for (id, title) in &self.tasks {
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("board/tasks/item:{id}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(title.clone()),
            )?;
        }
        b.build()
    }
}

fn spawn_taskboard_handle() -> KernelHandle {
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("task.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("task.*")
            .with_min_risk(ActionRisk::Destructive),
        );
    let kernel = AgentKernel::mount_with_config(
        TaskBoardApp::sample(),
        KernelConfig::default()
            .with_policy(policy)
            .with_human_attached(true),
    )
    .expect("mount");
    KernelHandle::local(kernel)
}

fn run_memory_duplex(adapter: &mut McpServerAdapter, requests: &[&str]) -> Vec<Value> {
    let input = format!("{}\n", requests.join("\n"));
    let mut output = Vec::<u8>::new();
    struct SharedVec(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for SharedVec {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let buf = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    serve_stream(
        adapter,
        Cursor::new(input.into_bytes()),
        SharedVec(buf.clone()),
    )
    .expect("serve_stream succeeds");
    output.extend_from_slice(&buf.lock().unwrap());
    let text = String::from_utf8(output).expect("valid utf-8 stream output");
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| serde_json::from_str::<Value>(line).expect("valid json-rpc output frame"))
        .collect()
}
