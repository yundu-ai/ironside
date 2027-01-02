#![cfg(feature = "http")]

use std::sync::{Arc, Mutex};

use axum::body::Body;
use http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule, HeadlessApprovalPolicy, TraceContextError,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle, replay_action_log_ndjson,
};
use ironside_protocol::http::{
    CAP_ACTION_LOG_EXPORT, CAP_APPROVAL_READ, CAP_LEASE_MANAGE, CAP_SEMANTIC_OBSERVE,
    CAP_SEMANTIC_SUBSCRIBE, HEADER_REVISION, HEADER_TRACEPARENT, HEADER_TRACESTATE,
    HttpGatewayConfig, HttpObservabilityHook, HttpRequestContext, HttpRequestOutcome,
    HttpRequestSpanToken, LoopbackHeaderAuthenticator, MEDIA_TYPE_OPENAPI_JSON,
    PROBLEM_APPROVAL_CONFLICT, PROBLEM_BAD_REQUEST, PROBLEM_INTERNAL_ERROR, PROBLEM_LEASE_CONFLICT,
    PROBLEM_METHOD_NOT_ALLOWED, PROBLEM_NOT_FOUND, PROBLEM_PAYLOAD_TOO_LARGE,
    PROBLEM_PERMISSION_DENIED, PROBLEM_REVISION_CONFLICT, PROBLEM_UNAUTHORIZED,
    PROBLEM_UNSUPPORTED_MEDIA_TYPE, PROBLEM_VALIDATION_FAILED, StaticTokenAuthenticator,
    build_router,
};
use ironside_protocol::schema::{
    CoreSchemaName, export_core_schema, validate_instance, validate_meta_schema,
};
use serde_json::{Value, json};
use tower::ServiceExt;

mod part_1;
mod part_2;
mod part_3;
mod schema_asserts;
use schema_asserts::{
    assert_problem_response, offline_openapi_31_structure_schema, validate_against_openapi_response,
};

const TOKEN_HUMAN: &str = "tok-human-alice";
const TOKEN_AGENT: &str = "tok-agent-bot";
const TOKEN_SCOPED_AGENT: &str = "tok-agent-scoped";
const TOKEN_UNAUTH_AGENT: &str = "tok-agent-denied";

const VALID_TP: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
const INVALID_TP: &str = "ff-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

#[derive(Clone)]
struct ContractApp {
    items: Vec<(u64, String, bool)>,
    next_id: u64,
    fail_storage: bool,
    bad_output: bool,
}

impl ContractApp {
    fn sample() -> Self {
        Self {
            items: vec![
                (1, "Alpha Task".into(), false),
                (2, "Beta Task".into(), true),
            ],
            next_id: 3,
            fail_storage: false,
            bad_output: false,
        }
    }
}

