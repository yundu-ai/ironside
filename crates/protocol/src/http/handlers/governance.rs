//! Governance (`EditLease`, `Approval`) and deterministic NDJSON `Action Log` export endpoints.

use axum::Json;
use axum::body::Body;
use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use http::{HeaderMap, HeaderValue, StatusCode, header};
use ironside_core::agent::{ActionError, ActionRisk, ApprovalDecision, ApprovalId, ApprovalStatus};

use super::{RequestContext, authenticate_request, extract_json_body};
use crate::http::GatewayState;
use crate::http::auth::{
    CAP_ACTION_LOG_EXPORT, CAP_APPROVAL_READ, CAP_LEASE_MANAGE, CAP_SEMANTIC_OBSERVE,
    require_capability,
};
use crate::http::dto::{
    AcquireLeaseBody, ApprovalResolutionDto, ApproveDecisionBody, ReasonDecisionBody,
    decode_semantic_key_path, insert_revision_headers, parse_query_pairs,
};
use crate::http::problem::{ProblemDetails, ProblemResponse};

pub const MEDIA_TYPE_NDJSON: &str = "application/x-ndjson; charset=utf-8";

pub(super) async fn list_leases(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    require_capability(
        &state.kernel,
        &actor,
        CAP_SEMANTIC_OBSERVE,
        ActionRisk::Read,
        None,
        &ctx.instance,
        tp,
    )
    .await?;

    let snap = state.kernel.snapshot().await;
    let mut resp = Json(snap.active_leases).into_response();
    insert_revision_headers(resp.headers_mut(), snap.revision, false);
    Ok(resp)
}

pub(super) async fn acquire_lease(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    Path(raw_key): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    let key = decode_semantic_key_path(&raw_key)
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;

    require_capability(
        &state.kernel,
        &actor,
        CAP_LEASE_MANAGE,
        ActionRisk::Write,
        Some(key.clone()),
        &ctx.instance,
        tp,
    )
    .await?;

    let payload: AcquireLeaseBody = extract_json_body(&state, &headers, body, &ctx).await?;
    if payload.ttl_ticks == 0 {
        return Err(ProblemDetails::validation_failed(
            "invalid_params",
            "ttl_ticks must be greater than or equal to 1",
            vec!["ttl_ticks must be >= 1".to_string()],
            Some(&ctx.instance),
            tp,
        ));
    }

    let lease = state
        .kernel
        .acquire_edit_lease(key, actor, payload.ttl_ticks)
        .await
        .map_err(|err| ProblemDetails::from_action_error(err, Some(&ctx.instance), tp))?;

    Ok(Json(lease).into_response())
}

pub(super) async fn release_lease(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    Path(raw_key): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    let key = decode_semantic_key_path(&raw_key)
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;

    require_capability(
        &state.kernel,
        &actor,
        CAP_LEASE_MANAGE,
        ActionRisk::Write,
        Some(key.clone()),
        &ctx.instance,
        tp,
    )
    .await?;

    let released = state.kernel.release_edit_lease(key.clone(), actor).await;
    if released {
        Ok(StatusCode::NO_CONTENT.into_response())
    } else {
        Err(ProblemDetails::not_found(
            "not_found",
            format!("no active edit lease held by caller on `{key}`"),
            Some(&ctx.instance),
            tp,
        ))
    }
}

pub(super) async fn list_approvals(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    require_capability(
        &state.kernel,
        &actor,
        CAP_APPROVAL_READ,
        ActionRisk::Read,
        None,
        &ctx.instance,
        tp,
    )
    .await?;

    let status_filter = parse_approval_status_query(raw_query.as_deref())
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;

    let rev = state.kernel.snapshot().await.revision;
    let all = state.kernel.approvals().await;
    let filtered: Vec<_> = match status_filter {
        Some(status) => all.into_iter().filter(|rec| rec.status == status).collect(),
        None => all,
    };

    let mut resp = Json(filtered).into_response();
    insert_revision_headers(resp.headers_mut(), rev, false);
    Ok(resp)
}

