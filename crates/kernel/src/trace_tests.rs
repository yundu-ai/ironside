use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalDecision, ApprovalStatus, CapabilityPolicy, CapabilityRule, DispatchOutcome, Revision,
    TraceContext, TraceContextError, TraceField,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use serde_json::{Value, json};

use crate::{
    ActionFinishContext, ActionFinishOutcome, ActionStage, ActionStageOutcome, ActionStartContext,
    AgentKernel, ApprovalDecideFinishContext, ApprovalDecideStartContext, KernelApp,
    KernelAppMetadata, KernelConfig, KernelTraceObserver, KernelTraceSpanToken, NoopTraceObserver,
    ParamsMetadata, TraceDiagnostic,
};

const PARENT_TP: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
const KERNEL_CHILD_TP: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-1122334455667788-01";
const DECIDE_CHILD_TP: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-8877665544332211-01";

struct MiniApp {
    value: i64,
}

impl KernelApp for MiniApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("mini.trace", "Mini Trace", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "mini.add",
                "Add",
                "Add delta",
                ActionRisk::Write,
                json!({ "type": "object" }),
            ),
            ActionDescriptor::new(
                "mini.reset",
                "Reset",
                "Destructive reset",
                ActionRisk::Destructive,
                json!({ "type": "object" }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "mini.add" => {
                let delta = request.params["delta"].as_i64().unwrap_or(1);
                self.value += delta;
                Ok(json!({ "value": self.value }))
            }
            "mini.reset" => {
                self.value = 0;
                Ok(json!({ "value": 0 }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("mini")?, SemanticRole::Document)
                .with_label("Mini"),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("mini/val")?, SemanticRole::Status)
                .with_value(self.value.to_string()),
        )?;
        b.build()
    }
}

