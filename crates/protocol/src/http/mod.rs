//! Optional HTTP / OpenAPI 3.1.0 / RFC 9457 / WHATWG SSE remote protocol adapter (`feature = "http"`).

pub mod auth;
pub mod config;
pub mod dto;
mod handlers;
pub mod hooks;
#[cfg(feature = "mcp")]
mod mcp_session;
pub mod openapi;
pub mod problem;
pub mod trace;

#[cfg(test)]
mod tests;

use std::net::SocketAddr;
use std::sync::{Arc, mpsc};
use std::thread;

use axum::Router;
use ironside_kernel::{KernelChangeEvent, KernelHandle, KernelSubscription};
use serde_json::Value;
use tokio::net::TcpListener;
use tokio::sync::{broadcast, watch};

pub use auth::{
    AuthError, CAP_ACTION_LOG_EXPORT, CAP_APPROVAL_READ, CAP_LEASE_MANAGE, CAP_SEMANTIC_OBSERVE,
    CAP_SEMANTIC_SUBSCRIBE, HttpActorAuthenticator, LoopbackHeaderAuthenticator,
    StaticTokenAuthenticator, require_capability,
};
pub use config::{
    DEFAULT_MAX_BODY_BYTES, DEFAULT_MCP_MAX_SESSIONS, DEFAULT_MCP_SESSION_IDLE_TTL,
    DEFAULT_SSE_BROADCAST_CAPACITY, DEFAULT_SSE_KEEP_ALIVE_INTERVAL, DEFAULT_SSE_RETRY_MS,
    HttpGatewayConfig, HttpServerError,
};
pub use dto::{
    AcquireLeaseBody, ApprovalResolutionDto, ApproveDecisionBody, HEADER_REVISION, HealthResponse,
    IfMatchCondition, InvokeActionBody, ReasonDecisionBody, SseApprovalUpdateEvent,
    SseConnectedEvent, SseResyncEvent, decode_semantic_key_path, format_revision_etag,
    if_none_match_matches, parse_if_match,
};
#[cfg(feature = "mcp")]
pub use handlers::{
    HEADER_MCP_METHOD, HEADER_MCP_NAME, HEADER_MCP_PROTOCOL_VERSION, HEADER_MCP_SESSION_ID,
};
#[cfg(feature = "otel")]
pub use hooks::OtelHttpHookAdapter;
pub use hooks::{
    HttpObservabilityHook, HttpRequestContext, HttpRequestOutcome, HttpRequestSpanToken,
    NoopObservabilityHook, SseLifecycleEvent,
};
pub use openapi::{MEDIA_TYPE_OPENAPI_JSON, build_openapi_document};
pub use problem::{
    MEDIA_TYPE_PROBLEM_JSON, PROBLEM_APPROVAL_CONFLICT, PROBLEM_BAD_REQUEST,
    PROBLEM_INTERNAL_ERROR, PROBLEM_LEASE_CONFLICT, PROBLEM_METHOD_NOT_ALLOWED, PROBLEM_NOT_FOUND,
    PROBLEM_PAYLOAD_TOO_LARGE, PROBLEM_PERMISSION_DENIED, PROBLEM_REVISION_CONFLICT,
    PROBLEM_UNAUTHORIZED, PROBLEM_UNSUPPORTED_MEDIA_TYPE, PROBLEM_VALIDATION_FAILED,
    ProblemDetails, ProblemResponse,
};
pub use trace::{HEADER_TRACEPARENT, HEADER_TRACESTATE, ResolvedTrace};

#[derive(Clone)]
pub(crate) struct GatewayState {
    pub(crate) kernel: KernelHandle,
    pub(crate) config: Arc<HttpGatewayConfig>,
    pub(crate) openapi_doc: Arc<Value>,
    pub(crate) events_tx: broadcast::Sender<KernelChangeEvent>,
    pub(crate) _kernel_sub: Arc<KernelSubscription>,
    pub(crate) shutdown_tx: watch::Sender<bool>,
    #[cfg(feature = "mcp")]
    pub(crate) mcp_sessions: Arc<mcp_session::McpSessionStore>,
}

