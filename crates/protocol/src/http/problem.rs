//! RFC 9457 Problem Details (`application/problem+json`) and exact HTTP status mappings.

use axum::response::{IntoResponse, Response};
use http::{HeaderMap, HeaderValue, StatusCode, header};
use ironside_core::agent::{ActionError, Revision};
use ironside_kernel::StoreError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::schema::SchemaValidationError;

pub const MEDIA_TYPE_PROBLEM_JSON: &str = "application/problem+json";

pub const PROBLEM_BAD_REQUEST: &str = "urn:ironside:problem:bad-request";
pub const PROBLEM_UNAUTHORIZED: &str = "urn:ironside:problem:unauthorized";
pub const PROBLEM_PERMISSION_DENIED: &str = "urn:ironside:problem:permission-denied";
pub const PROBLEM_NOT_FOUND: &str = "urn:ironside:problem:not-found";
pub const PROBLEM_METHOD_NOT_ALLOWED: &str = "urn:ironside:problem:method-not-allowed";
pub const PROBLEM_REVISION_CONFLICT: &str = "urn:ironside:problem:revision-conflict";
pub const PROBLEM_LEASE_CONFLICT: &str = "urn:ironside:problem:lease-conflict";
pub const PROBLEM_APPROVAL_CONFLICT: &str = "urn:ironside:problem:approval-conflict";
pub const PROBLEM_PAYLOAD_TOO_LARGE: &str = "urn:ironside:problem:payload-too-large";
pub const PROBLEM_UNSUPPORTED_MEDIA_TYPE: &str = "urn:ironside:problem:unsupported-media-type";
pub const PROBLEM_VALIDATION_FAILED: &str = "urn:ironside:problem:validation-failed";
pub const PROBLEM_INTERNAL_ERROR: &str = "urn:ironside:problem:internal-error";

/// RFC 9457 Problem Details response body shared by all `4xx`/`5xx` HTTP gateway errors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProblemDetails {
    #[serde(rename = "type")]
    pub problem_type: String,
    pub title: String,
    pub status: u16,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traceparent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<Revision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

/// Low-cardinality problem metadata attached to response extensions for observability hooks.
#[derive(Debug, Clone)]
pub(crate) struct ProblemOutcomeExt {
    pub problem_type: String,
    pub error_code: String,
}

/// HTTP response wrapper pairing [`ProblemDetails`] with required RFC 9110 response headers.
///
/// Boxed to keep `Result<Response, ProblemResponse>` stack frames compact on the happy path.
#[derive(Debug, Clone)]
pub struct ProblemResponse {
    pub body: Box<ProblemDetails>,
    pub extra_headers: Box<HeaderMap>,
}

impl ProblemResponse {
    pub fn new(body: ProblemDetails) -> Self {
        Self {
            body: Box::new(body),
            extra_headers: Box::new(HeaderMap::new()),
        }
    }

    pub fn with_header(mut self, name: header::HeaderName, value: &'static str) -> Self {
        self.extra_headers
            .insert(name, HeaderValue::from_static(value));
        self
    }

    pub fn with_header_string(mut self, name: header::HeaderName, value: &str) -> Self {
        if let Ok(hv) = HeaderValue::from_str(value) {
            self.extra_headers.insert(name, hv);
        }
        self
    }
}

impl IntoResponse for ProblemResponse {
    fn into_response(self) -> Response {
        let status =
            StatusCode::from_u16(self.body.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let ext = ProblemOutcomeExt {
            problem_type: self.body.problem_type.clone(),
            error_code: self.body.code.clone(),
        };
        let payload = serde_json::to_vec(self.body.as_ref()).unwrap_or_else(|_| {
            br#"{"type":"urn:ironside:problem:internal-error","title":"Internal Server Error","status":500,"detail":"failed to serialize problem details","code":"internal_error"}"#.to_vec()
        });
        let mut resp = Response::new(axum::body::Body::from(payload));
        *resp.status_mut() = status;
        resp.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(MEDIA_TYPE_PROBLEM_JSON),
        );
        for (name, val) in *self.extra_headers {
            if let Some(key) = name {
                resp.headers_mut().insert(key, val);
            }
        }
        resp.extensions_mut().insert(ext);
        resp
    }
}

