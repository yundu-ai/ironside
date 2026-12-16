//! OpenAPI 3.1.0 path, parameter, and response definitions for all Ironside HTTP/SSE endpoints.

use serde_json::{Map, Value, json};

use crate::http::problem::MEDIA_TYPE_PROBLEM_JSON;

pub(super) fn build_paths() -> Value {
    let mut paths = Map::new();
    add_meta_and_semantic_paths(&mut paths);
    add_action_paths(&mut paths);
    add_governance_and_sse_paths(&mut paths);
    Value::Object(paths)
}

fn ref_schema(name: &str) -> Value {
    json!({ "$ref": format!("#/components/schemas/{name}") })
}

fn array_ref_schema(name: &str) -> Value {
    json!({ "type": "array", "items": ref_schema(name) })
}

fn json_res(desc: &str, schema: Value) -> Value {
    json!({ "description": desc, "content": { "application/json": { "schema": schema } } })
}

fn problem_res(desc: &str) -> Value {
    json!({
        "description": desc,
        "content": { MEDIA_TYPE_PROBLEM_JSON: { "schema": ref_schema("ProblemDetails") } }
    })
}

fn err_responses(extra: &[(&str, &str)]) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("401".into(), problem_res("Unauthorized"));
    map.insert("403".into(), problem_res("Forbidden"));
    map.insert("405".into(), problem_res("Method Not Allowed"));
    map.insert("500".into(), problem_res("Internal Server Error"));
    for &(code, desc) in extra {
        map.insert(code.into(), problem_res(desc));
    }
    map
}

fn param(name: &str, loc: &str, required: bool, schema: Value, desc: &str) -> Value {
    json!({ "name": name, "in": loc, "required": required, "description": desc, "schema": schema })
}

fn trace_params() -> Vec<Value> {
    vec![
        param(
            "traceparent",
            "header",
            false,
            json!({ "type": "string" }),
            "W3C Trace Context Level 1 traceparent header",
        ),
        param(
            "tracestate",
            "header",
            false,
            json!({ "type": "string" }),
            "Optional W3C Trace Context tracestate header",
        ),
    ]
}

fn if_none_match_param() -> Value {
    param(
        "If-None-Match",
        "header",
        false,
        json!({ "type": "string" }),
        "RFC 9110 conditional entity-tag (e.g. `\"rev-3\"`)",
    )
}

fn json_body(schema_name: &str, desc: &str) -> Value {
    json!({
        "required": true,
        "description": desc,
        "content": { "application/json": { "schema": ref_schema(schema_name) } }
    })
}

fn add_meta_and_semantic_paths(paths: &mut Map<String, Value>) {
    let mut health = err_responses(&[]);
    health.insert(
        "200".into(),
        json_res(
            "Service readiness and revision",
            ref_schema("HealthResponse"),
        ),
    );
    paths.insert(
        "/healthz".into(),
        json!({ "get": { "operationId": "getHealthz", "summary": "Minimal readiness probe", "security": [], "parameters": trace_params(), "responses": health } }),
    );

    let mut openapi = err_responses(&[]);
    openapi.insert(
        "200".into(),
        json!({
            "description": "OpenAPI 3.1.0 contract document",
            "content": { "application/openapi+json": { "schema": { "type": "object" } } }
        }),
    );
    paths.insert(
        "/openapi.json".into(),
        json!({ "get": { "operationId": "getOpenApiDocument", "summary": "Export OpenAPI 3.1.0 contract document", "security": [], "parameters": trace_params(), "responses": openapi } }),
    );

    let mut sum_params = trace_params();
    sum_params.push(if_none_match_param());
    sum_params.push(param(
        "collapse_threshold",
        "query",
        false,
        json!({ "type": "integer", "minimum": 0 }),
        "Optional collection collapse threshold",
    ));
    let mut sum_res = err_responses(&[("400", "Bad Request")]);
    sum_res.insert(
        "200".into(),
        json_res("Semantic tree summary", ref_schema("SemanticSummary")),
    );
    sum_res.insert("304".into(), json!({ "description": "Not Modified" }));
    paths.insert(
        "/v1/semantic/summary".into(),
        json!({ "get": { "operationId": "getSemanticSummary", "summary": "Observe summarized Semantic Tree", "parameters": sum_params, "responses": sum_res } }),
    );

    let mut tree_params = trace_params();
    tree_params.push(if_none_match_param());
    let mut tree_res = err_responses(&[]);
    tree_res.insert(
        "200".into(),
        json_res(
            "Complete Semantic Tree snapshot",
            ref_schema("SemanticTree"),
        ),
    );
    tree_res.insert("304".into(), json!({ "description": "Not Modified" }));
    paths.insert(
        "/v1/semantic/tree".into(),
        json!({ "get": { "operationId": "getSemanticTree", "summary": "Observe complete Semantic Tree snapshot", "parameters": tree_params, "responses": tree_res } }),
    );

    let node_params = || {
        let mut p = trace_params();
        p.push(if_none_match_param());
        p.push(param(
            "role",
            "query",
            false,
            array_ref_schema("SemanticRole"),
            "Repeatable SemanticRole filter",
        ));
        p.push(param(
            "offset",
            "query",
            false,
            json!({ "type": "integer", "minimum": 0 }),
            "Pagination offset",
        ));
        p.push(param(
            "limit",
            "query",
            false,
            json!({ "type": "integer", "minimum": 0 }),
            "Pagination page size",
        ));
        p
    };
    let mut nodes_res = err_responses(&[("400", "Bad Request"), ("404", "Target Not Found")]);
    nodes_res.insert(
        "200".into(),
        json_res("Paginated SemanticSubtree", ref_schema("SemanticSubtree")),
    );
    nodes_res.insert("304".into(), json!({ "description": "Not Modified" }));
    paths.insert(
        "/v1/semantic/nodes".into(),
        json!({ "get": { "operationId": "querySemanticNodes", "summary": "Query Semantic Tree nodes from root", "parameters": node_params(), "responses": nodes_res.clone() } }),
    );
    let mut by_key_params = node_params();
    by_key_params.push(param(
        "key",
        "path",
        true,
        ref_schema("SemanticKey"),
        "Root SemanticKey of the subtree",
    ));
    paths.insert(
        "/v1/semantic/nodes/{key}".into(),
        json!({ "get": { "operationId": "querySemanticSubtreeByKey", "summary": "Query Semantic Tree subtree by SemanticKey", "parameters": by_key_params, "responses": nodes_res } }),
    );
}

