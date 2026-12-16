//! Pluggable HTTP `Actor` authentication and unified Default-Deny `CapabilityPolicy` guards.

use std::fmt;

use http::{HeaderMap, header};
use ironside_core::agent::{ActionError, ActionRisk, Actor, ActorKind, CapabilityEffect};
use ironside_core::semantic::SemanticKey;
use ironside_kernel::KernelHandle;

use super::problem::{ProblemDetails, ProblemResponse};

/// Reserved capability names evaluated through `AgentKernel`'s unified Default-Deny policy.
pub const CAP_SEMANTIC_OBSERVE: &str = "semantic.observe";
pub const CAP_SEMANTIC_SUBSCRIBE: &str = "semantic.subscribe";
pub const CAP_LEASE_MANAGE: &str = "lease.manage";
pub const CAP_APPROVAL_READ: &str = "approval.read";
pub const CAP_ACTION_LOG_EXPORT: &str = "action_log.export";

pub const HEADER_ACTOR_KIND: &str = "x-ironside-actor-kind";
pub const HEADER_ACTOR_ID: &str = "x-ironside-actor-id";
pub const HEADER_ACTOR_SESSION_ID: &str = "x-ironside-session-id";

/// Authentication failure mapped to RFC 9457 `401 Unauthorized` + `WWW-Authenticate: Bearer`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    MissingCredentials,
    InvalidCredentials(String),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCredentials => write!(f, "missing Authorization Bearer credentials"),
            Self::InvalidCredentials(msg) => write!(f, "invalid credentials: {msg}"),
        }
    }
}

impl std::error::Error for AuthError {}

/// Pluggable authenticator resolving a trusted [`Actor`] from incoming HTTP request headers.
pub trait HttpActorAuthenticator: Send + Sync + 'static {
    fn authenticate(&self, headers: &HeaderMap) -> Result<Actor, AuthError>;

    /// Returns `true` for authenticators that MUST only be bound to loopback interfaces.
    fn is_loopback_only(&self) -> bool {
        false
    }

    /// Returns `true` when at least one credential or explicit remote strategy is configured.
    fn is_configured_for_remote(&self) -> bool {
        true
    }
}

/// Default Bearer-token authenticator using constant-time byte comparison across all entries.
///
/// An empty token table denies every request with `401 Unauthorized` (Default-Deny).
#[derive(Debug, Clone, Default)]
pub struct StaticTokenAuthenticator {
    entries: Vec<(String, Actor)>,
}

