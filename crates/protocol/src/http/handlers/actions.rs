//! Authorized Action catalog (`GET /v1/actions`) and Draft 2020-12 validated dispatch (`POST /v1/actions/{action}`).

use axum::Json;
use axum::body::Body;
use axum::extract::{Extension, Path, State};
use axum::response::{IntoResponse, Response};
use http::{HeaderMap, HeaderValue, StatusCode, header};
use ironside_core::agent::{ActionError, ActionRequest, DispatchOutcome, Revision};

use super::{RequestContext, authenticate_request, extract_json_body};
use crate::http::GatewayState;
use crate::http::dto::{
    IfMatchCondition, InvokeActionBody, insert_revision_headers, parse_if_match, percent_decode,
};
use crate::http::problem::{ProblemDetails, ProblemResponse};
use crate::schema::{
    ensure_draft_2020_12_schema_tag, validate_action_input_params, validate_action_output,
};

pub(super) async fn list_actions(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let rev = state.kernel.snapshot().await.revision;
    let mut actions = state.kernel.actions(Some(actor)).await;
    for desc in &mut actions {
        ensure_draft_2020_12_schema_tag(&mut desc.input_schema);
        if let Some(output_schema) = &mut desc.output_schema {
            ensure_draft_2020_12_schema_tag(output_schema);
        }
    }
    let mut resp = Json(actions).into_response();
    insert_revision_headers(resp.headers_mut(), rev, true);
    Ok(resp)
}

pub(super) async fn invoke_action(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    Path(raw_action): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    let action = percent_decode(&raw_action)
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;

    let payload: InvokeActionBody = extract_json_body(&state, &headers, body, &ctx).await?;
    let if_match = parse_if_match(&headers)
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;

    let (expected_revision, via_if_match) =
        resolve_optimistic_precondition(&state, if_match, payload.expected_revision, &ctx).await?;

    let descriptor = state
        .kernel
        .actions(None)
        .await
        .into_iter()
        .find(|d| d.name == action)
        .ok_or_else(|| {
            ProblemDetails::from_action_error(
                ActionError::UnknownAction {
                    action: action.clone(),
                },
                Some(&ctx.instance),
                tp,
            )
        })?;

    validate_action_input_params(&descriptor, &payload.params)
        .map_err(|err| ProblemDetails::from_schema_error(err, Some(&ctx.instance), tp))?;

    let mut request = ActionRequest::new(actor, action, payload.params);
    if let Some(target) = payload.target {
        request = request.with_target(target);
    }
    if let Some(rev) = expected_revision {
        request = request.with_expected_revision(rev);
    }
    if let Some(trace) = ctx.outbound_trace() {
        request = request.with_trace(trace);
    }

    let outcome = state.kernel.dispatch(request).await.map_err(|err| {
        ProblemDetails::from_action_error_with_if_match(err, via_if_match, Some(&ctx.instance), tp)
    })?;

    match outcome {
        DispatchOutcome::Applied(applied) => {
            validate_action_output(&descriptor, &applied.output).map_err(|err| {
                ProblemDetails::internal_error(
                    "output_schema_violation",
                    format!(
                        "action `{}` output violated output_schema: {err}",
                        descriptor.name
                    ),
                    Some(&ctx.instance),
                    tp,
                )
            })?;
            let new_rev = applied.revision;
            let mut resp = Json(DispatchOutcome::Applied(applied)).into_response();
            insert_revision_headers(resp.headers_mut(), new_rev, true);
            Ok(resp)
        }
        DispatchOutcome::PendingApproval(record) => {
            let location = format!("/v1/approvals/{}", record.id.value());
            let mut resp = (
                StatusCode::ACCEPTED,
                Json(DispatchOutcome::PendingApproval(record)),
            )
                .into_response();
            if let Ok(hv) = HeaderValue::from_str(&location) {
                resp.headers_mut().insert(header::LOCATION, hv);
            }
            Ok(resp)
        }
    }
}

async fn resolve_optimistic_precondition(
    state: &GatewayState,
    if_match: Option<IfMatchCondition>,
    body_expected: Option<Revision>,
    ctx: &RequestContext,
) -> Result<(Option<Revision>, bool), ProblemResponse> {
    let tp = ctx.response_traceparent();
    match if_match {
        None => Ok((body_expected, false)),
        Some(IfMatchCondition::Any) => Ok((body_expected, false)),
        Some(IfMatchCondition::NeverMatches) => {
            let current = state.kernel.snapshot().await.revision;
            Err(ProblemDetails::precondition_failed(
                body_expected,
                current,
                format!("If-Match precondition failed at current revision `{current}`"),
                Some(&ctx.instance),
                tp,
            ))
        }
        Some(IfMatchCondition::Revisions(revs)) => {
            if let Some(body_rev) = body_expected
                && !revs.contains(&body_rev)
            {
                return Err(ProblemDetails::bad_request(
                    format!(
                        "conflicting revision preconditions: If-Match does not match body expected_revision `{body_rev}`"
                    ),
                    Some(&ctx.instance),
                    tp,
                ));
            }
            if revs.len() == 1 {
                return Ok((Some(revs[0]), true));
            }
            let current = state.kernel.snapshot().await.revision;
            if revs.contains(&current) {
                Ok((Some(current), true))
            } else {
                Err(ProblemDetails::precondition_failed(
                    revs.first().copied(),
                    current,
                    format!("If-Match precondition failed at current revision `{current}`"),
                    Some(&ctx.instance),
                    tp,
                ))
            }
        }
    }
}
