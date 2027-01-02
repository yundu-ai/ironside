use std::hint::black_box;
use std::time::Instant;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule, DispatchOutcome,
};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig};
use serde_json::{Value, json};

use crate::support::summarize_ns;

// ---------------------------------------------------------------------------
// 5. AgentKernel deterministic Action dispatch + Semantic Tree projection
// ---------------------------------------------------------------------------

struct BenchKernelApp {
    counters: Vec<u64>,
}

impl BenchKernelApp {
    fn new(items: usize) -> Self {
        Self {
            counters: vec![0; items],
        }
    }
}

impl KernelApp for BenchKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("bench.kernel", "Benchmark Kernel App", "0.6.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![ActionDescriptor::new(
            "bench.bump",
            "Bump Counter",
            "Increment a numbered counter slot",
            ActionRisk::Write,
            json!({
                "type": "object",
                "properties": { "slot": { "type": "integer" } }
            }),
        )]
    }

    fn validate_params(&self, request: &ActionRequest) -> Result<(), ActionError> {
        let slot = request
            .params
            .get("slot")
            .and_then(Value::as_u64)
            .ok_or_else(|| ActionError::InvalidParams {
                reason: "missing integer `slot`".to_string(),
            })?;
        if (slot as usize) >= self.counters.len() {
            return Err(ActionError::InvalidParams {
                reason: "slot out of bounds".to_string(),
            });
        }
        Ok(())
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "bench.bump" => {
                let slot = request.params["slot"].as_u64().unwrap_or(0) as usize;
                self.counters[slot] += 1;
                Ok(json!({ "slot": slot, "value": self.counters[slot] }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("bench")?, SemanticRole::Document)
                .with_label("Benchmark Root"),
        )?;
        for (idx, &val) in self.counters.iter().enumerate() {
            b.add_child(
                root,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("bench/slot-{idx}"))?,
                    SemanticRole::Status,
                )
                .with_label(format!("Slot {idx}"))
                .with_value(val.to_string())
                .with_action(ActionBinding::new("bench.bump")),
            )?;
        }
        b.build()
    }
}

#[test]
fn bench_5_agent_kernel_deterministic_action_and_semantic_projection() {
    let mut policy = CapabilityPolicy::default_deny();
    policy.add_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("bench.bump"),
    );
    let config = KernelConfig {
        policy,
        ..KernelConfig::default()
    };
    let mut kernel =
        AgentKernel::mount_with_config(BenchKernelApp::new(50), config).expect("mount kernel");
    let agent = Actor::agent("bench-agent");

    // 50 warmup dispatches.
    for i in 0..50usize {
        let res = kernel
            .dispatch(ActionRequest::new(
                agent.clone(),
                "bench.bump",
                json!({ "slot": i % 50 }),
            ))
            .expect("warmup dispatch");
        assert!(matches!(res, DispatchOutcome::Applied(_)));
    }

    // 1,000 measured deterministic dispatches (capability check + validation + execute +
    // action log append + full 51-node SemanticTree projection).
    const N: usize = 1_000;
    let mut samples_ns = Vec::with_capacity(N);
    let wall_start = Instant::now();
    for i in 0..N {
        let req = ActionRequest::new(agent.clone(), "bench.bump", json!({ "slot": i % 50 }));
        let t0 = Instant::now();
        let outcome = kernel.dispatch(req).expect("bench dispatch");
        samples_ns.push(t0.elapsed().as_nanos());
        black_box(outcome);
    }
    let wall_secs = wall_start.elapsed().as_secs_f64();
    let ops_per_sec = (N as f64) / wall_secs;
    let stats = summarize_ns(samples_ns);
    let semantic_nodes = kernel.semantic_tree().len();
    let revision = kernel.revision().value();

    assert_eq!(semantic_nodes, 51);
    assert!(revision >= N as u64);
    println!(
        "IRONSIDE_PUBLIC_BENCH id=agent_kernel_dispatch_and_project semantic_nodes={semantic_nodes} samples={N} ops_per_sec={ops_per_sec:.0} p50_us={:.2} p95_us={:.2} p99_us={:.2} mean_us={:.2} revision={revision}",
        stats.p50_us, stats.p95_us, stats.p99_us, stats.mean_us
    );
}
