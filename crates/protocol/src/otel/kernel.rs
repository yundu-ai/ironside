//! `OtelKernelTraceObserver` bridging `ironside-kernel` Sans-I/O hooks to OpenTelemetry spans and metrics.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::ThreadId;
use std::time::Instant;

use ironside_kernel::{
    ActionFinishContext, ActionFinishOutcome, ActionStage, ActionStageOutcome, ActionStartContext,
    ApprovalDecideFinishContext, ApprovalDecideStartContext, KernelTraceObserver,
    KernelTraceSpanToken, TraceDiagnostic,
};
use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Histogram, Meter};
use opentelemetry::trace::{Span, SpanKind, Status, Tracer};
use opentelemetry_sdk::trace::{SdkTracer, Span as SdkSpan};

use super::context::{parent_context_from_w3c, trace_context_from_span_context};
use super::semconv::{
    ATTR_ACTION_NAME, ATTR_ACTION_OUTCOME, ATTR_ACTION_RISK, ATTR_ACTOR_KIND, ATTR_APP_ID,
    ATTR_APP_VERSION, ATTR_APPROVAL_DECISION, ATTR_APPROVAL_EVENT, ATTR_APPROVAL_ID,
    ATTR_APPROVAL_STATUS, ATTR_CAPABILITY_EFFECT, ATTR_CONFLICT_KIND, ATTR_ERROR_TYPE,
    ATTR_LEASE_CONFLICT, ATTR_PATCH_OP_COUNT, ATTR_REVISION_AFTER, ATTR_REVISION_BEFORE,
    ATTR_REVISION_EXPECTED, ATTR_STAGE_STATUS, ATTR_TARGET_SEMANTIC_KEY,
    EVENT_TRACE_INVALID_CONTEXT, METRIC_KERNEL_ACTION_DURATION, METRIC_KERNEL_ACTIONS_TOTAL,
    METRIC_KERNEL_APPROVALS_TOTAL, METRIC_KERNEL_CONFLICTS_TOTAL,
    METRIC_TRACE_INVALID_CONTEXT_TOTAL, SPAN_KERNEL_ACTION, SPAN_KERNEL_APPROVAL_DECIDE,
    action_risk_str, actor_kind_str, approval_status_str, capability_effect_str,
    invalid_trace_event_attrs, invalid_trace_metric_attrs, push_actor_span_attrs,
    push_params_metadata_attrs,
};

const MAX_PENDING_DIAGNOSTICS_PER_THREAD: usize = 16;

struct ActiveKernelSpan {
    span: SdkSpan,
    started_at: Instant,
}

/// OpenTelemetry implementation of [`KernelTraceObserver`] that exports `ironside.kernel.action`,
/// 6-stage pipeline events, `ironside.kernel.approval.decide`, and the 4+1 low-cardinality metrics.
pub struct OtelKernelTraceObserver {
    tracer: SdkTracer,
    actions_total: Counter<u64>,
    approvals_total: Counter<u64>,
    conflicts_total: Counter<u64>,
    action_duration: Histogram<f64>,
    invalid_context_total: Counter<u64>,
    active_spans: Mutex<HashMap<u64, ActiveKernelSpan>>,
    pending_diagnostics: Mutex<HashMap<ThreadId, Vec<TraceDiagnostic>>>,
    next_span_id: AtomicU64,
}

impl OtelKernelTraceObserver {
    pub fn new(tracer: SdkTracer, meter: &Meter) -> Self {
        let actions_total = meter
            .u64_counter(METRIC_KERNEL_ACTIONS_TOTAL)
            .with_unit("{action}")
            .with_description("Total kernel actions processed by outcome and risk")
            .build();
        let approvals_total = meter
            .u64_counter(METRIC_KERNEL_APPROVALS_TOTAL)
            .with_unit("{approval}")
            .with_description("Total kernel approval lifecycle transitions")
            .build();
        let conflicts_total = meter
            .u64_counter(METRIC_KERNEL_CONFLICTS_TOTAL)
            .with_unit("{conflict}")
            .with_description(
                "Total optimistic concurrency, edit lease, and stale approval conflicts",
            )
            .build();
        let action_duration = meter
            .f64_histogram(METRIC_KERNEL_ACTION_DURATION)
            .with_unit("s")
            .with_description("External wall-clock duration of AgentKernel::dispatch calls")
            .build();
        let invalid_context_total = meter
            .u64_counter(METRIC_TRACE_INVALID_CONTEXT_TOTAL)
            .with_unit("{event}")
            .with_description("Total invalid or degraded W3C Trace Context headers observed")
            .build();

        Self {
            tracer,
            actions_total,
            approvals_total,
            conflicts_total,
            action_duration,
            invalid_context_total,
            active_spans: Mutex::new(HashMap::new()),
            pending_diagnostics: Mutex::new(HashMap::new()),
            next_span_id: AtomicU64::new(1),
        }
    }