impl GatewayState {
    pub(crate) fn new(kernel: KernelHandle, config: HttpGatewayConfig) -> Self {
        let metadata = kernel.snapshot().wait().metadata;
        let openapi_doc = Arc::new(build_openapi_document(&metadata));
        let (events_tx, _) = broadcast::channel(config.sse_broadcast_capacity.max(1));
        let tx_clone = events_tx.clone();
        // Single non-blocking kernel subscription fanning out to bounded broadcast channel.
        let kernel_sub = kernel.subscribe(move |event| {
            let _ = tx_clone.send(event.clone());
        });
        let (shutdown_tx, _) = watch::channel(false);
        #[cfg(feature = "mcp")]
        let mcp_sessions = Arc::new(mcp_session::McpSessionStore::new(
            kernel.clone(),
            config.mcp_max_sessions,
            config.mcp_session_idle_ttl,
        ));
        Self {
            kernel,
            config: Arc::new(config),
            openapi_doc,
            events_tx,
            _kernel_sub: Arc::new(kernel_sub),
            shutdown_tx,
            #[cfg(feature = "mcp")]
            mcp_sessions,
        }
    }
}

/// Builds an [`axum::Router`] exposing all Ironside HTTP/OpenAPI/SSE endpoints.
///
/// Ideal for zero-port offline testing via `tower::ServiceExt::oneshot`.
pub fn build_router(kernel: KernelHandle, config: HttpGatewayConfig) -> Router {
    let (router, _shutdown) = build_router_with_shutdown(kernel, config);
    router
}

/// Builds an [`axum::Router`] paired with a shutdown watch sender that cleanly terminates SSE streams.
pub fn build_router_with_shutdown(
    kernel: KernelHandle,
    config: HttpGatewayConfig,
) -> (Router, watch::Sender<bool>) {
    let state = GatewayState::new(kernel, config);
    let shutdown_tx = state.shutdown_tx.clone();
    let router = handlers::assemble_router(state);
    (router, shutdown_tx)
}

enum ServerJoin {
    BackgroundThread(thread::JoinHandle<Result<(), HttpServerError>>),
    TokioTask(tokio::task::JoinHandle<Result<(), HttpServerError>>),
}

/// Running HTTP/SSE gateway server handle supporting both async Tokio hosting and zero-Tokio
/// synchronous background thread hosting (used by `ironside-ui` examples and sync tests).
pub struct HttpServerHandle {
    local_addr: SocketAddr,
    shutdown_tx: Option<watch::Sender<bool>>,
    join: Option<ServerJoin>,
}

