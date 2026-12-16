//! HTTP-specific request/response DTOs and RFC 9110 `ETag` / conditional header helpers.

use http::{HeaderMap, HeaderValue, header};
use ironside_core::agent::{ActionOutcome, ApprovalRecord, Revision, SemanticSummary};
use ironside_core::semantic::SemanticKey;
use ironside_kernel::ApprovalResolution;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const HEADER_REVISION: &str = "x-ironside-revision";

/// Minimal readiness payload returned by `GET /healthz`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HealthResponse {
    pub status: String,
    pub app_id: String,
    pub app_version: String,
    pub revision: Revision,
}

fn default_empty_object() -> Value {
    json!({})
}

/// Request body for `POST /v1/actions/{action}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InvokeActionBody {
    #[serde(default = "default_empty_object")]
    pub params: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<SemanticKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<Revision>,
}

/// Request body for `PUT /v1/leases/{*key}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AcquireLeaseBody {
    pub ttl_ticks: u64,
}

/// Request body for `POST /v1/approvals/{id}/approve`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApproveDecisionBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Request body for `POST /v1/approvals/{id}/reject` and `/cancel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReasonDecisionBody {
    pub reason: String,
}

/// Response body returned by `POST /v1/approvals/{id}/{approve,reject,cancel}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApprovalResolutionDto {
    pub approval: ApprovalRecord,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<ActionOutcome>,
}

impl From<ApprovalResolution> for ApprovalResolutionDto {
    fn from(value: ApprovalResolution) -> Self {
        Self {
            approval: value.approval,
            outcome: value.outcome,
        }
    }
}

/// Payload for SSE `event: connected`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SseConnectedEvent {
    pub revision: Revision,
}

/// Payload for SSE `event: resync` when a subscriber cursor falls outside the patch window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SseResyncEvent {
    pub reason: String,
    pub current_revision: Revision,
    pub summary: SemanticSummary,
}

/// Payload for SSE `event: approval_update` (emitted without an SSE `id:` field).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SseApprovalUpdateEvent {
    pub revision: Revision,
    pub pending_approvals: usize,
}

/// Parsed RFC 9110 `If-Match` precondition over kernel revisions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IfMatchCondition {
    Any,
    Revisions(Vec<Revision>),
    /// Syntax-valid weak entity tag (or non-matching opaque strong tag) that fails strong comparison.
    NeverMatches,
}

pub fn format_revision_etag(revision: Revision) -> String {
    format!("\"rev-{}\"", revision.value())
}

pub fn insert_revision_headers(headers: &mut HeaderMap, revision: Revision, include_etag: bool) {
    if let Ok(val) = HeaderValue::from_str(&revision.value().to_string()) {
        headers.insert(header::HeaderName::from_static(HEADER_REVISION), val);
    }
    if include_etag && let Ok(etag) = HeaderValue::from_str(&format_revision_etag(revision)) {
        headers.insert(header::ETAG, etag);
    }
}

/// Evaluates RFC 9110 §13.1.2 `If-None-Match` using weak comparison against `current`.
pub fn if_none_match_matches(headers: &HeaderMap, current: Revision) -> bool {
    let mut saw = false;
    for raw_val in headers.get_all(header::IF_NONE_MATCH) {
        let Ok(s) = raw_val.to_str() else {
            continue;
        };
        saw = true;
        for token in split_etag_list(s) {
            if token == "*" {
                return true;
            }
            if parse_etag_revision(token, true) == Some(current) {
                return true;
            }
        }
    }
    let _ = saw;
    false
}

/// Parses RFC 9110 §13.1.1 `If-Match` header using strong comparison semantics.
pub fn parse_if_match(headers: &HeaderMap) -> Result<Option<IfMatchCondition>, String> {
    let values: Vec<_> = headers.get_all(header::IF_MATCH).iter().collect();
    if values.is_empty() {
        return Ok(None);
    }

    let mut revisions = Vec::new();
    let mut saw_any = false;
    let mut saw_valid_tag = false;

    for raw_val in values {
        let s = raw_val
            .to_str()
            .map_err(|_| "If-Match header must be valid ASCII/UTF-8".to_string())?;
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err("If-Match header must not be empty".to_string());
        }
        for token in split_etag_list(trimmed) {
            if token == "*" {
                saw_any = true;
                saw_valid_tag = true;
                continue;
            }
            if is_valid_quoted_etag(token) {
                saw_valid_tag = true;
                if let Some(rev) = parse_etag_revision(token, false) {
                    revisions.push(rev);
                }
            } else {
                return Err(format!("invalid If-Match entity-tag `{token}`"));
            }
        }
    }

    if !saw_valid_tag {
        return Err("If-Match header contains no valid entity-tag".to_string());
    }
    if saw_any {
        return Ok(Some(IfMatchCondition::Any));
    }
    if revisions.is_empty() {
        return Ok(Some(IfMatchCondition::NeverMatches));
    }
    Ok(Some(IfMatchCondition::Revisions(revisions)))
}

fn split_etag_list(raw: &str) -> Vec<&str> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

fn is_valid_quoted_etag(token: &str) -> bool {
    let inner = token.strip_prefix("W/").unwrap_or(token);
    inner.len() >= 2 && inner.starts_with('"') && inner.ends_with('"')
}

fn parse_etag_revision(token: &str, allow_weak: bool) -> Option<Revision> {
    let stripped = if let Some(rest) = token.strip_prefix("W/") {
        if !allow_weak {
            return None;
        }
        rest
    } else {
        token
    };
    let unquoted = stripped.strip_prefix('"')?.strip_suffix('"')?;
    let num = unquoted.strip_prefix("rev-")?;
    num.parse::<u64>().ok().map(Revision::new)
}

/// Percent-decodes a wildcard `{*key}` path segment and validates it as a [`SemanticKey`].
pub fn decode_semantic_key_path(raw: &str) -> Result<SemanticKey, String> {
    let trimmed = raw.strip_prefix('/').unwrap_or(raw);
    let decoded = percent_decode(trimmed)?;
    SemanticKey::new(decoded).map_err(|err| format!("invalid semantic key in path: {err}"))
}

/// Decodes `application/x-www-form-urlencoded` query string pairs without collapsing repeated keys.
pub fn parse_query_pairs(raw: Option<&str>) -> Result<Vec<(String, String)>, String> {
    let Some(qs) = raw else {
        return Ok(Vec::new());
    };
    if qs.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        let key = percent_decode_query(k)?;
        let val = percent_decode_query(v)?;
        out.push((key, val));
    }
    Ok(out)
}

pub fn percent_decode(input: &str) -> Result<String, String> {
    percent_decode_inner(input, false)
}

fn percent_decode_query(input: &str) -> Result<String, String> {
    percent_decode_inner(input, true)
}

fn percent_decode_inner(input: &str, plus_as_space: bool) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err("truncated percent-encoding sequence".to_string());
                }
                let hi = hex_nibble(bytes[i + 1])?;
                let lo = hex_nibble(bytes[i + 2])?;
                out.push((hi << 4) | lo);
                i += 3;
            }
            b'+' if plus_as_space => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| "percent-decoded string is not valid UTF-8".to_string())
}

fn hex_nibble(b: u8) -> Result<u8, String> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(format!(
            "invalid hex digit `{}` in percent-encoding",
            b as char
        )),
    }
}