fn add_action_paths(paths: &mut Map<String, Value>) {
    let mut list_res = err_responses(&[]);
    list_res.insert(
        "200".into(),
        json_res(
            "Authorized ActionDescriptor catalog",
            array_ref_schema("ActionDescriptor"),
        ),
    );
    paths.insert(
        "/v1/actions".into(),
        json!({ "get": { "operationId": "listAuthorizedActions", "summary": "List actions authorized for the caller", "parameters": trace_params(), "responses": list_res } }),
    );

    let mut inv_params = trace_params();
    inv_params.push(param(
        "action",
        "path",
        true,
        json!({ "type": "string", "minLength": 1 }),
        "Action descriptor name",
    ));
    inv_params.push(param(
        "If-Match",
        "header",
        false,
        json!({ "type": "string" }),
        "RFC 9110 strong ETag precondition (412 on mismatch)",
    ));
    let mut inv_res = err_responses(&[
        ("400", "Bad Request"),
        ("404", "Unknown Action or Target Not Found"),
        ("409", "Revision or EditLease Conflict"),
        ("412", "If-Match Precondition Failed"),
        ("413", "Content Too Large"),
        ("415", "Unsupported Media Type"),
        ("422", "JSON Schema Validation Failed"),
    ]);
    inv_res.insert(
        "200".into(),
        json_res("Action applied immediately", ref_schema("DispatchOutcome")),
    );
    inv_res.insert(
        "202".into(),
        json!({
            "description": "Action accepted and parked pending native Approval",
            "headers": { "Location": { "description": "Pending ApprovalRecord URL", "schema": { "type": "string" } } },
            "content": { "application/json": { "schema": ref_schema("DispatchOutcome") } }
        }),
    );
    paths.insert(
        "/v1/actions/{action}".into(),
        json!({
            "post": {
                "operationId": "invokeAction",
                "summary": "Dispatch a typed Action through the Agent Kernel governance pipeline",
                "parameters": inv_params,
                "requestBody": json_body("InvokeActionBody", "Action invocation payload"),
                "responses": inv_res,
            }
        }),
    );
}

