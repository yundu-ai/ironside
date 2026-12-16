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
    MEDIA_TYPE_PROBLEM_JSON, PROBLEM_APPROVAL_CONFLICT, PROBLEM_BAD_REQUEST,
    PROBLEM_INTERNAL_ERROR, PROBLEM_LEASE_CONFLICT, PROBLEM_METHOD_NOT_ALLOWED, PROBLEM_NOT_FOUND,
    PROBLEM_PAYLOAD_TOO_LARGE, PROBLEM_PERMISSION_DENIED, PROBLEM_REVISION_CONFLICT,
    PROBLEM_UNAUTHORIZED, PROBLEM_UNSUPPORTED_MEDIA_TYPE, PROBLEM_VALIDATION_FAILED,
    StaticTokenAuthenticator, build_router,
};
use ironside_protocol::schema::{
    CoreSchemaName, export_core_schema, validate_instance, validate_meta_schema,
};
use serde_json::{Value, json};
use tower::ServiceExt;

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

/// Offline structural OpenAPI 3.1.0 Draft 2020-12 schema validating root document layout.
fn offline_openapi_31_structure_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "required": ["openapi", "jsonSchemaDialect", "info", "paths", "components"],
        "properties": {
            "openapi": { "const": "3.1.0" },
            "jsonSchemaDialect": { "const": "https://json-schema.org/draft/2020-12/schema" },
            "info": {
                "type": "object",
                "required": ["title", "version"],
                "properties": {
                    "title": { "type": "string", "minLength": 1 },
                    "version": { "type": "string", "minLength": 1 }
                }
            },
            "paths": {
                "type": "object",
                "minProperties": 15,
                "additionalProperties": {
                    "type": "object",
                    "additionalProperties": {
                        "type": "object",
                        "required": ["operationId", "responses"],
                        "properties": {
                            "operationId": { "type": "string", "minLength": 1 },
                            "responses": {
                                "type": "object",
                                "minProperties": 1,
                                "additionalProperties": {
                                    "type": "object",
                                    "required": ["description"]
                                }
                            }
                        }
                    }
                }
            },
            "components": {
                "type": "object",
                "required": ["securitySchemes", "schemas"],
                "properties": {
                    "securitySchemes": { "type": "object", "minProperties": 1 },
                    "schemas": {
                        "type": "object",
                        "minProperties": 20,
                        "additionalProperties": { "type": "object" }
                    }
                }
            }
        }
    })
}

/// Resolves the OpenAPI 3.1.0 response schema for `(path, method, status, content_type)` and
/// validates `instance` against it using Draft 2020-12 with zero remote `$ref` fetching.
fn validate_against_openapi_response(
    openapi_doc: &Value,
    path: &str,
    method: &str,
    status: StatusCode,
    content_type: &str,
    instance: &Value,
) {
    let status_str = status.as_u16().to_string();
    let raw_schema = openapi_doc["paths"][path][method]["responses"][&status_str]["content"]
        [content_type]["schema"]
        .clone();
    assert!(
        !raw_schema.is_null(),
        "OpenAPI missing schema for {method} {path} -> {status_str} ({content_type})"
    );
    let mut wrapped = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "components": {
            "schemas": openapi_doc["components"]["schemas"].clone()
        }
    });
    if let (Some(w_obj), Some(s_obj)) = (wrapped.as_object_mut(), raw_schema.as_object()) {
        for (k, v) in s_obj {
            w_obj.insert(k.clone(), v.clone());
        }
    }
    validate_instance(&wrapped, instance).unwrap_or_else(|err| {
        panic!("response for {method} {path} ({status_str}) failed OpenAPI Draft 2020-12 validation: {err}\nbody={instance}")
    });
}

