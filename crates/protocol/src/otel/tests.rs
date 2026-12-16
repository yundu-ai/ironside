use std::sync::Arc;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalDecision, CapabilityPolicy, CapabilityRule, DispatchOutcome, ParsedTraceParent,
    Revision, TraceContext,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelTraceObserver,
};
use opentelemetry::trace::{SpanKind, Status};
use serde_json::{Value, json};

use super::semconv::{
    ATTR_APP_ID, ATTR_APP_VERSION, ATTR_SERVICE_NAME, EVENT_STAGE_APPROVAL_GATE,
    EVENT_STAGE_CAPABILITY, EVENT_STAGE_COMMIT, EVENT_STAGE_CONCURRENCY, EVENT_STAGE_EDIT_LEASE,
    EVENT_STAGE_VALIDATE, EVENT_TRACE_INVALID_CONTEXT, METRIC_KERNEL_ACTION_DURATION,
    METRIC_KERNEL_ACTIONS_TOTAL, METRIC_KERNEL_APPROVALS_TOTAL, METRIC_KERNEL_CONFLICTS_TOTAL,
    METRIC_TRACE_INVALID_CONTEXT_TOTAL, SPAN_KERNEL_ACTION, SPAN_KERNEL_APPROVAL_DECIDE,
};
use super::{
    OtelResourceConfig, OtelTelemetryBundle, RecordedMetricData, assert_no_secret_leak, span_attr,
};

const EXT_TP: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
const SENTINEL: &str = "KERNEL_UNIT_SECRET_8899";

struct CounterApp {
    count: i64,
}

impl KernelApp for CounterApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("counter.otel", "Counter OTel", "0.9.1")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "counter.inc",
                "Increment",
                "Increment counter",
                ActionRisk::Write,
                json!({ "type": "object" }),
            ),
            ActionDescriptor::new(
                "counter.reset",
                "Reset",
                "Destructive reset",
                ActionRisk::Destructive,
                json!({ "type": "object" }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "counter.inc" => {
                let delta = request.params["delta"].as_i64().unwrap_or(1);
                self.count += delta;
                Ok(json!({ "count": self.count, "secret_out": SENTINEL }))
            }
            "counter.reset" => {
                self.count = 0;
                Ok(json!({ "count": 0, "secret_out": SENTINEL }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("counter")?, SemanticRole::Document)
                .with_label("Counter"),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("counter/val")?, SemanticRole::Status)
                .with_value(self.count.to_string()),
        )?;
        b.build()
    }
}

fn counter_config() -> KernelConfig {
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("counter.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("counter.*")
            .with_min_risk(ActionRisk::Destructive),
        );
    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
}