impl HttpServerHandle {
    /// Serves the HTTP/SSE gateway on an already-bound [`TcpListener`] inside the current Tokio runtime.
    pub async fn serve_on_listener(
        listener: TcpListener,
        kernel: KernelHandle,
        config: HttpGatewayConfig,
    ) -> Result<Self, HttpServerError> {
        let local_addr = listener.local_addr()?;
        config.validate_bind_addr(local_addr)?;
        let (router, shutdown_tx) = build_router_with_shutdown(kernel, config);
        let mut shutdown_rx = shutdown_tx.subscribe();

        let task = tokio::spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.wait_for(|v| *v).await;
                })
                .await
                .map_err(HttpServerError::from)
        });

        Ok(Self {
            local_addr,
            shutdown_tx: Some(shutdown_tx),
            join: Some(ServerJoin::TokioTask(task)),
        })
    }

    /// Binds `addr` inside the current Tokio runtime and starts serving HTTP/SSE traffic.
    pub async fn bind(
        addr: SocketAddr,
        kernel: KernelHandle,
        config: HttpGatewayConfig,
    ) -> Result<Self, HttpServerError> {
        config.validate_bind_addr(addr)?;
        let listener = TcpListener::bind(addr).await?;
        Self::serve_on_listener(listener, kernel, config).await
    }

    /// Spawns a dedicated background Tokio runtime thread, blocks until bound, and returns a handle.
    ///
    /// Keeps callers (such as `ironside-ui`) completely free of direct `tokio`/`axum` dependencies.
    pub fn spawn_background(
        addr: SocketAddr,
        kernel: KernelHandle,
        config: HttpGatewayConfig,
    ) -> Result<Self, HttpServerError> {
        config.validate_bind_addr(addr)?;
        let (ready_tx, ready_rx) =
            mpsc::channel::<Result<(SocketAddr, watch::Sender<bool>), HttpServerError>>();

        let thread_handle = thread::Builder::new()
            .name("ironside-http-gateway".to_string())
            .spawn(move || -> Result<(), HttpServerError> {
                let runtime = match tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(err) => {
                        let _ = ready_tx.send(Err(HttpServerError::from(err)));
                        return Ok(());
                    }
                };

                runtime.block_on(async move {
                    let listener = match TcpListener::bind(addr).await {
                        Ok(l) => l,
                        Err(err) => {
                            let _ = ready_tx.send(Err(HttpServerError::from(err)));
                            return Ok(());
                        }
                    };
                    let local_addr = match listener.local_addr() {
                        Ok(a) => a,
                        Err(err) => {
                            let _ = ready_tx.send(Err(HttpServerError::from(err)));
                            return Ok(());
                        }
                    };
                    let (router, shutdown_tx) = build_router_with_shutdown(kernel, config);
                    let mut shutdown_rx = shutdown_tx.subscribe();

                    if ready_tx.send(Ok((local_addr, shutdown_tx))).is_err() {
                        return Ok(());
                    }

                    axum::serve(listener, router)
                        .with_graceful_shutdown(async move {
                            let _ = shutdown_rx.wait_for(|v| *v).await;
                        })
                        .await
                        .map_err(HttpServerError::from)
                })
            })
            .map_err(HttpServerError::from)?;

        match ready_rx.recv() {
            Ok(Ok((local_addr, shutdown_tx))) => Ok(Self {
                local_addr,
                shutdown_tx: Some(shutdown_tx),
                join: Some(ServerJoin::BackgroundThread(thread_handle)),
            }),
            Ok(Err(err)) => {
                let _ = thread_handle.join();
                Err(err)
            }
            Err(_) => {
                let _ = thread_handle.join();
                Err(HttpServerError::Runtime(
                    "HTTP gateway thread exited before binding".to_string(),
                ))
            }
        }
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    fn signal_shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(true);
        }
    }

    /// Gracefully shuts down a background-thread server and waits for all connections to close.
    pub fn shutdown(mut self) -> Result<(), HttpServerError> {
        self.signal_shutdown();
        match self.join.take() {
            Some(ServerJoin::BackgroundThread(handle)) => handle
                .join()
                .map_err(|_| HttpServerError::Runtime("HTTP gateway thread panicked".into()))?,
            Some(ServerJoin::TokioTask(task)) => {
                task.abort();
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Gracefully shuts down a Tokio-task server and awaits clean termination.
    pub async fn shutdown_async(mut self) -> Result<(), HttpServerError> {
        self.signal_shutdown();
        match self.join.take() {
            Some(ServerJoin::TokioTask(task)) => task
                .await
                .map_err(|err| HttpServerError::Runtime(err.to_string()))?,
            Some(ServerJoin::BackgroundThread(handle)) => handle
                .join()
                .map_err(|_| HttpServerError::Runtime("HTTP gateway thread panicked".into()))?,
            None => Ok(()),
        }
    }
}

impl Drop for HttpServerHandle {
    fn drop(&mut self) {
        self.signal_shutdown();
    }
}
