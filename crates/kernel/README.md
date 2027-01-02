# ironside-kernel

**English** | [简体中文](README.zh-CN.md)

Sans-I/O headless deterministic `Agent Kernel` for the [Ironside](https://github.com/yundu-ai/ironside) framework.

`ironside-kernel` sits at **Layer 3** of the Ironside workspace architecture and depends by default only on `ironside-core`, `json-patch`, `serde`, and `serde_json` (optional features add `ironside-debug` or bundled `rusqlite`). It has zero graphics, windowing, terminal, networking, or async-runtime dependencies, allowing any `KernelApp` to run identically in headless CLI/MCP servers, tests, terminal hosts, and GPU desktop/mobile surfaces.

## Key Capabilities

- **Single-writer deterministic state machine (`AgentKernel`)**: Mounts any `KernelApp`, projects its `SemanticTree`, and commits typed `ActionRequest`s with monotonically increasing `Revision` numbers.
- **Optimistic concurrency & soft editing leases**: Detects stale `expected_revision` writes and protects active human input via TTL-bounded `EditLease` governance (`LeaseConflictPolicy`).
- **Default-Deny `CapabilityPolicy` & native `Approval` workflow**: Evaluates every action by `Actor`, action pattern, risk level, and target subtree; routes high-risk actions through a built-in pending approval state machine and logical clock (`ClockAdvanceReport`).
- **Incremental observation & catch-up**: Generates collapsed `SemanticSummary` views, paginated `query_subtree` responses, and RFC 6902 JSON Patch diffs (`compute_rfc6902_patch` / `apply_rfc6902_patch`).
- **Auditable `Action Log` & offline replay**: Pluggable `EventStore` and `SnapshotStore` traits with bounded in-memory defaults, NDJSON export/import, and deterministic offline replay (`replay_action_log_ndjson`).
- **Optional runtime-agnostic `KernelHandle`**: Cross-thread handle exposing both blocking calls and `std::future::Future` (`KernelFuture`) plus change subscriptions, without binding to `tokio` or any specific async executor.

## Feature Flags

| Feature        | Default | Optional Dependencies | Description                                                                                                                              |
| -------------- | ------- | --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `async-handle` | Off     | —                     | Enables `KernelHandle`, `KernelFuture`, `KernelSnapshot`, `KernelChangeEvent`, and `KernelSubscription`                                  |
| `debug`        | Off     | `ironside-debug`      | Emits zero-residue debug telemetry events for kernel action dispatch, revision commits, and approval state transitions                   |
| `sqlite-store` | Off     | `rusqlite` (bundled)  | Enables `SqliteKernelStore` (SQLite WAL backend via bundled `rusqlite`), `SqliteStoreConfig`, and schema migrations (`CURRENT_SCHEMA_VERSION`) |

## Public API Overview

| Symbol                                                                            | Role                                                                                                        |
| --------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| `KernelApp` / `KernelAppMetadata` / `SnapshotableKernelApp`                       | UI-independent application trait and optional JSON state-snapshot extension for $O(\Delta)$ restart recovery |
| `AgentKernel` / `KernelConfig`                                                    | Deterministic kernel state machine, `open_with_store` / `open_with_snapshotable_store`, and governance config |
| `ApprovalResolution` / `ClockAdvanceReport`                                       | Structured approval resolution and logical-tick expiration receipts                                         |
| `build_summary`, `query_subtree`, `compute_rfc6902_patch`, `apply_rfc6902_patch`  | Observation and incremental RFC 6902 patch utilities                                                        |
| `EventStore`, `SnapshotStore`, `KernelStore`, `PairedStore`, `StoreError`         | Fallible storage contracts, atomic `commit_entry`, `CompactionPolicy`, and in-memory implementations        |
| `export_action_log_ndjson`, `parse_action_log_ndjson`, `import_action_log_ndjson_into_store`, `replay_action_log_ndjson` | Bidirectional NDJSON log interop and deterministic offline replay |
| `SqliteKernelStore` (`sqlite-store` feature)                                      | Optional SQLite WAL disk backend (`SqliteStoreConfig`, `SqliteSynchronous`, `PRAGMA user_version` migrations) |
| `KernelHandle` (`async-handle` feature)                                           | Cross-thread synchronous/async facade and change event broadcaster                                          |

## Usage

```rust
use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule, DispatchOutcome,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig};
use serde_json::{Value, json};

struct CounterApp {
    count: i64,
}

impl KernelApp for CounterApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("counter.demo", "Counter Demo", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![ActionDescriptor::new(
            "counter.increment",
            "Increment Counter",
            "Increment by step",
            ActionRisk::Write,
            json!({
                "type": "object",
                "properties": { "step": { "type": "integer", "minimum": 1 } },
                "required": ["step"],
                "additionalProperties": false
            }),
        )]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        let step = request.params["step"]
            .as_i64()
            .filter(|&v| v >= 1)
            .ok_or_else(|| ActionError::InvalidParams {
                reason: "step must be >= 1".into(),
            })?;
        self.count += step;
        Ok(json!({ "count": self.count }))
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("counter")?, SemanticRole::Document)
                .with_label("Counter"),
        )?;
        b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("counter/value")?, SemanticRole::Status)
                .with_value(self.count.to_string()),
        )?;
        b.build()
    }
}

let policy = CapabilityPolicy::human_and_system_default().with_rule(
    CapabilityRule::allow(ActorSelector::Kind { kind: ActorKind::Agent })
        .with_action_pattern("counter.*"),
);
let mut kernel = AgentKernel::mount_with_config(
    CounterApp { count: 0 },
    KernelConfig::default().with_policy(policy),
)?;

let outcome = kernel.dispatch(ActionRequest::new(
    Actor::agent("assistant-1"),
    "counter.increment",
    json!({ "step": 2 }),
))?;
assert!(matches!(outcome, DispatchOutcome::Applied(_)));
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Testing & Benchmarks

```bash
# Run tests (default and with async-handle)
cargo test -p ironside-kernel --all-features --locked

# Run hot-path benchmarks
cargo bench -p ironside-kernel --bench kernel_hotpaths
```

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