    fn drain_thread_diagnostics(&self) -> Vec<TraceDiagnostic> {
        let tid = std::thread::current().id();
        self.pending_diagnostics
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&tid))
            .unwrap_or_default()
    }

    fn record_conflict(&self, action: &str, kind: &'static str, actor_kind: &'static str) {
        self.conflicts_total.add(
            1,
            &[
                KeyValue::new(ATTR_ACTION_NAME, action.to_string()),
                KeyValue::new(ATTR_CONFLICT_KIND, kind),
                KeyValue::new(ATTR_ACTOR_KIND, actor_kind),
            ],
        );
    }
}

impl KernelTraceObserver for OtelKernelTraceObserver {
    fn on_invalid_trace(&self, diagnostic: &TraceDiagnostic) {
        let metric_attrs = invalid_trace_metric_attrs("kernel", diagnostic);
        self.invalid_context_total.add(1, &metric_attrs);

        if let Ok(mut map) = self.pending_diagnostics.lock() {
            let entry = map.entry(std::thread::current().id()).or_default();
            if entry.len() < MAX_PENDING_DIAGNOSTICS_PER_THREAD {
                entry.push(*diagnostic);
            }
        }
    }

    fn start_action_span(&self, ctx: &ActionStartContext<'_>) -> Option<KernelTraceSpanToken> {
        let parent_cx = parent_context_from_w3c(ctx.parsed_parent, ctx.parent_trace);
        let mut attrs = Vec::with_capacity(14);
        attrs.push(KeyValue::new(ATTR_APP_ID, ctx.app.id.clone()));
        attrs.push(KeyValue::new(ATTR_APP_VERSION, ctx.app.version.clone()));
        attrs.push(KeyValue::new(ATTR_ACTION_NAME, ctx.action.to_string()));
        if let Some(risk) = ctx.risk {
            attrs.push(KeyValue::new(ATTR_ACTION_RISK, action_risk_str(risk)));
        }
        push_actor_span_attrs(&mut attrs, ctx.actor);
        if let Some(target) = ctx.target {
            attrs.push(KeyValue::new(
                ATTR_TARGET_SEMANTIC_KEY,
                target.as_str().to_string(),
            ));
        }
        if let Some(expected) = ctx.expected_revision {
            attrs.push(KeyValue::new(ATTR_REVISION_EXPECTED, expected.0 as i64));
        }
        attrs.push(KeyValue::new(
            ATTR_REVISION_BEFORE,
            ctx.revision_before.0 as i64,
        ));
        push_params_metadata_attrs(&mut attrs, ctx.params);

        let mut span = self
            .tracer
            .span_builder(SPAN_KERNEL_ACTION)
            .with_kind(SpanKind::Internal)
            .with_attributes(attrs)
            .start_with_context(&self.tracer, &parent_cx);

        for diag in self.drain_thread_diagnostics() {
            span.add_event(
                EVENT_TRACE_INVALID_CONTEXT,
                invalid_trace_event_attrs(&diag),
            );
        }

        // Only propagate an effective child traceparent when an upstream valid parent exists;
        // degraded invalid inputs and untraced calls keep `ActionLogEntry.trace == None`.
        let effective_trace = if ctx.parsed_parent.is_some() {
            trace_context_from_span_context(
                span.span_context(),
                ctx.parent_trace.and_then(|t| t.tracestate.as_deref()),
            )
        } else {
            None
        };

        let token_id = self.next_span_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut guard) = self.active_spans.lock() {
            guard.insert(
                token_id,
                ActiveKernelSpan {
                    span,
                    started_at: Instant::now(),
                },
            );
        }
        Some(KernelTraceSpanToken {
            effective_trace,
            span_id: token_id,
        })
    }

    fn on_action_stage(
        &self,
        token: &KernelTraceSpanToken,
        stage: ActionStage,
        outcome: &ActionStageOutcome,
    ) {
        let Ok(mut guard) = self.active_spans.lock() else {
            return;
        };
        let Some(active) = guard.get_mut(&token.span_id) else {
            return;
        };
        let mut attrs = Vec::with_capacity(6);
        attrs.push(KeyValue::new(ATTR_STAGE_STATUS, outcome.status));
        if let Some(effect) = outcome.capability_effect {
            attrs.push(KeyValue::new(
                ATTR_CAPABILITY_EFFECT,
                capability_effect_str(effect),
            ));
        }
        if let Some(expected) = outcome.expected_revision {
            attrs.push(KeyValue::new(ATTR_REVISION_EXPECTED, expected.0 as i64));
        }
        if let Some(before) = outcome.revision_before {
            attrs.push(KeyValue::new(ATTR_REVISION_BEFORE, before.0 as i64));
        }
        if let Some(after) = outcome.revision_after {
            attrs.push(KeyValue::new(ATTR_REVISION_AFTER, after.0 as i64));
        }
        if let Some(lease_conflict) = outcome.lease_conflict {
            attrs.push(KeyValue::new(ATTR_LEASE_CONFLICT, lease_conflict));
        }
        if let Some(approval_id) = outcome.approval_id {
            attrs.push(KeyValue::new(ATTR_APPROVAL_ID, approval_id.0 as i64));
        }
        if let Some(op_count) = outcome.patch_op_count {
            attrs.push(KeyValue::new(ATTR_PATCH_OP_COUNT, op_count as i64));
        }
        if let Some(err_code) = outcome.error_code {
            attrs.push(KeyValue::new(ATTR_ERROR_TYPE, err_code));
        }
        active.span.add_event(stage.event_name(), attrs);
    }

    fn finish_action_span(&self, token: KernelTraceSpanToken, ctx: &ActionFinishContext<'_>) {
        let active = self
            .active_spans
            .lock()
            .ok()
            .and_then(|mut guard| guard.remove(&token.span_id));
        let Some(mut active) = active else {
            return;
        };

        let elapsed_secs = active.started_at.elapsed().as_secs_f64();
        active.span.set_attribute(KeyValue::new(
            ATTR_REVISION_AFTER,
            ctx.revision_after.0 as i64,
        ));
        active
            .span
            .set_attribute(KeyValue::new(ATTR_ACTION_OUTCOME, ctx.outcome.as_str()));
        if let Some(effect) = ctx.capability_effect {
            active.span.set_attribute(KeyValue::new(
                ATTR_CAPABILITY_EFFECT,
                capability_effect_str(effect),
            ));
        }
        active
            .span
            .set_attribute(KeyValue::new(ATTR_LEASE_CONFLICT, ctx.lease_conflict));
        if let Some(approval_id) = ctx.approval_id {
            active
                .span
                .set_attribute(KeyValue::new(ATTR_APPROVAL_ID, approval_id.0 as i64));
        }
        if let Some(op_count) = ctx.patch_op_count {
            active
                .span
                .set_attribute(KeyValue::new(ATTR_PATCH_OP_COUNT, op_count as i64));
        }
        if let Some(err_code) = ctx.error_code {
            active
                .span
                .set_attribute(KeyValue::new(ATTR_ERROR_TYPE, err_code));
        }

        match ctx.outcome {
            ActionFinishOutcome::Applied => active.span.set_status(Status::Ok),
            ActionFinishOutcome::PendingApproval => active.span.set_status(Status::Unset),
            ActionFinishOutcome::Rejected => {
                active
                    .span
                    .set_status(Status::error(ctx.error_code.unwrap_or("action_rejected")));
            }
        }
        active.span.end();

        let risk_str = ctx.risk.map_or("unknown", action_risk_str);
        let actor_kind = actor_kind_str(ctx.actor.kind);
        let outcome_str = ctx.outcome.as_str();

        let mut action_labels = Vec::with_capacity(5);
        action_labels.push(KeyValue::new(ATTR_ACTION_NAME, ctx.action.to_string()));
        action_labels.push(KeyValue::new(ATTR_ACTION_RISK, risk_str));
        action_labels.push(KeyValue::new(ATTR_ACTOR_KIND, actor_kind));
        action_labels.push(KeyValue::new(ATTR_ACTION_OUTCOME, outcome_str));
        if let Some(err_code) = ctx.error_code {
            action_labels.push(KeyValue::new(ATTR_ERROR_TYPE, err_code));
        }
        self.actions_total.add(1, &action_labels);

        self.action_duration.record(
            elapsed_secs,
            &[
                KeyValue::new(ATTR_ACTION_NAME, ctx.action.to_string()),
                KeyValue::new(ATTR_ACTION_RISK, risk_str),
                KeyValue::new(ATTR_ACTION_OUTCOME, outcome_str),
            ],
        );

        if ctx.outcome == ActionFinishOutcome::PendingApproval {
            self.approvals_total.add(
                1,
                &[
                    KeyValue::new(ATTR_ACTION_NAME, ctx.action.to_string()),
                    KeyValue::new(ATTR_APPROVAL_EVENT, "created"),
                    KeyValue::new(ATTR_ACTOR_KIND, actor_kind),
                ],
            );
        }

        if ctx.error_code == Some("revision_conflict") {
            self.record_conflict(ctx.action, "revision", actor_kind);
        }
        if ctx.lease_escalated {
            self.record_conflict(ctx.action, "edit_lease_escalated", actor_kind);
        } else if ctx.lease_conflict || ctx.error_code == Some("lease_conflict") {
            self.record_conflict(ctx.action, "edit_lease", actor_kind);
        }
    }

    fn start_approval_decide_span(
        &self,
        ctx: &ApprovalDecideStartContext<'_>,
    ) -> Option<KernelTraceSpanToken> {
        let parent_cx = parent_context_from_w3c(ctx.parsed_origin_trace, ctx.origin_trace);
        let mut attrs = Vec::with_capacity(10);
        attrs.push(KeyValue::new(ATTR_APP_ID, ctx.app.id.clone()));
        attrs.push(KeyValue::new(ATTR_APPROVAL_ID, ctx.approval_id.0 as i64));
        if let Some(action) = ctx.action {
            attrs.push(KeyValue::new(ATTR_ACTION_NAME, action.to_string()));
        }
        attrs.push(KeyValue::new(ATTR_APPROVAL_DECISION, ctx.decision.as_str()));
        push_actor_span_attrs(&mut attrs, ctx.decided_by);
        attrs.push(KeyValue::new(
            ATTR_REVISION_BEFORE,
            ctx.revision_before.0 as i64,
        ));

        let mut span = self
            .tracer
            .span_builder(SPAN_KERNEL_APPROVAL_DECIDE)
            .with_kind(SpanKind::Internal)
            .with_attributes(attrs)
            .start_with_context(&self.tracer, &parent_cx);

        for diag in self.drain_thread_diagnostics() {
            span.add_event(
                EVENT_TRACE_INVALID_CONTEXT,
                invalid_trace_event_attrs(&diag),
            );
        }

        let effective_trace = if ctx.parsed_origin_trace.is_some() {
            trace_context_from_span_context(
                span.span_context(),
                ctx.origin_trace.and_then(|t| t.tracestate.as_deref()),
            )
        } else {
            None
        };

        let token_id = self.next_span_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut guard) = self.active_spans.lock() {
            guard.insert(
                token_id,
                ActiveKernelSpan {
                    span,
                    started_at: Instant::now(),
                },
            );
        }
        Some(KernelTraceSpanToken {
            effective_trace,
            span_id: token_id,
        })
    }

    fn finish_approval_decide_span(
        &self,
        token: KernelTraceSpanToken,
        ctx: &ApprovalDecideFinishContext<'_>,
    ) {
        let active = self
            .active_spans
            .lock()
            .ok()
            .and_then(|mut guard| guard.remove(&token.span_id));
        let Some(mut active) = active else {
            return;
        };

        if let Some(status) = ctx.status {
            active.span.set_attribute(KeyValue::new(
                ATTR_APPROVAL_STATUS,
                approval_status_str(status),
            ));
        }
        active.span.set_attribute(KeyValue::new(
            ATTR_REVISION_AFTER,
            ctx.revision_after.0 as i64,
        ));
        if let Some(op_count) = ctx.patch_op_count {
            active
                .span
                .set_attribute(KeyValue::new(ATTR_PATCH_OP_COUNT, op_count as i64));
        }
        if let Some(err_code) = ctx.error_code {
            active
                .span
                .set_attribute(KeyValue::new(ATTR_ERROR_TYPE, err_code));
            active.span.set_status(Status::error(err_code));
        } else {
            active.span.set_status(Status::Ok);
        }
        active.span.end();

        let action_name = ctx.action.unwrap_or("unknown");
        let actor_kind = actor_kind_str(ctx.decided_by.kind);

        if ctx.error_code == Some("approval_stale") {
            self.approvals_total.add(
                1,
                &[
                    KeyValue::new(ATTR_ACTION_NAME, action_name.to_string()),
                    KeyValue::new(ATTR_APPROVAL_EVENT, "stale"),
                    KeyValue::new(ATTR_ACTOR_KIND, actor_kind),
                ],
            );
            self.record_conflict(action_name, "approval_stale", actor_kind);
        } else if ctx.error_code == Some("lease_conflict") {
            self.record_conflict(action_name, "edit_lease", actor_kind);
        } else if ctx.error_code.is_none()
            && let Some(status) = ctx.status
        {
            self.approvals_total.add(
                1,
                &[
                    KeyValue::new(ATTR_ACTION_NAME, action_name.to_string()),
                    KeyValue::new(ATTR_APPROVAL_EVENT, approval_status_str(status)),
                    KeyValue::new(ATTR_ACTOR_KIND, actor_kind),
                ],
            );
        }
    }
}