impl KernelApp for ContractApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("ironside.contract", "Contract Board", "0.4.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "item.add",
                "Add Item",
                "Add a new item",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "title": { "type": "string", "minLength": 1 } },
                    "required": ["title"],
                    "additionalProperties": false
                }),
            )
            .with_output_schema(json!({
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "minimum": 1 },
                    "title": { "type": "string", "minLength": 1 }
                },
                "required": ["id", "title"],
                "additionalProperties": false
            })),
            ActionDescriptor::new(
                "item.delete",
                "Delete Item",
                "Delete an item by id (destructive)",
                ActionRisk::Destructive,
                json!({
                    "type": "object",
                    "properties": { "id": { "type": "integer", "minimum": 1 } },
                    "required": ["id"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "item.fail_storage",
                "Simulate Storage Failure",
                "Triggers ActionError::StorageFailed",
                ActionRisk::Write,
                json!({ "type": "object", "additionalProperties": false }),
            ),
            ActionDescriptor::new(
                "item.bad_output",
                "Simulate Bad Output",
                "Violates declared output_schema",
                ActionRisk::Write,
                json!({ "type": "object", "additionalProperties": false }),
            )
            .with_output_schema(json!({
                "type": "object",
                "properties": { "ok": { "type": "boolean" } },
                "required": ["ok"],
                "additionalProperties": false
            })),
            ActionDescriptor::new(
                "admin.secret",
                "Restricted Admin Action",
                "Allowed only for humans",
                ActionRisk::External,
                json!({ "type": "object", "additionalProperties": false }),
            ),
        ]
    }

    fn affected_targets(&self, request: &ActionRequest) -> Vec<SemanticKey> {
        let mut targets: Vec<SemanticKey> = request.target.iter().cloned().collect();
        if request.action == "item.add" {
            targets.push(SemanticKey::new("board/input").unwrap());
        } else if request.action == "item.delete"
            && let Some(id) = request.params.get("id").and_then(Value::as_u64)
        {
            targets.push(SemanticKey::new(format!("board/list/item:{id}")).unwrap());
        }
        targets
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "item.add" => {
                if self.fail_storage {
                    return Err(ActionError::StorageFailed {
                        reason: "simulated disk write failure".into(),
                    });
                }
                let title = request.params["title"].as_str().unwrap().to_string();
                let id = self.next_id;
                self.next_id += 1;
                self.items.push((id, title.clone(), false));
                if self.bad_output {
                    return Ok(json!({ "wrong": true }));
                }
                Ok(json!({ "id": id, "title": title }))
            }
            "item.delete" => {
                let id = request.params["id"].as_u64().unwrap();
                let before = self.items.len();
                self.items.retain(|(item_id, _, _)| *item_id != id);
                if self.items.len() == before {
                    return Err(ActionError::ExecutionFailed {
                        reason: format!("item {id} not found"),
                    });
                }
                Ok(json!({ "deleted": id }))
            }
            "item.fail_storage" => Err(ActionError::StorageFailed {
                reason: "simulated storage I/O error".into(),
            }),
            "item.bad_output" => Ok(json!({ "ok": "not-a-boolean" })),
            "admin.secret" => Ok(json!({ "done": true })),
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("board")?, SemanticRole::Document)
                .with_label("Contract Board"),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("board/input")?, SemanticRole::TextInput)
                .with_label("New item"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("board/list")?, SemanticRole::List)
                .with_label("Items"),
        )?;
        for (id, title, done) in &self.items {
            let row = b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("board/list/item:{id}"))?,
                    SemanticRole::ListItem,
                ),
            )?;
            b.add_child(
                row,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("board/list/item:{id}/toggle"))?,
                    SemanticRole::Checkbox,
                )
                .with_label(title.clone())
                .with_value(if *done { "done" } else { "open" }),
            )?;
            b.add_child(
                row,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("board/list/item:{id}/delete"))?,
                    SemanticRole::Button,
                )
                .with_label("Delete"),
            )?;
        }
        let secret = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("board/private")?, SemanticRole::Region)
                .with_label("Private Area"),
        )?;
        b.add_child(
            secret,
            SemanticNodeDraft::new(
                SemanticKey::new("board/private/note")?,
                SemanticRole::Paragraph,
            )
            .with_label("Secret Note"),
        )?;
        b.build()
    }
}