#[derive(Default)]
struct RecordedTrace {
    diagnostics: Vec<TraceDiagnostic>,
    stages: Vec<(ActionStage, &'static str)>,
    finished_outcomes: Vec<(ActionFinishOutcome, Option<&'static str>)>,
    params_seen: Vec<ParamsMetadata>,
    decide_origin_traceparents: Vec<Option<String>>,
    decide_statuses: Vec<Option<ApprovalStatus>>,
}

struct MockTraceObserver {
    next_id: AtomicU64,
    emit_child_trace: bool,
    recorded: Mutex<RecordedTrace>,
}

impl MockTraceObserver {
    fn new(emit_child_trace: bool) -> Arc<Self> {
        Arc::new(Self {
            next_id: AtomicU64::new(1),
            emit_child_trace,
            recorded: Mutex::new(RecordedTrace::default()),
        })
    }
}

impl KernelTraceObserver for MockTraceObserver {
    fn on_invalid_trace(&self, diagnostic: &TraceDiagnostic) {
        self.recorded.lock().unwrap().diagnostics.push(*diagnostic);
    }

    fn start_action_span(&self, ctx: &ActionStartContext<'_>) -> Option<KernelTraceSpanToken> {
        self.recorded.lock().unwrap().params_seen.push(ctx.params);
        let span_id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let effective_trace = self.emit_child_trace.then(|| {
            TraceContext::from_traceparent(KERNEL_CHILD_TP).with_tracestate(
                ctx.parent_trace
                    .and_then(|t| t.tracestate.as_deref())
                    .unwrap_or("ironside=1"),
            )
        });
        Some(KernelTraceSpanToken {
            effective_trace,
            span_id,
        })
    }

    fn on_action_stage(
        &self,
        _token: &KernelTraceSpanToken,
        stage: ActionStage,
        outcome: &ActionStageOutcome,
    ) {
        self.recorded
            .lock()
            .unwrap()
            .stages
            .push((stage, outcome.status));
    }

    fn finish_action_span(&self, _token: KernelTraceSpanToken, ctx: &ActionFinishContext<'_>) {
        self.recorded
            .lock()
            .unwrap()
            .finished_outcomes
            .push((ctx.outcome, ctx.error_code));
    }

    fn start_approval_decide_span(
        &self,
        ctx: &ApprovalDecideStartContext<'_>,
    ) -> Option<KernelTraceSpanToken> {
        self.recorded
            .lock()
            .unwrap()
            .decide_origin_traceparents
            .push(
                ctx.origin_trace
                    .and_then(|t| t.traceparent.as_deref())
                    .map(str::to_string),
            );
        let span_id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let effective_trace = self
            .emit_child_trace
            .then(|| TraceContext::from_traceparent(DECIDE_CHILD_TP));
        Some(KernelTraceSpanToken {
            effective_trace,
            span_id,
        })
    }

    fn finish_approval_decide_span(
        &self,
        _token: KernelTraceSpanToken,
        ctx: &ApprovalDecideFinishContext<'_>,
    ) {
        self.recorded
            .lock()
            .unwrap()
            .decide_statuses
            .push(ctx.status);
    }
}

fn mini_config() -> KernelConfig {
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("mini.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("mini.*")
            .with_min_risk(ActionRisk::Destructive),
        );
    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
}

#[test]
fn six_stage_order_effective_trace_and_approval_correlation() {
    let obs = MockTraceObserver::new(true);
    let mut kernel = AgentKernel::mount_with_config(MiniApp { value: 0 }, mini_config())
        .unwrap()
        .with_trace_observer(Arc::clone(&obs) as Arc<dyn KernelTraceObserver>);

    let res = kernel
        .dispatch(
            ActionRequest::new(
                Actor::agent("bot-1"),
                "mini.add",
                json!({ "delta": 5, "secret": "SHOULD_NOT_LEAK" }),
            )
            .with_trace(TraceContext::from_traceparent(PARENT_TP).with_tracestate("rojo=1")),
        )
        .unwrap();
    assert!(matches!(res, DispatchOutcome::Applied(_)));

    let DispatchOutcome::PendingApproval(pending) = kernel
        .dispatch(
            ActionRequest::new(Actor::agent("bot-1"), "mini.reset", json!({}))
                .with_trace(TraceContext::from_traceparent(PARENT_TP)),
        )
        .unwrap()
    else {
        panic!("expected pending approval");
    };
    assert_eq!(
        pending
            .request
            .trace
            .as_ref()
            .and_then(|t| t.traceparent.as_deref()),
        Some(KERNEL_CHILD_TP)
    );

    kernel
        .decide_approval(
            pending.id,
            Actor::human("alice"),
            ApprovalDecision::Approve {
                reason: Some("ok".into()),
            },
        )
        .unwrap();

    let rec = obs.recorded.lock().unwrap();
    assert!(rec.diagnostics.is_empty());
    assert_eq!(
        &rec.stages[..6],
        &[
            (ActionStage::Validate, "ok"),
            (ActionStage::Capability, "ok"),
            (ActionStage::Concurrency, "skipped"),
            (ActionStage::EditLease, "ok"),
            (ActionStage::ApprovalGate, "skipped"),
            (ActionStage::Commit, "ok"),
        ]
    );
    assert_eq!(rec.params_seen[0].kind, "object");
    assert_eq!(rec.params_seen[0].key_count, Some(2));
    assert_eq!(
        rec.decide_origin_traceparents,
        vec![Some(KERNEL_CHILD_TP.to_string())]
    );
    assert_eq!(rec.decide_statuses, vec![Some(ApprovalStatus::Approved)]);

    let log = kernel.action_log().unwrap();
    assert_eq!(log[0].traceparent(), Some(KERNEL_CHILD_TP));
    assert_eq!(log[1].traceparent(), Some(KERNEL_CHILD_TP));
    assert_eq!(log[2].traceparent(), Some(DECIDE_CHILD_TP));
}

#[test]
fn invalid_traceparent_degrades_safely_without_blocking_action_or_polluting_log() {
    let obs = MockTraceObserver::new(false);
    let mut kernel = AgentKernel::mount_with_config(MiniApp { value: 0 }, mini_config())
        .unwrap()
        .with_trace_observer(Arc::clone(&obs) as Arc<dyn KernelTraceObserver>);

    let outcome = kernel
        .dispatch(
            ActionRequest::new(Actor::human("alice"), "mini.add", json!({ "delta": 3 }))
                .with_trace(
                    TraceContext::from_traceparent(
                        "ff-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
                    )
                    .with_tracestate("rojo=1"),
                ),
        )
        .expect("invalid traceparent must NOT block business action");
    assert!(matches!(outcome, DispatchOutcome::Applied(_)));
    assert_eq!(kernel.revision(), Revision::new(1));

    let log = kernel.action_log().unwrap();
    assert_eq!(log.len(), 1);
    assert!(log[0].trace.is_none());
    assert_eq!(log[0].traceparent(), None);

    let rec = obs.recorded.lock().unwrap();
    assert_eq!(rec.diagnostics.len(), 1);
    assert_eq!(rec.diagnostics[0].field, TraceField::TraceParent);
    assert_eq!(
        rec.diagnostics[0].error,
        TraceContextError::InvalidTraceParentVersion
    );

    kernel.set_trace_observer(Some(Arc::new(NoopTraceObserver)));
    kernel
        .dispatch(ActionRequest::new(
            Actor::human("alice"),
            "mini.add",
            json!({ "delta": 1 }),
        ))
        .unwrap();
}

#[cfg(all(feature = "debug", debug_assertions))]
#[test]
fn debug_span_propagates_w3c_trace_id_and_restores_previous_context() {
    use ironside_debug::{DebugEventKind, DebugLayer, DebugValue, LayerMask};

    ironside_debug::set_layer_mask(LayerMask::ALL);
    ironside_debug::set_trace_id(Some("outer-trace".into()));
    let _ = ironside_debug::drain_events();

    let mut kernel = AgentKernel::mount_with_config(MiniApp { value: 0 }, mini_config()).unwrap();
    let req = ActionRequest::new(Actor::human("alice"), "mini.add", json!({ "delta": 2 }))
        .with_trace(TraceContext::from_traceparent(PARENT_TP));
    kernel.dispatch(req).expect("dispatch succeeds");

    // Previous trace_id is restored after dispatch finishes.
    assert_eq!(
        ironside_debug::current_trace_id().as_deref(),
        Some("outer-trace")
    );
    ironside_debug::set_trace_id(None);

    let events = ironside_debug::drain_events();
    let span = events
        .iter()
        .find(|e| e.layer == DebugLayer::Kernel && e.kind == DebugEventKind::KernelAction)
        .expect("missing kernel.action.dispatch span");
    assert_eq!(span.target, "kernel.action.dispatch");
    assert!(span.span_id.is_some());
    assert!(span.duration_us.is_some());
    assert_eq!(
        span.trace_id.as_deref(),
        Some("4bf92f3577b34da6a3ce929d0e0e4736")
    );
    assert!(
        span.fields
            .iter()
            .any(|(k, v)| k == "action.name" && *v == DebugValue::Text("mini.add".into()))
    );
    assert!(
        span.fields
            .iter()
            .any(|(k, v)| k == "actor.id" && *v == DebugValue::Text("alice".into()))
    );
    assert!(
        span.fields
            .iter()
            .any(|(k, v)| k == "kernel.revision" && *v == DebugValue::Int(0))
    );
}