pub(super) async fn get_approval(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    Path(raw_id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    require_capability(
        &state.kernel,
        &actor,
        CAP_APPROVAL_READ,
        ActionRisk::Read,
        None,
        &ctx.instance,
        tp,
    )
    .await?;

    let id = parse_approval_id(&raw_id)
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;

    let record = state
        .kernel
        .approvals()
        .await
        .into_iter()
        .find(|rec| rec.id == id)
        .ok_or_else(|| {
            ProblemDetails::from_action_error(
                ActionError::ApprovalNotFound { id },
                Some(&ctx.instance),
                tp,
            )
        })?;

    Ok(Json(record).into_response())
}

pub(super) async fn approve_approval(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    Path(raw_id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    let id = parse_approval_id(&raw_id)
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;
    let payload: ApproveDecisionBody = extract_json_body(&state, &headers, body, &ctx).await?;
    decide_approval_common(
        state,
        ctx,
        id,
        actor,
        ApprovalDecision::Approve {
            reason: payload.reason,
        },
    )
    .await
}

pub(super) async fn reject_approval(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    Path(raw_id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    let id = parse_approval_id(&raw_id)
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;
    let payload: ReasonDecisionBody = extract_json_body(&state, &headers, body, &ctx).await?;
    decide_approval_common(
        state,
        ctx,
        id,
        actor,
        ApprovalDecision::Reject {
            reason: payload.reason,
        },
    )
    .await
}

pub(super) async fn cancel_approval(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    Path(raw_id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    let id = parse_approval_id(&raw_id)
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;
    let payload: ReasonDecisionBody = extract_json_body(&state, &headers, body, &ctx).await?;
    decide_approval_common(
        state,
        ctx,
        id,
        actor,
        ApprovalDecision::Cancel {
            reason: payload.reason,
        },
    )
    .await
}

async fn decide_approval_common(
    state: GatewayState,
    ctx: RequestContext,
    id: ApprovalId,
    actor: ironside_core::agent::Actor,
    decision: ApprovalDecision,
) -> Result<Response, ProblemResponse> {
    let tp = ctx.response_traceparent();
    let resolution = state
        .kernel
        .decide_approval(id, actor, decision)
        .await
        .map_err(|err| ProblemDetails::from_action_error(err, Some(&ctx.instance), tp))?;

    let dto = ApprovalResolutionDto::from(resolution);
    let (rev, include_etag) = match &dto.outcome {
        Some(outcome) => (outcome.revision, true),
        None => (state.kernel.snapshot().await.revision, false),
    };
    let mut resp = Json(dto).into_response();
    insert_revision_headers(resp.headers_mut(), rev, include_etag);
    Ok(resp)
}

pub(super) async fn export_action_log(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    require_capability(
        &state.kernel,
        &actor,
        CAP_ACTION_LOG_EXPORT,
        ActionRisk::Read,
        None,
        &ctx.instance,
        tp,
    )
    .await?;

    let rev = state.kernel.snapshot().await.revision;
    let ndjson = state
        .kernel
        .export_action_log_ndjson()
        .await
        .map_err(|err| ProblemDetails::from_store_error(err, Some(&ctx.instance), tp))?;

    let mut resp = Response::new(Body::from(ndjson));
    *resp.status_mut() = StatusCode::OK;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(MEDIA_TYPE_NDJSON),
    );
    insert_revision_headers(resp.headers_mut(), rev, false);
    Ok(resp)
}

fn parse_approval_id(raw: &str) -> Result<ApprovalId, String> {
    raw.parse::<u64>()
        .map(ApprovalId::new)
        .map_err(|_| format!("invalid approval id `{raw}`: expected unsigned integer"))
}

/// Returns `Ok(Some(status))` for a specific status filter, or `Ok(None)` for `status=all`.
fn parse_approval_status_query(raw: Option<&str>) -> Result<Option<ApprovalStatus>, String> {
    let pairs = parse_query_pairs(raw)?;
    let mut filter: Option<Option<ApprovalStatus>> = None;
    for (k, v) in pairs {
        if k != "status" {
            return Err(format!("unknown query parameter `{k}`"));
        }
        let parsed = match v.as_str() {
            "pending" => Some(ApprovalStatus::Pending),
            "approved" => Some(ApprovalStatus::Approved),
            "rejected" => Some(ApprovalStatus::Rejected),
            "expired" => Some(ApprovalStatus::Expired),
            "cancelled" => Some(ApprovalStatus::Cancelled),
            "all" => None,
            other => {
                return Err(format!(
                    "invalid approval status `{other}`: expected pending, approved, rejected, expired, cancelled, or all"
                ));
            }
        };
        filter = Some(parsed);
    }
    Ok(filter.unwrap_or(Some(ApprovalStatus::Pending)))
}