fn contract_kernel_config() -> KernelConfig {
    let main_agent = ActorSelector::Exact {
        kind: ActorKind::Agent,
        id: "bot-main".into(),
    };
    let scoped_agent = ActorSelector::Exact {
        kind: ActorKind::Agent,
        id: "bot-scoped".into(),
    };

    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(main_agent.clone())
                .with_action_pattern("item.*")
                .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(main_agent.clone())
                .with_action_pattern("item.*")
                .with_min_risk(ActionRisk::Destructive),
        )
        .with_rule(
            CapabilityRule::allow(main_agent.clone())
                .with_action_pattern(CAP_SEMANTIC_OBSERVE)
                .with_max_risk(ActionRisk::Read),
        )
        .with_rule(
            CapabilityRule::allow(main_agent.clone())
                .with_action_pattern(CAP_SEMANTIC_SUBSCRIBE)
                .with_max_risk(ActionRisk::Read),
        )
        .with_rule(
            CapabilityRule::allow(main_agent.clone())
                .with_action_pattern(CAP_LEASE_MANAGE)
                .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::allow(main_agent.clone())
                .with_action_pattern(CAP_APPROVAL_READ)
                .with_max_risk(ActionRisk::Read),
        )
        .with_rule(
            CapabilityRule::allow(main_agent)
                .with_action_pattern(CAP_ACTION_LOG_EXPORT)
                .with_max_risk(ActionRisk::Read),
        )
        .with_rule(
            CapabilityRule::allow(scoped_agent)
                .with_action_pattern(CAP_SEMANTIC_OBSERVE)
                .with_max_risk(ActionRisk::Read)
                .with_target_prefix(SemanticKey::new("board/list").unwrap()),
        );

    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
        .with_headless_approval_policy(HeadlessApprovalPolicy::PendingWithTimeout {
            ttl_ticks: 100,
        })
}

type RecordedComplete = (u16, Option<String>, Option<String>);

#[derive(Default)]
struct RecordingHook {
    starts: Mutex<Vec<(String, String)>>,
    completes: Mutex<Vec<RecordedComplete>>,
    invalid_traces: Mutex<Vec<(String, TraceContextError)>>,
}

impl HttpObservabilityHook for RecordingHook {
    fn on_request_start(&self, ctx: &HttpRequestContext<'_>) -> HttpRequestSpanToken {
        self.starts
            .lock()
            .unwrap()
            .push((ctx.method.to_string(), ctx.route.to_string()));
        HttpRequestSpanToken::empty()
    }

    fn on_request_complete(&self, _token: HttpRequestSpanToken, outcome: &HttpRequestOutcome<'_>) {
        self.completes.lock().unwrap().push((
            outcome.status_code,
            outcome.problem_type.map(ToString::to_string),
            outcome.error_code.map(ToString::to_string),
        ));
    }

    fn on_invalid_traceparent(&self, route: &str, error: TraceContextError) {
        self.invalid_traces
            .lock()
            .unwrap()
            .push((route.to_string(), error));
    }
}

fn default_authenticator() -> StaticTokenAuthenticator {
    StaticTokenAuthenticator::new()
        .with_token(TOKEN_HUMAN, Actor::human("alice").with_session("web-1"))
        .with_token(TOKEN_AGENT, Actor::agent("bot-main").with_session("sess-1"))
        .with_token(TOKEN_SCOPED_AGENT, Actor::agent("bot-scoped"))
        .with_token(TOKEN_UNAUTH_AGENT, Actor::agent("bot-denied"))
}

fn build_test_harness(max_body_bytes: usize) -> (axum::Router, KernelHandle, Arc<RecordingHook>) {
    let kernel =
        AgentKernel::mount_with_config(ContractApp::sample(), contract_kernel_config()).unwrap();
    let handle = KernelHandle::spawn(kernel);
    let hook = Arc::new(RecordingHook::default());
    let config = HttpGatewayConfig::new()
        .with_authenticator(default_authenticator())
        .with_observability_hook_arc(Arc::clone(&hook) as Arc<dyn HttpObservabilityHook>)
        .with_max_body_bytes(max_body_bytes);
    let router = build_router(handle.clone(), config);
    (router, handle, hook)
}

async fn send(
    router: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    extra_headers: &[(&str, &str)],
    body: Option<Vec<u8>>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    for &(k, v) in extra_headers {
        builder = builder.header(k, v);
    }
    let req = builder
        .body(Body::from(body.unwrap_or_default()))
        .expect("build request");
    let resp = router.clone().oneshot(req).await.expect("oneshot succeeds");
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect response body")
        .to_bytes()
        .to_vec();
    (status, headers, bytes)
}

fn parse_json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("valid JSON response body")
}