impl ProblemDetails {
    fn base(
        status: StatusCode,
        problem_type: &str,
        title: &str,
        code: &str,
        detail: impl Into<String>,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> Self {
        Self {
            problem_type: problem_type.to_string(),
            title: title.to_string(),
            status: status.as_u16(),
            detail: detail.into(),
            instance: instance.map(ToString::to_string),
            code: code.to_string(),
            traceparent: traceparent.map(ToString::to_string),
            revision: None,
            errors: None,
            details: None,
        }
    }

    pub fn bad_request(
        detail: impl Into<String>,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        ProblemResponse::new(Self::base(
            StatusCode::BAD_REQUEST,
            PROBLEM_BAD_REQUEST,
            "Bad Request",
            "bad_request",
            detail,
            instance,
            traceparent,
        ))
    }

    pub fn unauthorized(
        detail: impl Into<String>,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        ProblemResponse::new(Self::base(
            StatusCode::UNAUTHORIZED,
            PROBLEM_UNAUTHORIZED,
            "Unauthorized",
            "unauthorized",
            detail,
            instance,
            traceparent,
        ))
        .with_header(header::WWW_AUTHENTICATE, "Bearer")
    }

    pub fn not_found(
        code: &str,
        detail: impl Into<String>,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        ProblemResponse::new(Self::base(
            StatusCode::NOT_FOUND,
            PROBLEM_NOT_FOUND,
            "Not Found",
            code,
            detail,
            instance,
            traceparent,
        ))
    }

    pub fn method_not_allowed(
        allow: &str,
        detail: impl Into<String>,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        ProblemResponse::new(Self::base(
            StatusCode::METHOD_NOT_ALLOWED,
            PROBLEM_METHOD_NOT_ALLOWED,
            "Method Not Allowed",
            "method_not_allowed",
            detail,
            instance,
            traceparent,
        ))
        .with_header_string(header::ALLOW, allow)
    }

    pub fn precondition_failed(
        expected: Option<Revision>,
        current: Revision,
        detail: impl Into<String>,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        let mut body = Self::base(
            StatusCode::PRECONDITION_FAILED,
            PROBLEM_REVISION_CONFLICT,
            "Precondition Failed",
            "precondition_failed",
            detail,
            instance,
            traceparent,
        );
        body.revision = Some(current);
        body.details = Some(json!({
            "code": "precondition_failed",
            "expected": expected,
            "current": current,
        }));
        ProblemResponse::new(body)
    }

    pub fn payload_too_large(
        detail: impl Into<String>,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        ProblemResponse::new(Self::base(
            StatusCode::PAYLOAD_TOO_LARGE,
            PROBLEM_PAYLOAD_TOO_LARGE,
            "Content Too Large",
            "payload_too_large",
            detail,
            instance,
            traceparent,
        ))
    }

    pub fn unsupported_media_type(
        detail: impl Into<String>,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        ProblemResponse::new(Self::base(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            PROBLEM_UNSUPPORTED_MEDIA_TYPE,
            "Unsupported Media Type",
            "unsupported_media_type",
            detail,
            instance,
            traceparent,
        ))
    }

    pub fn validation_failed(
        code: &str,
        detail: impl Into<String>,
        errors: Vec<String>,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        let mut body = Self::base(
            StatusCode::UNPROCESSABLE_ENTITY,
            PROBLEM_VALIDATION_FAILED,
            "Unprocessable Content",
            code,
            detail,
            instance,
            traceparent,
        );
        body.errors = Some(errors);
        ProblemResponse::new(body)
    }

    pub fn internal_error(
        code: &str,
        detail: impl Into<String>,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        ProblemResponse::new(Self::base(
            StatusCode::INTERNAL_SERVER_ERROR,
            PROBLEM_INTERNAL_ERROR,
            "Internal Server Error",
            code,
            detail,
            instance,
            traceparent,
        ))
    }

    pub fn from_schema_error(
        err: SchemaValidationError,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        match err {
            SchemaValidationError::ValidationFailed(errors) => Self::validation_failed(
                "schema_validation_failed",
                format!(
                    "action params failed JSON Schema validation: {}",
                    errors.join("; ")
                ),
                errors,
                instance,
                traceparent,
            ),
            SchemaValidationError::InvalidSchema(msg) => Self::internal_error(
                "invalid_schema",
                format!("invalid JSON Schema Draft 2020-12: {msg}"),
                instance,
                traceparent,
            ),
        }
    }

    pub fn from_store_error(
        err: StoreError,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        let mut body = Self::base(
            StatusCode::INTERNAL_SERVER_ERROR,
            PROBLEM_INTERNAL_ERROR,
            "Internal Server Error",
            "storage_failed",
            err.to_string(),
            instance,
            traceparent,
        );
        body.details = Some(json!({
            "code": "storage_failed",
            "reason": err.to_string(),
        }));
        ProblemResponse::new(body)
    }

    pub fn from_action_error(
        err: ActionError,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        Self::from_action_error_with_if_match(err, false, instance, traceparent)
    }

    pub fn from_action_error_with_if_match(
        err: ActionError,
        via_if_match: bool,
        instance: Option<&str>,
        traceparent: Option<&str>,
    ) -> ProblemResponse {
        let detail = err.to_string();
        let serialized_details = serde_json::to_value(&err).ok();
        let (status, problem_type, title, code, revision, errors) = match &err {
            ActionError::UnknownAction { .. } => (
                StatusCode::NOT_FOUND,
                PROBLEM_NOT_FOUND,
                "Not Found",
                "unknown_action",
                None,
                None,
            ),
            ActionError::InvalidParams { reason } => (
                StatusCode::UNPROCESSABLE_ENTITY,
                PROBLEM_VALIDATION_FAILED,
                "Unprocessable Content",
                "invalid_params",
                None,
                Some(vec![reason.clone()]),
            ),
            ActionError::TargetNotFound { .. } => (
                StatusCode::NOT_FOUND,
                PROBLEM_NOT_FOUND,
                "Not Found",
                "target_not_found",
                None,
                None,
            ),
            ActionError::RevisionConflict { current, .. } if via_if_match => (
                StatusCode::PRECONDITION_FAILED,
                PROBLEM_REVISION_CONFLICT,
                "Precondition Failed",
                "precondition_failed",
                Some(*current),
                None,
            ),
            ActionError::RevisionConflict { current, .. } => (
                StatusCode::CONFLICT,
                PROBLEM_REVISION_CONFLICT,
                "Revision Conflict",
                "revision_conflict",
                Some(*current),
                None,
            ),
            ActionError::LeaseConflict { .. } => (
                StatusCode::CONFLICT,
                PROBLEM_LEASE_CONFLICT,
                "Edit Lease Conflict",
                "lease_conflict",
                None,
                None,
            ),
            ActionError::PermissionDenied { .. } => (
                StatusCode::FORBIDDEN,
                PROBLEM_PERMISSION_DENIED,
                "Forbidden",
                "permission_denied",
                None,
                None,
            ),
            ActionError::ApprovalNotFound { .. } => (
                StatusCode::NOT_FOUND,
                PROBLEM_NOT_FOUND,
                "Not Found",
                "approval_not_found",
                None,
                None,
            ),
            ActionError::ApprovalNotPending { .. } => (
                StatusCode::CONFLICT,
                PROBLEM_APPROVAL_CONFLICT,
                "Approval Conflict",
                "approval_not_pending",
                None,
                None,
            ),
            ActionError::ApprovalStale { current, .. } => (
                StatusCode::CONFLICT,
                PROBLEM_APPROVAL_CONFLICT,
                "Approval Conflict",
                "approval_stale",
                Some(*current),
                None,
            ),
            ActionError::ExecutionFailed { .. } => (
                StatusCode::INTERNAL_SERVER_ERROR,
                PROBLEM_INTERNAL_ERROR,
                "Internal Server Error",
                "execution_failed",
                None,
                None,
            ),
            ActionError::InvalidSemanticTree { .. } => (
                StatusCode::INTERNAL_SERVER_ERROR,
                PROBLEM_INTERNAL_ERROR,
                "Internal Server Error",
                "invalid_semantic_tree",
                None,
                None,
            ),
            ActionError::StorageFailed { .. } => (
                StatusCode::INTERNAL_SERVER_ERROR,
                PROBLEM_INTERNAL_ERROR,
                "Internal Server Error",
                "storage_failed",
                None,
                None,
            ),
        };

        let mut body = Self::base(
            status,
            problem_type,
            title,
            code,
            detail,
            instance,
            traceparent,
        );
        body.revision = revision;
        body.errors = errors;
        body.details = serialized_details;
        ProblemResponse::new(body)
    }
}