#[test]
fn direct_kernel_observer_records_spans_six_stages_approval_correlation_metrics_and_redaction() {
    let app = CounterApp { count: 0 };
    let meta = app.metadata();
    let harness = OtelTelemetryBundle::in_memory(
        OtelResourceConfig::new("ironside-kernel-unit").with_app_metadata(&meta),
    );
    let mut kernel = AgentKernel::mount_with_config(app, counter_config())
        .unwrap()
        .with_trace_observer(harness.kernel_observer() as Arc<dyn KernelTraceObserver>);

    let actor = Actor::agent("agent-unit").with_session("sess-1");

    // 1. Valid traced write action with sensitive sentinel in params & output.
    let res = kernel
        .dispatch(
            ActionRequest::new(
                actor.clone(),
                "counter.inc",
                json!({ "delta": 2, "token": SENTINEL }),
            )
            .with_trace(TraceContext::from_traceparent(EXT_TP).with_tracestate("rojo=1")),
        )
        .expect("write succeeds");
    assert!(matches!(res, DispatchOutcome::Applied(_)));

    // 2. Revision conflict triggers conflict metric & Error span status.
    let conflict = kernel.dispatch(
        ActionRequest::new(actor.clone(), "counter.inc", json!({ "delta": 1 }))
            .with_expected_revision(Revision::initial()),
    );
    assert!(matches!(
        conflict,
        Err(ActionError::RevisionConflict { .. })
    ));

    // 3. Destructive action enters PendingApproval and is later approved by Human.
    let DispatchOutcome::PendingApproval(pending) = kernel
        .dispatch(
            ActionRequest::new(actor.clone(), "counter.reset", json!({ "note": SENTINEL }))
                .with_trace(TraceContext::from_traceparent(EXT_TP)),
        )
        .expect("pending approval")
    else {
        panic!("expected PendingApproval");
    };
    kernel
        .decide_approval(
            pending.id,
            Actor::human("alice"),
            ApprovalDecision::Approve {
                reason: Some(format!("approved with {SENTINEL}")),
            },
        )
        .expect("approved");

    // 4. Direct invalid traceparent degrades safely without blocking business action.
    let degraded = kernel
        .dispatch(
            ActionRequest::new(Actor::human("alice"), "counter.inc", json!({ "delta": 1 }))
                .with_trace(TraceContext::from_traceparent(
                    "ff-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
                )),
        )
        .expect("degraded invalid traceparent must still succeed");
    assert!(matches!(degraded, DispatchOutcome::Applied(_)));

    harness.flush().expect("flush metrics");
    let spans = harness.finished_spans();
    let metrics = harness.finished_metrics();

    assert_no_secret_leak(&spans, &metrics, SENTINEL);

    // Check Resource metadata.
    let resource = harness.span_exporter().resource();
    assert_eq!(
        resource
            .get(&ATTR_SERVICE_NAME.into())
            .map(|v| v.as_str().into_owned()),
        Some("ironside-kernel-unit".to_string())
    );
    assert_eq!(
        resource
            .get(&ATTR_APP_ID.into())
            .map(|v| v.as_str().into_owned()),
        Some("counter.otel".to_string())
    );
    assert_eq!(
        resource
            .get(&ATTR_APP_VERSION.into())
            .map(|v| v.as_str().into_owned()),
        Some("0.9.1".to_string())
    );

    // Check 6-stage events & parent linkage on first action span.
    let first = &spans[0];
    assert_eq!(first.name, SPAN_KERNEL_ACTION);
    assert_eq!(first.span_kind, SpanKind::Internal);
    assert_eq!(first.status, Status::Ok);
    assert_eq!(
        first.span_context.trace_id().to_string(),
        "4bf92f3577b34da6a3ce929d0e0e4736"
    );
    assert_eq!(first.parent_span_id.to_string(), "00f067aa0ba902b7");
    let stage_names: Vec<&str> = first.events.iter().map(|e| e.name.as_ref()).collect();
    assert_eq!(
        stage_names,
        vec![
            EVENT_STAGE_VALIDATE,
            EVENT_STAGE_CAPABILITY,
            EVENT_STAGE_CONCURRENCY,
            EVENT_STAGE_EDIT_LEASE,
            EVENT_STAGE_APPROVAL_GATE,
            EVENT_STAGE_COMMIT,
        ]
    );
    assert_eq!(
        span_attr(first, "ironside.action.params.kind").as_deref(),
        Some("object")
    );
    assert_eq!(
        span_attr(first, "ironside.action.params.key_count").as_deref(),
        Some("2")
    );

    // Check ActionLogEntry.trace matches kernel span ID on first entry and is None on degraded entry.
    let log = kernel.action_log().unwrap();
    let parsed_first_log =
        ParsedTraceParent::parse(log[0].traceparent().expect("first log traceparent")).unwrap();
    assert_eq!(
        parsed_first_log.trace_id_hex(),
        first.span_context.trace_id().to_string()
    );
    assert_eq!(
        parsed_first_log.parent_id_hex(),
        first.span_context.span_id().to_string()
    );
    assert!(log.last().unwrap().trace.is_none());

    // Check PendingApproval span -> ApprovalDecide span correlation.
    let pending_span = &spans[2];
    let decide_span = &spans[3];
    assert_eq!(pending_span.name, SPAN_KERNEL_ACTION);
    assert_eq!(pending_span.status, Status::Unset);
    assert_eq!(decide_span.name, SPAN_KERNEL_APPROVAL_DECIDE);
    assert_eq!(decide_span.status, Status::Ok);
    assert_eq!(
        decide_span.span_context.trace_id(),
        pending_span.span_context.trace_id()
    );
    assert_eq!(
        decide_span.parent_span_id,
        pending_span.span_context.span_id()
    );

    // Check invalid context diagnostic event on degraded span.
    let degraded_span = &spans[4];
    assert!(
        degraded_span
            .events
            .iter()
            .any(|e| e.name == EVENT_TRACE_INVALID_CONTEXT)
    );

    // Check 4+1 core metrics & enforce strict low-cardinality label hygiene.
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_ACTIONS_TOTAL,
            &[
                ("ironside.action.name", "counter.inc"),
                ("ironside.action.outcome", "applied"),
            ],
        ),
        2
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_CONFLICTS_TOTAL,
            &[("ironside.conflict.kind", "revision")],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_APPROVALS_TOTAL,
            &[("ironside.approval.event", "created")],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_APPROVALS_TOTAL,
            &[("ironside.approval.event", "approved")],
        ),
        1
    );
    assert_eq!(
        harness.histogram_count(
            METRIC_KERNEL_ACTION_DURATION,
            &[("ironside.action.name", "counter.inc")],
        ),
        3
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "kernel"),
                ("ironside.trace.field", "traceparent"),
                ("ironside.trace.error", "invalid_traceparent_version"),
            ],
        ),
        1
    );

    // Ensure high-cardinality keys never appear in metric attributes.
    let forbidden_metric_keys = [
        "ironside.actor.id",
        "ironside.actor.session_id",
        "ironside.approval.id",
        "ironside.target.semantic_key",
        "trace_id",
    ];
    for snapshot in &metrics {
        for metric in &snapshot.metrics {
            let attrs_iter: Vec<&[opentelemetry::KeyValue]> = match &metric.data {
                RecordedMetricData::SumU64(pts) => {
                    pts.iter().map(|p| p.attributes.as_slice()).collect()
                }
                RecordedMetricData::SumI64(pts) => {
                    pts.iter().map(|p| p.attributes.as_slice()).collect()
                }
                RecordedMetricData::SumF64(pts) => {
                    pts.iter().map(|p| p.attributes.as_slice()).collect()
                }
                RecordedMetricData::HistogramF64(pts) => {
                    pts.iter().map(|p| p.attributes.as_slice()).collect()
                }
                RecordedMetricData::Other => Vec::new(),
            };
            for attrs in attrs_iter {
                for kv in attrs {
                    assert!(
                        !forbidden_metric_keys.contains(&kv.key.as_str()),
                        "high-cardinality key `{}` found on metric `{}`",
                        kv.key.as_str(),
                        metric.name
                    );
                }
            }
        }
    }

    harness.shutdown().expect("shutdown cleanly");
}
