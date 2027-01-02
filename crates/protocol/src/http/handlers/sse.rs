//! WHATWG Server-Sent Events (`GET /v1/events`) incremental RFC 6902 patch stream and resync engine.

use std::convert::Infallible;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::extract::{Extension, RawQuery, State};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use futures_core::Stream;
use http::{HeaderMap, HeaderValue, header};
use ironside_core::agent::{ActionRisk, CatchUpResponse, Revision, RevisionPatch};
use tokio::sync::{broadcast, mpsc};
use tokio_stream::wrappers::ReceiverStream;

use super::{RequestContext, authenticate_request};
use crate::http::GatewayState;
use crate::http::auth::{CAP_SEMANTIC_SUBSCRIBE, require_capability};
use crate::http::dto::{
    SseApprovalUpdateEvent, SseConnectedEvent, SseResyncEvent, parse_query_pairs,
};
use crate::http::hooks::{
    HttpObservabilityHook, HttpRequestOutcome, HttpRequestSpanToken, SseLifecycleEvent,
};
use crate::http::problem::{ProblemDetails, ProblemResponse};

const HEADER_LAST_EVENT_ID: &str = "last-event-id";
const HEADER_X_ACCEL_BUFFERING: &str = "x-accel-buffering";
const MEDIA_TYPE_EVENT_STREAM: &str = "text/event-stream; charset=utf-8";
const SSE_OUTBOUND_CHANNEL_CAPACITY: usize = 64;

pub(super) struct SseSpanGuard {
    hook: Arc<dyn HttpObservabilityHook>,
    token: Mutex<Option<HttpRequestSpanToken>>,
    started_at: Instant,
    traceparent: Option<String>,
}

impl SseSpanGuard {
    pub(super) fn new(
        hook: Arc<dyn HttpObservabilityHook>,
        token: Option<HttpRequestSpanToken>,
        started_at: Instant,
        traceparent: Option<String>,
    ) -> Arc<Self> {
        Arc::new(Self {
            hook,
            token: Mutex::new(token),
            started_at,
            traceparent,
        })
    }

    pub(super) fn notify(&self, event: SseLifecycleEvent) {
        if let Ok(guard) = self.token.lock()
            && let Some(tok) = guard.as_ref()
        {
            self.hook.on_sse_lifecycle(tok, event);
        }
    }

    pub(super) fn finish(&self) {
        let tok = self.token.lock().ok().and_then(|mut guard| guard.take());
        if let Some(tok) = tok {
            self.hook
                .on_sse_lifecycle(&tok, SseLifecycleEvent::Disconnected);
            let duration_us = self
                .started_at
                .elapsed()
                .as_micros()
                .min(u128::from(u64::MAX)) as u64;
            self.hook.on_request_complete(
                tok,
                &HttpRequestOutcome {
                    status_code: 200,
                    problem_type: None,
                    error_code: None,
                    duration_us,
                    traceparent: self.traceparent.as_deref(),
                },
            );
        }
    }
}

impl Drop for SseSpanGuard {
    fn drop(&mut self) {
        self.finish();
    }
}

/// Stream wrapper ensuring SSE span completion runs synchronously when the HTTP body drops.
pub(super) struct GuardedSseStream {
    pub(super) inner: ReceiverStream<Result<Event, Infallible>>,
    pub(super) guard: Arc<SseSpanGuard>,
}

impl Stream for GuardedSseStream {
    type Item = Result<Event, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Pin::new(&mut self.inner).poll_next(cx)
    }
}

impl Drop for GuardedSseStream {
    fn drop(&mut self) {
        self.guard.finish();
    }
}