fn assert_problem_response(
    openapi_doc: &Value,
    route: Option<(&str, &str)>,
    expected: (StatusCode, &str, &str),
    resp: (StatusCode, &HeaderMap, &[u8]),
) -> Value {
    let (expected_status, expected_type, expected_code) = expected;
    let (status, headers, bytes) = resp;
    assert_eq!(status, expected_status);
    assert_eq!(
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some(MEDIA_TYPE_PROBLEM_JSON)
    );
    let body = parse_json(bytes);
    assert_eq!(body["type"].as_str(), Some(expected_type));
    assert_eq!(
        body["status"].as_u64(),
        Some(u64::from(expected_status.as_u16()))
    );
    assert_eq!(body["code"].as_str(), Some(expected_code));
    if let Some((p, m)) = route {
        validate_against_openapi_response(
            openapi_doc,
            p,
            m,
            expected_status,
            MEDIA_TYPE_PROBLEM_JSON,
            &body,
        );
    }
    body
}

#[tokio::test]
async fn layer1_openapi_31_structure_meta_schema_and_all_endpoint_instance_contracts() {
    let (router, _handle, _hook) = build_test_harness(1024 * 1024);

    // 1. Fetch & validate /openapi.json (public by default)
    let (st, hdrs, bytes) = send(&router, Method::GET, "/openapi.json", None, &[], None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        Some(MEDIA_TYPE_OPENAPI_JSON)
    );
    let openapi = parse_json(&bytes);
    validate_instance(&offline_openapi_31_structure_schema(), &openapi)
        .expect("OpenAPI 3.1.0 structural schema valid");

    let schemas = openapi["components"]["schemas"].as_object().unwrap();
    for (name, schema) in schemas {
        validate_meta_schema(schema)
            .unwrap_or_else(|e| panic!("component schema `{name}` fails Draft 2020-12 meta: {e}"));
    }

    // 2. GET /healthz (public)
    let (st, hdrs, bytes) = send(&router, Method::GET, "/healthz", None, &[], None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    assert_eq!(
        hdrs.get(header::ETAG).and_then(|v| v.to_str().ok()),
        Some("\"rev-0\"")
    );
    let health = parse_json(&bytes);
    validate_against_openapi_response(
        &openapi,
        "/healthz",
        "get",
        StatusCode::OK,
        "application/json",
        &health,
    );

    // 3. GET /v1/semantic/summary + If-None-Match -> 304
    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/summary?collapse_threshold=10",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let etag = hdrs
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .unwrap()
        .to_string();
    assert_eq!(etag, "\"rev-0\"");
    assert_eq!(
        hdrs.get(HEADER_REVISION).and_then(|v| v.to_str().ok()),
        Some("0")
    );
    let summary = parse_json(&bytes);
    validate_against_openapi_response(
        &openapi,
        "/v1/semantic/summary",
        "get",
        StatusCode::OK,
        "application/json",
        &summary,
    );

    let (st304, _, body304) = send(
        &router,
        Method::GET,
        "/v1/semantic/summary",
        Some(TOKEN_AGENT),
        &[("If-None-Match", &etag)],
        None,
    )
    .await;
    assert_eq!(st304, StatusCode::NOT_MODIFIED);
    assert!(body304.is_empty());

    // 4. GET /v1/semantic/tree + If-None-Match weak comparison -> 304
    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/tree",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    validate_against_openapi_response(
        &openapi,
        "/v1/semantic/tree",
        "get",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );
    let (st304, _, _) = send(
        &router,
        Method::GET,
        "/v1/semantic/tree",
        Some(TOKEN_AGENT),
        &[("If-None-Match", "W/\"rev-0\"")],
        None,
    )
    .await;
    assert_eq!(st304, StatusCode::NOT_MODIFIED);

    // 5. GET /v1/semantic/nodes and /v1/semantic/nodes/{*key} with `/` and `:`, multi `?role=`, pagination
    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/nodes?role=checkbox&role=button&offset=1&limit=2",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let subtree = parse_json(&bytes);
    assert_eq!(subtree["total_matched"], json!(4));
    assert_eq!(subtree["offset"], json!(1));
    assert_eq!(subtree["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(subtree["next_offset"], json!(3));
    validate_against_openapi_response(
        &openapi,
        "/v1/semantic/nodes",
        "get",
        StatusCode::OK,
        "application/json",
        &subtree,
    );

    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/nodes/board/list/item:1",
        Some(TOKEN_SCOPED_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let item1 = parse_json(&bytes);
    assert_eq!(item1["root_key"], json!("board/list/item:1"));
    validate_against_openapi_response(
        &openapi,
        "/v1/semantic/nodes/{key}",
        "get",
        StatusCode::OK,
        "application/json",
        &item1,
    );

    // target_prefix isolation: scoped agent denied on board/private
    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/nodes/board/private",
        Some(TOKEN_SCOPED_AGENT),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/nodes/{key}", "get")),
        (
            StatusCode::FORBIDDEN,
            PROBLEM_PERMISSION_DENIED,
            "permission_denied",
        ),
        (st, &hdrs, &bytes),
    );

    // 6. GET /v1/actions filters by Actor capability (admin.secret hidden from bot-main)
    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/actions",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let actions = parse_json(&bytes);
    let names: Vec<&str> = actions
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"item.add"));
    assert!(names.contains(&"item.delete"));
    assert!(!names.contains(&"admin.secret"));
    for desc in actions.as_array().unwrap() {
        assert_eq!(
            desc["input_schema"]["$schema"].as_str(),
            Some("https://json-schema.org/draft/2020-12/schema")
        );
    }
    validate_against_openapi_response(
        &openapi,
        "/v1/actions",
        "get",
        StatusCode::OK,
        "application/json",
        &actions,
    );

    // 7. POST /v1/actions/item.add -> 200 OK
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"title":"Gamma Task"},"expected_revision":0}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::ETAG).and_then(|v| v.to_str().ok()),
        Some("\"rev-1\"")
    );
    let applied = parse_json(&bytes);
    assert_eq!(applied["state"], json!("applied"));
    validate_against_openapi_response(
        &openapi,
        "/v1/actions/{action}",
        "post",
        StatusCode::OK,
        "application/json",
        &applied,
    );

    // 8. POST /v1/actions/item.delete -> 202 Accepted + Location + DispatchOutcome::PendingApproval
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.delete",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"id":1},"target":"board/list/item:1"}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    assert_eq!(
        hdrs.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        Some("application/json")
    );
    let location = hdrs
        .get(header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .expect("Location header on 202")
        .to_string();
    assert_eq!(location, "/v1/approvals/1");
    let pending = parse_json(&bytes);
    assert_eq!(pending["state"], json!("pending_approval"));
    validate_against_openapi_response(
        &openapi,
        "/v1/actions/{action}",
        "post",
        StatusCode::ACCEPTED,
        "application/json",
        &pending,
    );

    // 9. GET /v1/approvals + GET Location + POST .../approve -> OpenAPI instance validation
    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/approvals?status=pending",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    validate_against_openapi_response(
        &openapi,
        "/v1/approvals",
        "get",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );

    let (st, _, bytes) = send(
        &router,
        Method::GET,
        &location,
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    validate_against_openapi_response(
        &openapi,
        "/v1/approvals/{id}",
        "get",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/approvals/1/approve",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{"reason":"verified by alice"}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::ETAG).and_then(|v| v.to_str().ok()),
        Some("\"rev-2\"")
    );
    validate_against_openapi_response(
        &openapi,
        "/v1/approvals/{id}/approve",
        "post",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );

    // 10. Leases: PUT / GET / DELETE
    let (st, _, bytes) = send(
        &router,
        Method::PUT,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{"ttl_ticks":15}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    validate_against_openapi_response(
        &openapi,
        "/v1/leases/{key}",
        "put",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );

    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/leases",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    validate_against_openapi_response(
        &openapi,
        "/v1/leases",
        "get",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );

    let (st, _, _) = send(
        &router,
        Method::DELETE,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn layer2_rfc9457_exact_status_mapping_and_governance_matrix() {
    let (router, handle, _hook) = build_test_harness(256);
    let (_, _, oa_bytes) = send(&router, Method::GET, "/openapi.json", None, &[], None).await;
    let openapi = parse_json(&oa_bytes);

    // 401 Unauthorized (missing & wrong token + WWW-Authenticate: Bearer)
    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/summary",
        None,
        &[],
        None,
    )
    .await;
    assert_eq!(
        hdrs.get(header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok()),
        Some("Bearer")
    );
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/summary", "get")),
        (
            StatusCode::UNAUTHORIZED,
            PROBLEM_UNAUTHORIZED,
            "unauthorized",
        ),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/summary",
        Some("wrong-token"),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/summary", "get")),
        (
            StatusCode::UNAUTHORIZED,
            PROBLEM_UNAUTHORIZED,
            "unauthorized",
        ),
        (st, &hdrs, &bytes),
    );

    // 403 Forbidden (Default-Deny guard on non-Action endpoint)
    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/summary",
        Some(TOKEN_UNAUTH_AGENT),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/summary", "get")),
        (
            StatusCode::FORBIDDEN,
            PROBLEM_PERMISSION_DENIED,
            "permission_denied",
        ),
        (st, &hdrs, &bytes),
    );

    // 404 Not Found (unmatched path, unknown action, unknown semantic key, unknown approval, unheld lease)
    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/does-not-exist",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        None,
        (StatusCode::NOT_FOUND, PROBLEM_NOT_FOUND, "not_found"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.nope",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{}}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (StatusCode::NOT_FOUND, PROBLEM_NOT_FOUND, "unknown_action"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/nodes/board/missing",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/nodes/{key}", "get")),
        (StatusCode::NOT_FOUND, PROBLEM_NOT_FOUND, "target_not_found"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::DELETE,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/leases/{key}", "delete")),
        (StatusCode::NOT_FOUND, PROBLEM_NOT_FOUND, "not_found"),
        (st, &hdrs, &bytes),
    );

    // 405 Method Not Allowed + Allow header
    let (st, hdrs, bytes) = send(&router, Method::DELETE, "/healthz", None, &[], None).await;
    assert!(hdrs.get(header::ALLOW).is_some());
    assert_problem_response(
        &openapi,
        Some(("/healthz", "get")),
        (
            StatusCode::METHOD_NOT_ALLOWED,
            PROBLEM_METHOD_NOT_ALLOWED,
            "method_not_allowed",
        ),
        (st, &hdrs, &bytes),
    );

    // 415 Unsupported Media Type
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "text/plain")],
        Some(br#"{"params":{"title":"x"}}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            PROBLEM_UNSUPPORTED_MEDIA_TYPE,
            "unsupported_media_type",
        ),
        (st, &hdrs, &bytes),
    );

    // 413 Content Too Large (max_body_bytes = 256)
    let huge = format!(r#"{{"params":{{"title":"{}"}}}}"#, "a".repeat(300));
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(huge.into_bytes()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::PAYLOAD_TOO_LARGE,
            PROBLEM_PAYLOAD_TOO_LARGE,
            "payload_too_large",
        ),
        (st, &hdrs, &bytes),
    );

    // 400 Bad Request: malformed JSON, invalid SemanticKey, conflicting If-Match vs expected_revision, bad SSE cursor
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(b"{not-json".to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (StatusCode::BAD_REQUEST, PROBLEM_BAD_REQUEST, "bad_request"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/nodes/board%2F..%2Fescape",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/nodes/{key}", "get")),
        (StatusCode::BAD_REQUEST, PROBLEM_BAD_REQUEST, "bad_request"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            ("If-Match", "\"rev-0\""),
        ],
        Some(br#"{"params":{"title":"x"},"expected_revision":9}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (StatusCode::BAD_REQUEST, PROBLEM_BAD_REQUEST, "bad_request"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/events",
        Some(TOKEN_AGENT),
        &[("Last-Event-ID", "not-a-number")],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/events", "get")),
        (StatusCode::BAD_REQUEST, PROBLEM_BAD_REQUEST, "bad_request"),
        (st, &hdrs, &bytes),
    );

    // 422 Unprocessable Content (Draft 2020-12 input_schema violation with `errors` array)
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"title":"","extra":1}}"#.to_vec()),
    )
    .await;
    let body422 = assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            PROBLEM_VALIDATION_FAILED,
            "schema_validation_failed",
        ),
        (st, &hdrs, &bytes),
    );
    assert!(!body422["errors"].as_array().unwrap().is_empty());

    // 409 RevisionConflict (body expected_revision) vs 412 Precondition Failed (If-Match header)
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"title":"x"},"expected_revision":99}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::CONFLICT,
            PROBLEM_REVISION_CONFLICT,
            "revision_conflict",
        ),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            ("If-Match", "\"rev-99\""),
        ],
        Some(br#"{"params":{"title":"x"}}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::PRECONDITION_FAILED,
            PROBLEM_REVISION_CONFLICT,
            "precondition_failed",
        ),
        (st, &hdrs, &bytes),
    );

    // 409 EditLease conflict -> renew -> release -> succeed
    let (st, _, _) = send(
        &router,
        Method::PUT,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{"ttl_ticks":10}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"title":"Blocked"},"target":"board/input"}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::CONFLICT,
            PROBLEM_LEASE_CONFLICT,
            "lease_conflict",
        ),
        (st, &hdrs, &bytes),
    );

    // Human idempotently renews then releases
    let (st, _, _) = send(
        &router,
        Method::PUT,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{"ttl_ticks":20}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _, _) = send(
        &router,
        Method::DELETE,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Approval governance: Agent self-approve -> 403, reject/cancel/stale -> 409
    let (st, _, _) = send(
        &router,
        Method::POST,
        "/v1/actions/item.delete",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"id":1}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);

    // Agent self-approval denied (403)
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/approvals/1/approve",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/approvals/{id}/approve", "post")),
        (
            StatusCode::FORBIDDEN,
            PROBLEM_PERMISSION_DENIED,
            "permission_denied",
        ),
        (st, &hdrs, &bytes),
    );

    // Mutate state so approval #1 becomes stale, then human tries to approve -> 409 approval_stale
    let (st, _, _) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"title":"Advance Rev"}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/approvals/1/approve",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/approvals/{id}/approve", "post")),
        (
            StatusCode::CONFLICT,
            PROBLEM_APPROVAL_CONFLICT,
            "approval_stale",
        ),
        (st, &hdrs, &bytes),
    );

    // Repeat decision on finalized approval -> 409 approval_not_pending
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/approvals/1/reject",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{"reason":"too late"}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/approvals/{id}/reject", "post")),
        (
            StatusCode::CONFLICT,
            PROBLEM_APPROVAL_CONFLICT,
            "approval_not_pending",
        ),
        (st, &hdrs, &bytes),
    );

    // Reject & Cancel flows
    let (st, _, _) = send(
        &router,
        Method::POST,
        "/v1/actions/item.delete",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"id":2}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let (st, _, bytes) = send(
        &router,
        Method::POST,
        "/v1/approvals/2/cancel",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"reason":"withdrawn by requester"}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(parse_json(&bytes)["approval"]["status"], json!("cancelled"));

    // 500 Internal Server Error: StorageFailed & output_schema violation
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.fail_storage",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{}}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            PROBLEM_INTERNAL_ERROR,
            "storage_failed",
        ),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.bad_output",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{}}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            PROBLEM_INTERNAL_ERROR,
            "output_schema_violation",
        ),
        (st, &hdrs, &bytes),
    );

    // Action Log NDJSON export + Draft 2020-12 line validation + offline replay equivalence
    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/action-log",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        Some("application/x-ndjson; charset=utf-8")
    );
    let ndjson = String::from_utf8(bytes).expect("valid UTF-8 NDJSON");
    let entry_schema = export_core_schema(CoreSchemaName::ActionLogEntry);
    let mut line_count = 0;
    for line in ndjson.lines().filter(|l| !l.trim().is_empty()) {
        let entry: Value = serde_json::from_str(line).expect("valid NDJSON line");
        validate_instance(&entry_schema, &entry).expect("ActionLogEntry valid Draft 2020-12");
        line_count += 1;
    }
    assert!(line_count >= 3);

    let replayed =
        replay_action_log_ndjson(ContractApp::sample(), contract_kernel_config(), &ndjson)
            .expect("deterministic NDJSON replay succeeds");
    let live_snap = handle.snapshot().await;
    assert_eq!(replayed.revision(), live_snap.revision);
    assert_eq!(replayed.semantic_tree(), &live_snap.semantic_tree);
}

