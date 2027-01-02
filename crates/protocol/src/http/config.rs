//! HTTP/SSE gateway configuration and bind-address safety guards.

use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use super::auth::{HttpActorAuthenticator, StaticTokenAuthenticator};
use super::hooks::{HttpObservabilityHook, NoopObservabilityHook};

pub const DEFAULT_MAX_BODY_BYTES: usize = 1024 * 1024;
pub const DEFAULT_SSE_BROADCAST_CAPACITY: usize = 256;
pub const DEFAULT_SSE_KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(15);
pub const DEFAULT_SSE_RETRY_MS: u64 = 3_000;
pub const DEFAULT_MCP_MAX_SESSIONS: usize = 256;
pub const DEFAULT_MCP_SESSION_IDLE_TTL: Duration = Duration::from_secs(30 * 60);

/// Startup, bind-safety, or runtime errors raised by the HTTP/SSE gateway server.
#[derive(Debug)]
pub enum HttpServerError {
    UnsafeBind(String),
    Io(std::io::Error),
    Runtime(String),
}

impl fmt::Display for HttpServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsafeBind(msg) => write!(f, "unsafe HTTP gateway bind configuration: {msg}"),
            Self::Io(err) => write!(f, "HTTP gateway I/O error: {err}"),
            Self::Runtime(msg) => write!(f, "HTTP gateway runtime error: {msg}"),
        }
    }
}

impl std::error::Error for HttpServerError {}

impl From<std::io::Error> for HttpServerError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

/// Configuration for [`super::build_router`] and [`super::HttpServerHandle`].
#[derive(Clone)]
pub struct HttpGatewayConfig {
    pub authenticator: Arc<dyn HttpActorAuthenticator>,
    pub observability: Arc<dyn HttpObservabilityHook>,
    pub max_body_bytes: usize,
    pub public_healthz: bool,
    pub public_openapi: bool,
    pub sse_broadcast_capacity: usize,
    pub sse_keep_alive_interval: Duration,
    pub sse_retry_ms: u64,
    pub mcp_max_sessions: usize,
    pub mcp_session_idle_ttl: Duration,
}

impl Default for HttpGatewayConfig {
    fn default() -> Self {
        Self {
            authenticator: Arc::new(StaticTokenAuthenticator::new()),
            observability: Arc::new(NoopObservabilityHook),
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
            public_healthz: true,
            public_openapi: true,
            sse_broadcast_capacity: DEFAULT_SSE_BROADCAST_CAPACITY,
            sse_keep_alive_interval: DEFAULT_SSE_KEEP_ALIVE_INTERVAL,
            sse_retry_ms: DEFAULT_SSE_RETRY_MS,
            mcp_max_sessions: DEFAULT_MCP_MAX_SESSIONS,
            mcp_session_idle_ttl: DEFAULT_MCP_SESSION_IDLE_TTL,
        }
    }
}

impl fmt::Debug for HttpGatewayConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpGatewayConfig")
            .field("max_body_bytes", &self.max_body_bytes)
            .field("public_healthz", &self.public_healthz)
            .field("public_openapi", &self.public_openapi)
            .field("sse_broadcast_capacity", &self.sse_broadcast_capacity)
            .field("sse_keep_alive_interval", &self.sse_keep_alive_interval)
            .field("sse_retry_ms", &self.sse_retry_ms)
            .field("mcp_max_sessions", &self.mcp_max_sessions)
            .field("mcp_session_idle_ttl", &self.mcp_session_idle_ttl)
            .finish()
    }
}

impl HttpGatewayConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_authenticator(mut self, authenticator: impl HttpActorAuthenticator) -> Self {
        self.authenticator = Arc::new(authenticator);
        self
    }

    pub fn with_authenticator_arc(
        mut self,
        authenticator: Arc<dyn HttpActorAuthenticator>,
    ) -> Self {
        self.authenticator = authenticator;
        self
    }

    pub fn with_observability_hook(mut self, hook: impl HttpObservabilityHook) -> Self {
        self.observability = Arc::new(hook);
        self
    }

    pub fn with_observability_hook_arc(mut self, hook: Arc<dyn HttpObservabilityHook>) -> Self {
        self.observability = hook;
        self
    }

    #[cfg(feature = "otel")]
    pub fn with_otel_bridge(self, bridge: Arc<dyn crate::otel::HttpObservabilityBridge>) -> Self {
        self.with_observability_hook(super::hooks::OtelHttpHookAdapter::new(bridge))
    }

    pub fn with_max_body_bytes(mut self, bytes: usize) -> Self {
        self.max_body_bytes = bytes.max(64);
        self
    }

    pub fn with_public_healthz(mut self, public: bool) -> Self {
        self.public_healthz = public;
        self
    }

    pub fn with_public_openapi(mut self, public: bool) -> Self {
        self.public_openapi = public;
        self
    }

    pub fn with_sse_broadcast_capacity(mut self, capacity: usize) -> Self {
        self.sse_broadcast_capacity = capacity.max(1);
        self
    }

    pub fn with_sse_keep_alive_interval(mut self, interval: Duration) -> Self {
        self.sse_keep_alive_interval = interval.max(Duration::from_millis(10));
        self
    }

    pub fn with_sse_retry_ms(mut self, retry_ms: u64) -> Self {
        self.sse_retry_ms = retry_ms;
        self
    }

    pub fn with_mcp_max_sessions(mut self, max_sessions: usize) -> Self {
        self.mcp_max_sessions = max_sessions.max(1);
        self
    }

    pub fn with_mcp_session_idle_ttl(mut self, ttl: Duration) -> Self {
        self.mcp_session_idle_ttl = ttl.max(Duration::from_millis(1));
        self
    }

    /// Rejects non-loopback binds when using loopback-only or unconfigured authenticators.
    pub fn validate_bind_addr(&self, addr: SocketAddr) -> Result<(), HttpServerError> {
        if !addr.ip().is_loopback() {
            if self.authenticator.is_loopback_only() {
                return Err(HttpServerError::UnsafeBind(format!(
                    "loopback-only authenticator cannot bind non-loopback address `{addr}`"
                )));
            }
            if !self.authenticator.is_configured_for_remote() {
                return Err(HttpServerError::UnsafeBind(format!(
                    "refusing to bind non-loopback address `{addr}` without configured credentials"
                )));
            }
        }
        Ok(())
    }
}