impl StaticTokenAuthenticator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a static Bearer token mapped to a trusted [`Actor`].
    ///
    /// Panics if `token` is empty or contains whitespace.
    pub fn with_token(mut self, token: impl Into<String>, actor: Actor) -> Self {
        let token = token.into();
        assert!(
            !token.is_empty() && !token.bytes().any(|b| b.is_ascii_whitespace()),
            "Bearer token must be non-empty and contain no whitespace"
        );
        self.entries.retain(|(existing, _)| existing != &token);
        self.entries.push((token, actor));
        self
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl HttpActorAuthenticator for StaticTokenAuthenticator {
    fn authenticate(&self, headers: &HeaderMap) -> Result<Actor, AuthError> {
        let raw = headers
            .get(header::AUTHORIZATION)
            .ok_or(AuthError::MissingCredentials)?;
        let header_str = raw
            .to_str()
            .map_err(|_| AuthError::InvalidCredentials("non-ASCII Authorization header".into()))?;
        let candidate = extract_bearer_token(header_str)
            .ok_or_else(|| AuthError::InvalidCredentials("expected Bearer scheme".into()))?;

        let mut matched: Option<&Actor> = None;
        for (stored_token, actor) in &self.entries {
            if constant_time_eq(candidate.as_bytes(), stored_token.as_bytes()) {
                matched = Some(actor);
            }
        }
        matched
            .cloned()
            .ok_or_else(|| AuthError::InvalidCredentials("unrecognized Bearer token".into()))
    }

    fn is_configured_for_remote(&self) -> bool {
        !self.entries.is_empty()
    }
}

/// Opt-in loopback-only authenticator reading `X-Ironside-Actor-*` headers for local development.
///
/// Never enabled by default; binding to a non-loopback address with this authenticator is rejected.
#[derive(Debug, Default, Clone, Copy)]
pub struct LoopbackHeaderAuthenticator;

impl HttpActorAuthenticator for LoopbackHeaderAuthenticator {
    fn authenticate(&self, headers: &HeaderMap) -> Result<Actor, AuthError> {
        let raw_kind = headers
            .get(HEADER_ACTOR_KIND)
            .ok_or(AuthError::MissingCredentials)?
            .to_str()
            .map_err(|_| AuthError::InvalidCredentials("invalid actor kind header".into()))?;
        let raw_id = headers
            .get(HEADER_ACTOR_ID)
            .ok_or(AuthError::MissingCredentials)?
            .to_str()
            .map_err(|_| AuthError::InvalidCredentials("invalid actor id header".into()))?
            .trim();
        if raw_id.is_empty() {
            return Err(AuthError::InvalidCredentials(
                "actor id header must not be empty".into(),
            ));
        }
        let kind = match raw_kind.trim().to_ascii_lowercase().as_str() {
            "human" => ActorKind::Human,
            "agent" => ActorKind::Agent,
            "system" => ActorKind::System,
            "plugin" => ActorKind::Plugin,
            other => {
                return Err(AuthError::InvalidCredentials(format!(
                    "unknown actor kind `{other}`"
                )));
            }
        };
        let mut actor = match kind {
            ActorKind::Human => Actor::human(raw_id),
            ActorKind::Agent => Actor::agent(raw_id),
            ActorKind::System => Actor::system(raw_id),
            ActorKind::Plugin => Actor::plugin(raw_id),
        };
        if let Some(session) = headers.get(HEADER_ACTOR_SESSION_ID) {
            let s = session
                .to_str()
                .map_err(|_| AuthError::InvalidCredentials("invalid session id header".into()))?
                .trim();
            if !s.is_empty() {
                actor = actor.with_session(s);
            }
        }
        Ok(actor)
    }

    fn is_loopback_only(&self) -> bool {
        true
    }

    fn is_configured_for_remote(&self) -> bool {
        false
    }
}

/// Evaluates the kernel's Default-Deny `CapabilityPolicy` for non-Action HTTP endpoints.
pub async fn require_capability(
    kernel: &KernelHandle,
    actor: &Actor,
    capability: &str,
    risk: ActionRisk,
    target: Option<SemanticKey>,
    instance: &str,
    traceparent: Option<&str>,
) -> Result<(), ProblemResponse> {
    let effect = kernel
        .evaluate_capability(actor.clone(), capability.to_string(), risk, target)
        .await;
    match effect {
        CapabilityEffect::Allow => Ok(()),
        CapabilityEffect::Deny | CapabilityEffect::RequireApproval => {
            Err(ProblemDetails::from_action_error(
                ActionError::PermissionDenied {
                    actor: actor.clone(),
                    action: capability.to_string(),
                    reason: format!("capability `{capability}` is not allowed by kernel policy"),
                },
                Some(instance),
                traceparent,
            ))
        }
    }
}

fn extract_bearer_token(header_val: &str) -> Option<&str> {
    let (scheme, rest) = header_val.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = rest.trim();
    if token.is_empty() || token.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }
    Some(token)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let max_len = a.len().max(b.len());
    let mut diff = a.len() ^ b.len();
    for i in 0..max_len {
        let ba = a.get(i).copied().unwrap_or(0);
        let bb = b.get(i).copied().unwrap_or(0);
        diff |= usize::from(ba ^ bb);
    }
    diff == 0
}