fn add_governance_and_sse_paths(paths: &mut Map<String, Value>) {
    let mut leases_res = err_responses(&[]);
    leases_res.insert(
        "200".into(),
        json_res("Active EditLeases", array_ref_schema("EditLease")),
    );
    paths.insert(
        "/v1/leases".into(),
        json!({ "get": { "operationId": "listEditLeases", "summary": "List active EditLeases", "parameters": trace_params(), "responses": leases_res } }),
    );

    let lease_params = || {
        let mut p = trace_params();
        p.push(param(
            "key",
            "path",
            true,
            ref_schema("SemanticKey"),
            "Target SemanticKey",
        ));
        p
    };
    let mut put_lease = err_responses(&[
        ("400", "Bad Request"),
        ("404", "Target Not Found"),
        ("409", "EditLease Conflict"),
        ("413", "Content Too Large"),
        ("415", "Unsupported Media Type"),
        ("422", "Invalid Lease Parameters"),
    ]);
    put_lease.insert(
        "200".into(),
        json_res("Acquired or renewed EditLease", ref_schema("EditLease")),
    );
    let mut del_lease = err_responses(&[("400", "Bad Request"), ("404", "Lease Not Found")]);
    del_lease.insert("204".into(), json!({ "description": "EditLease released" }));
    paths.insert(
        "/v1/leases/{key}".into(),
        json!({
            "put": { "operationId": "acquireOrRenewEditLease", "summary": "Acquire or renew EditLease", "parameters": lease_params(), "requestBody": json_body("AcquireLeaseBody", "TTL ticks"), "responses": put_lease },
            "delete": { "operationId": "releaseEditLease", "summary": "Release caller's EditLease", "parameters": lease_params(), "responses": del_lease }
        }),
    );

    let mut list_app_params = trace_params();
    list_app_params.push(param(
        "status",
        "query",
        false,
        json!({ "type": "string", "enum": ["pending", "approved", "rejected", "expired", "cancelled", "all"], "default": "pending" }),
        "Approval status filter",
    ));
    let mut list_app_res = err_responses(&[("400", "Bad Request")]);
    list_app_res.insert(
        "200".into(),
        json_res(
            "Matching ApprovalRecords",
            array_ref_schema("ApprovalRecord"),
        ),
    );
    paths.insert(
        "/v1/approvals".into(),
        json!({ "get": { "operationId": "listApprovals", "summary": "List ApprovalRecords", "parameters": list_app_params, "responses": list_app_res } }),
    );

    let id_params = || {
        let mut p = trace_params();
        p.push(param(
            "id",
            "path",
            true,
            json!({ "type": "integer", "minimum": 1 }),
            "Approval numeric id",
        ));
        p
    };
    let mut get_app = err_responses(&[("400", "Bad Request"), ("404", "Approval Not Found")]);
    get_app.insert(
        "200".into(),
        json_res("ApprovalRecord details", ref_schema("ApprovalRecord")),
    );
    paths.insert(
        "/v1/approvals/{id}".into(),
        json!({ "get": { "operationId": "getApproval", "summary": "Fetch ApprovalRecord by id", "parameters": id_params(), "responses": get_app } }),
    );

    for (suffix, op_id, summary, body_schema) in [
        (
            "approve",
            "approveApproval",
            "Approve and execute pending Approval",
            "ApproveDecisionBody",
        ),
        (
            "reject",
            "rejectApproval",
            "Reject pending Approval",
            "ReasonDecisionBody",
        ),
        (
            "cancel",
            "cancelApproval",
            "Cancel pending Approval",
            "ReasonDecisionBody",
        ),
    ] {
        let mut res = err_responses(&[
            ("400", "Bad Request"),
            ("404", "Approval Not Found"),
            ("409", "Approval or Lease Conflict"),
            ("413", "Content Too Large"),
            ("415", "Unsupported Media Type"),
        ]);
        res.insert(
            "200".into(),
            json_res(
                "Approval resolution receipt",
                ref_schema("ApprovalResolutionDto"),
            ),
        );
        paths.insert(
            format!("/v1/approvals/{{id}}/{suffix}"),
            json!({ "post": { "operationId": op_id, "summary": summary, "parameters": id_params(), "requestBody": json_body(body_schema, summary), "responses": res } }),
        );
    }

    let mut log_res = err_responses(&[]);
    log_res.insert(
        "200".into(),
        json!({
            "description": "Deterministic Action Log in NDJSON format",
            "content": { "application/x-ndjson": { "schema": { "type": "string" }, "x-ironside-item-schema": ref_schema("ActionLogEntry") } }
        }),
    );
    paths.insert(
        "/v1/action-log".into(),
        json!({ "get": { "operationId": "exportActionLogNdjson", "summary": "Export Action Log as NDJSON", "parameters": trace_params(), "responses": log_res } }),
    );

    let mut sse_params = trace_params();
    sse_params.push(param(
        "Last-Event-ID",
        "header",
        false,
        json!({ "type": "string" }),
        "WHATWG SSE reconnect cursor",
    ));
    sse_params.push(param(
        "last_revision",
        "query",
        false,
        json!({ "type": "integer", "minimum": 0 }),
        "Fallback reconnect revision cursor",
    ));
    let mut sse_res = err_responses(&[("400", "Bad Request")]);
    sse_res.insert(
        "200".into(),
        json!({
            "description": "WHATWG SSE incremental RFC 6902 patch stream",
            "content": {
                "text/event-stream": {
                    "schema": { "type": "string" },
                    "x-ironside-sse-events": {
                        "connected": ref_schema("SseConnectedEvent"),
                        "patch": ref_schema("RevisionPatch"),
                        "resync": ref_schema("SseResyncEvent"),
                        "approval_update": ref_schema("SseApprovalUpdateEvent")
                    }
                }
            }
        }),
    );
    paths.insert(
        "/v1/events".into(),
        json!({ "get": { "operationId": "streamSemanticEvents", "summary": "Subscribe to incremental RFC 6902 patches via WHATWG SSE", "parameters": sse_params, "responses": sse_res } }),
    );
}