pub(super) async fn stream_events(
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
        CAP_SEMANTIC_SUBSCRIBE,
        ActionRisk::Read,
        None,
        &ctx.instance,
        tp,
    )
    .await?;

    let cursor = parse_sse_cursor(&headers, raw_query.as_deref())
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;

    // Race-free sequence: subscribe to live broadcast BEFORE running catch-up / snapshot.
    let mut live_rx = state.events_tx.subscribe();
    let mut shutdown_rx = state.shutdown_tx.subscribe();

    let retry = Duration::from_millis(state.config.sse_retry_ms);
    let mut initial_events: Vec<Event> = Vec::new();
    let mut initial_resync: Option<(Revision, &'static str)> = None;

    let mut last_sent_rev = match cursor {
        Some(last_rev) => {
            let catch_up =
                state.kernel.catch_up_since(last_rev).await.map_err(|err| {
                    ProblemDetails::from_store_error(err, Some(&ctx.instance), tp)
                })?;
            match catch_up {
                CatchUpResponse::UpToDate { revision } => {
                    initial_events.push(build_connected_event(revision, Some(retry)));
                    revision
                }
                CatchUpResponse::Patches { patches, to, .. } => {
                    if patches.is_empty() {
                        initial_events.push(build_connected_event(to, Some(retry)));
                    } else {
                        for (idx, patch) in patches.into_iter().enumerate() {
                            initial_events
                                .push(build_patch_event(&patch, (idx == 0).then_some(retry)));
                        }
                    }
                    to
                }
                CatchUpResponse::ResyncRequired {
                    current_revision,
                    summary,
                } => {
                    let reason = if last_rev > current_revision {
                        "cursor_ahead_of_server"
                    } else {
                        "window_exceeded"
                    };
                    initial_resync = Some((current_revision, reason));
                    initial_events.push(build_resync_event(
                        reason,
                        current_revision,
                        summary,
                        Some(retry),
                    ));
                    current_revision
                }
            }
        }
        None => {
            let rev = state.kernel.snapshot().await.revision;
            initial_events.push(build_connected_event(rev, Some(retry)));
            rev
        }
    };

    // Upgrade point: share span ownership with both the stream body (sync drop on disconnect)
    // and the background producer task (sync finish on stream end/shutdown).
    let guard = SseSpanGuard::new(
        Arc::clone(&state.config.observability),
        ctx.span_token.take(),
        ctx.started_at,
        ctx.response_traceparent().map(ToString::to_string),
    );
    guard.notify(SseLifecycleEvent::Connected {
        last_revision: cursor,
    });
    if let Some((current_revision, reason)) = initial_resync {
        guard.notify(SseLifecycleEvent::Resync {
            current_revision,
            reason,
        });
    }

    let (out_tx, out_rx) =
        mpsc::channel::<Result<Event, Infallible>>(SSE_OUTBOUND_CHANNEL_CAPACITY);
    let keep_alive_interval = state.config.sse_keep_alive_interval;
    let task_guard = Arc::clone(&guard);

    tokio::spawn(async move {
        for ev in initial_events {
            if out_tx.send(Ok(ev)).await.is_err() {
                task_guard.finish();
                return;
            }
        }

        let mut ticker = tokio::time::interval(keep_alive_interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticker.tick().await; // consume immediate tick

        loop {
            tokio::select! {
                biased;
                _ = wait_for_shutdown(&mut shutdown_rx) => {
                    break;
                }
                _ = out_tx.closed() => {
                    break;
                }
                _ = ticker.tick() => {
                    let heartbeat = Event::default().comment("keep-alive");
                    if out_tx.send(Ok(heartbeat)).await.is_err() {
                        break;
                    }
                }
                recv = live_rx.recv() => {
                    match recv {
                        Ok(change) => {
                            if let Some(patch) = change.patch {
                                if patch.to <= last_sent_rev {
                                    continue;
                                }
                                if patch.from == last_sent_rev {
                                    last_sent_rev = patch.to;
                                    if out_tx.send(Ok(build_patch_event(&patch, None))).await.is_err() {
                                        break;
                                    }
                                } else if !emit_gap_recovery(
                                    &state,
                                    &mut last_sent_rev,
                                    "revision_gap",
                                    &out_tx,
                                    &task_guard,
                                ).await {
                                    break;
                                }
                            } else {
                                // Approval queue mutation without state revision change: omit `id:` so
                                // client Last-Event-ID remains anchored to the last applied patch revision.
                                let approval_ev = build_approval_update_event(
                                    change.revision,
                                    change.pending_approvals,
                                );
                                if out_tx.send(Ok(approval_ev)).await.is_err() {
                                    break;
                                }
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(skipped)) => {
                            task_guard.notify(SseLifecycleEvent::Lagged { skipped });
                            if !emit_gap_recovery(
                                &state,
                                &mut last_sent_rev,
                                "subscriber_lagged",
                                &out_tx,
                                &task_guard,
                            ).await {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Closed) => {
                            break;
                        }
                    }
                }
            }
        }
        task_guard.finish();
    });

    let stream = GuardedSseStream {
        inner: ReceiverStream::new(out_rx),
        guard,
    };
    let mut resp = Sse::new(stream).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(MEDIA_TYPE_EVENT_STREAM),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache, no-transform"),
    );
    resp.headers_mut().insert(
        header::HeaderName::from_static(HEADER_X_ACCEL_BUFFERING),
        HeaderValue::from_static("no"),
    );
    Ok(resp)
}

async fn emit_gap_recovery(
    state: &GatewayState,
    last_sent_rev: &mut Revision,
    fallback_reason: &'static str,
    out_tx: &mpsc::Sender<Result<Event, Infallible>>,
    guard: &SseSpanGuard,
) -> bool {
    match state.kernel.catch_up_since(*last_sent_rev).await {
        Ok(CatchUpResponse::UpToDate { revision }) => {
            *last_sent_rev = revision;
            true
        }
        Ok(CatchUpResponse::Patches { patches, to, .. }) => {
            for patch in patches {
                if patch.to <= *last_sent_rev {
                    continue;
                }
                if out_tx
                    .send(Ok(build_patch_event(&patch, None)))
                    .await
                    .is_err()
                {
                    return false;
                }
                *last_sent_rev = patch.to;
            }
            if to > *last_sent_rev {
                *last_sent_rev = to;
            }
            true
        }
        Ok(CatchUpResponse::ResyncRequired {
            current_revision,
            summary,
        }) => {
            guard.notify(SseLifecycleEvent::Resync {
                current_revision,
                reason: fallback_reason,
            });
            *last_sent_rev = current_revision;
            out_tx
                .send(Ok(build_resync_event(
                    fallback_reason,
                    current_revision,
                    summary,
                    None,
                )))
                .await
                .is_ok()
        }
        Err(_) => {
            let summary = state.kernel.observe_summary(None).await;
            let current_revision = summary.revision;
            guard.notify(SseLifecycleEvent::Resync {
                current_revision,
                reason: "storage_error",
            });
            *last_sent_rev = current_revision;
            out_tx
                .send(Ok(build_resync_event(
                    "storage_error",
                    current_revision,
                    summary,
                    None,
                )))
                .await
                .is_ok()
        }
    }
}

fn build_connected_event(revision: Revision, retry: Option<Duration>) -> Event {
    let mut ev = Event::default()
        .event("connected")
        .id(revision.value().to_string());
    if let Some(r) = retry {
        ev = ev.retry(r);
    }
    ev.json_data(SseConnectedEvent { revision })
        .expect("SseConnectedEvent serializes to JSON")
}

fn build_patch_event(patch: &RevisionPatch, retry: Option<Duration>) -> Event {
    let mut ev = Event::default()
        .event("patch")
        .id(patch.to.value().to_string());
    if let Some(r) = retry {
        ev = ev.retry(r);
    }
    ev.json_data(patch)
        .expect("RevisionPatch serializes to JSON")
}

fn build_resync_event(
    reason: &str,
    current_revision: Revision,
    summary: ironside_core::agent::SemanticSummary,
    retry: Option<Duration>,
) -> Event {
    let mut ev = Event::default()
        .event("resync")
        .id(current_revision.value().to_string());
    if let Some(r) = retry {
        ev = ev.retry(r);
    }
    ev.json_data(SseResyncEvent {
        reason: reason.to_string(),
        current_revision,
        summary,
    })
    .expect("SseResyncEvent serializes to JSON")
}

fn build_approval_update_event(revision: Revision, pending_approvals: usize) -> Event {
    Event::default()
        .event("approval_update")
        .json_data(SseApprovalUpdateEvent {
            revision,
            pending_approvals,
        })
        .expect("SseApprovalUpdateEvent serializes to JSON")
}

fn parse_sse_cursor(
    headers: &HeaderMap,
    raw_query: Option<&str>,
) -> Result<Option<Revision>, String> {
    if let Some(raw_header) = headers.get(HEADER_LAST_EVENT_ID) {
        let s = raw_header
            .to_str()
            .map_err(|_| "Last-Event-ID header must be valid ASCII/UTF-8".to_string())?
            .trim();
        let rev = s
            .parse::<u64>()
            .map_err(|_| format!("invalid Last-Event-ID `{s}`: expected unsigned revision"))?;
        // Validate query syntax too so invalid query parameters are never silently ignored.
        let _ = parse_last_revision_query(raw_query)?;
        return Ok(Some(Revision::new(rev)));
    }
    parse_last_revision_query(raw_query)
}

fn parse_last_revision_query(raw_query: Option<&str>) -> Result<Option<Revision>, String> {
    let pairs = parse_query_pairs(raw_query)?;
    let mut last_rev = None;
    for (k, v) in pairs {
        if k != "last_revision" {
            return Err(format!("unknown query parameter `{k}`"));
        }
        let rev = v
            .parse::<u64>()
            .map_err(|_| format!("invalid last_revision `{v}`: expected unsigned revision"))?;
        last_rev = Some(Revision::new(rev));
    }
    Ok(last_rev)
}

pub(super) async fn wait_for_shutdown(rx: &mut tokio::sync::watch::Receiver<bool>) {
    if *rx.borrow() {
        return;
    }
    while rx.changed().await.is_ok() {
        if *rx.borrow() {
            return;
        }
    }
}