#[tokio::test]
async fn traceparent_propagation_degradation_hooks_and_tightened_meta_endpoints() {
    let (router, handle, hook) = build_test_harness(1024 * 1024);

    // Valid traceparent echoed on response & persisted into Action Log
    let (st, hdrs, _) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            (HEADER_TRACEPARENT, VALID_TP),
            (HEADER_TRACESTATE, "vendor=abc"),
        ],
        Some(br#"{"params":{"title":"Traced Item"}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(HEADER_TRACEPARENT).and_then(|v| v.to_str().ok()),
        Some(VALID_TP)
    );

    // Invalid traceparent degraded safely: business succeeds, no dirty header, no dirty log entry, hook fired
    let (st, hdrs, _) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            (HEADER_TRACEPARENT, INVALID_TP),
            (HEADER_TRACESTATE, "vendor=dirty"),
        ],
        Some(br#"{"params":{"title":"Degraded Trace Item"}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(hdrs.get(HEADER_TRACEPARENT).is_none());

    let log = handle.action_log().await.expect("action log ok");
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].traceparent(), Some(VALID_TP));
    assert_eq!(
        log[0].trace.as_ref().and_then(|t| t.tracestate.as_deref()),
        Some("vendor=abc")
    );
    assert!(log[1].trace.is_none());

    {
        let invalid_recorded = hook.invalid_traces.lock().unwrap();
        assert_eq!(invalid_recorded.len(), 1);
        assert_eq!(invalid_recorded[0].0, "/v1/actions/{action}");
        assert_eq!(
            invalid_recorded[0].1,
            TraceContextError::InvalidTraceParentVersion
        );
    }
    assert!(hook.starts.lock().unwrap().len() >= 2);
    assert!(hook.completes.lock().unwrap().len() >= 2);

    // Tightened /healthz and /openapi.json + LoopbackHeaderAuthenticator
    let kernel2 =
        AgentKernel::mount_with_config(ContractApp::sample(), contract_kernel_config()).unwrap();
    let handle2 = KernelHandle::spawn(kernel2);
    let tight_router = build_router(
        handle2,
        HttpGatewayConfig::new()
            .with_authenticator(LoopbackHeaderAuthenticator)
            .with_public_healthz(false)
            .with_public_openapi(false),
    );

    let (st_h, _, _) = send(&tight_router, Method::GET, "/healthz", None, &[], None).await;
    assert_eq!(st_h, StatusCode::UNAUTHORIZED);
    let (st_o, _, _) = send(&tight_router, Method::GET, "/openapi.json", None, &[], None).await;
    assert_eq!(st_o, StatusCode::UNAUTHORIZED);

    let (st_ok, _, _) = send(
        &tight_router,
        Method::GET,
        "/healthz",
        None,
        &[
            ("X-Ironside-Actor-Kind", "human"),
            ("X-Ironside-Actor-Id", "local-dev"),
        ],
        None,
    )
    .await;
    assert_eq!(st_ok, StatusCode::OK);
}

#[cfg(feature = "otel")]
#[tokio::test]
async fn otel_http_bridge_records_server_spans_child_trace_and_problem_type() {
    use ironside_core::agent::ParsedTraceParent;
    use ironside_protocol::otel::semconv::{
        ATTR_HTTP_RESPONSE_STATUS_CODE, ATTR_HTTP_ROUTE, ATTR_PROBLEM_TYPE,
        EVENT_TRACE_INVALID_CONTEXT, METRIC_TRACE_INVALID_CONTEXT_TOTAL,
    };
    use ironside_protocol::otel::{OtelResourceConfig, OtelTelemetryBundle, span_attr};
    use opentelemetry::trace::{SpanKind, Status};

    let harness = OtelTelemetryBundle::in_memory(OtelResourceConfig::new("http-gateway-otel-test"));
    let kernel =
        AgentKernel::mount_with_config(ContractApp::sample(), contract_kernel_config()).unwrap();
    let handle = KernelHandle::spawn(kernel);
    let router = build_router(
        handle.clone(),
        HttpGatewayConfig::new()
            .with_authenticator(default_authenticator())
            .with_otel_bridge(harness.http_bridge()),
    );

    // 1. Valid traceparent -> HTTP Server span parents under incoming & propagates child span to Action Log
    let (st, hdrs, _) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            (HEADER_TRACEPARENT, VALID_TP),
        ],
        Some(br#"{"params":{"title":"OTel Linked"}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(HEADER_TRACEPARENT).and_then(|v| v.to_str().ok()),
        Some(VALID_TP)
    );

    // 2. Invalid traceparent + 409 RevisionConflict -> problem_type + invalid trace metric/event
    let (st, _, _) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            (HEADER_TRACEPARENT, INVALID_TP),
        ],
        Some(br#"{"params":{"title":"Conflict"},"expected_revision":0}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    let log = handle.action_log().await.expect("action log");
    let persisted_tp = log[0]
        .traceparent()
        .expect("child traceparent in action log");
    let parsed_child = ParsedTraceParent::parse(persisted_tp).expect("canonical child traceparent");
    assert_eq!(
        parsed_child.trace_id_hex(),
        "4bf92f3577b34da6a3ce929d0e0e4736"
    );
    assert_ne!(parsed_child.parent_id_hex(), "00f067aa0ba902b7");

    harness.flush().expect("flush otel");
    let spans = harness.finished_spans();
    assert_eq!(spans.len(), 2);

    let ok_span = &spans[0];
    assert_eq!(ok_span.name, "POST /v1/actions/{action}");
    assert_eq!(ok_span.span_kind, SpanKind::Server);
    assert_eq!(ok_span.status, Status::Ok);
    assert_eq!(
        span_attr(ok_span, ATTR_HTTP_ROUTE).as_deref(),
        Some("/v1/actions/{action}")
    );
    assert_eq!(
        span_attr(ok_span, ATTR_HTTP_RESPONSE_STATUS_CODE).as_deref(),
        Some("200")
    );
    assert_eq!(
        ok_span.span_context.span_id().to_string(),
        parsed_child.parent_id_hex()
    );

    let conflict_span = &spans[1];
    assert_eq!(
        span_attr(conflict_span, ATTR_PROBLEM_TYPE).as_deref(),
        Some(PROBLEM_REVISION_CONFLICT)
    );
    assert!(
        conflict_span
            .events
            .iter()
            .any(|e| e.name == EVENT_TRACE_INVALID_CONTEXT)
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "http"),
                ("ironside.trace.field", "traceparent"),
            ],
        ),
        1
    );
    harness.shutdown().expect("shutdown otel");
}
