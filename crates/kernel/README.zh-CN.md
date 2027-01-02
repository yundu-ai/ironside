# ironside-kernel

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 框架的 Sans-I/O 无头确定性 `Agent Kernel`。

`ironside-kernel` 位于 Ironside 工作区架构的**第 3 层**，默认仅依赖 `ironside-core`、`json-patch`、`serde` 与 `serde_json`（按需启用可选 feature 时才引入 `ironside-debug` 或内置 `rusqlite`），零图形、零窗口、零终端、零网络、零特定异步运行时依赖。任意 `KernelApp` 均可在无头 CLI/MCP 服务、自动化测试、终端宿主以及桌面/移动端 GPU 渲染面中以完全一致的行为运行。

## 核心能力

- **单写者确定性状态机（`AgentKernel`）**：挂载任意 `KernelApp`，投影统一 `SemanticTree`，并在每次成功提交类型化 `ActionRequest` 后单调递增 `Revision`。
- **乐观并发与软编辑租约**：通过 `expected_revision` 校验拦截过期写入，并通过带 TTL 的 `EditLease`（`LeaseConflictPolicy`）保护人类正在编辑的节点免被并发覆写。
- **默认拒绝 `CapabilityPolicy` 与原生 `Approval` 状态机**：按 `Actor`、动作通配符、风险等级与目标子树评估权限；高风险动作自动进入挂起审批队列，并由逻辑时钟统一推进超时（`ClockAdvanceReport`）。
- **增量观测与断线追赶**：支持大集合折叠摘要（`build_summary`）、分页子树查询（`query_subtree`）以及 RFC 6902 JSON Patch 增量同步（`compute_rfc6902_patch` / `apply_rfc6902_patch`）。
- **可审计 `Action Log` 与离线重放**：提供可插拔 `EventStore` / `SnapshotStore` 存储抽象与默认有界内存实现，支持标准 NDJSON 导出/解析与确定性离线回放（`replay_action_log_ndjson`）。
- **可选运行时无关 `KernelHandle`**：跨线程句柄同时支持阻塞调用、`std::future::Future`（`KernelFuture`）以及变更事件订阅，不绑定 `tokio` 或任何特定异步执行器。

## Feature Flags

| Feature        | 默认值 | 可选依赖               | 说明                                                                                                                           |
| -------------- | ------ | ---------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `async-handle` | 关闭   | —                      | 启用 `KernelHandle`、`KernelFuture`、`KernelSnapshot`、`KernelChangeEvent` 与 `KernelSubscription`                             |
| `debug`        | 关闭   | `ironside-debug`       | 为内核动作分发、修订提交与审批流转发射零残留调试探针事件                                                                       |
| `sqlite-store` | 关闭   | `rusqlite`（bundled）  | 启用基于内置 `rusqlite` 的 `SqliteKernelStore`（SQLite WAL 磁盘后端）、`SqliteStoreConfig` 与 `PRAGMA user_version` 事务迁移   |

## 公开 API 概览

| 符号                                                                              | 职责                                                                 |
| --------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| `KernelApp` / `KernelAppMetadata` / `SnapshotableKernelApp`                       | 零界面依赖的应用定义 trait 与可选 JSON 业务状态快照扩展点（支持 $O(\Delta)$ 重启恢复） |
| `AgentKernel` / `KernelConfig`                                                    | 确定性内核状态机、`open_with_store` / `open_with_snapshotable_store` 与治理配置 |
| `ApprovalResolution` / `ClockAdvanceReport`                                       | 审批裁决回执与逻辑时钟推进过期摘要                                   |
| `build_summary`、`query_subtree`、`compute_rfc6902_patch`、`apply_rfc6902_patch`  | 语义观测与 RFC 6902 增量补丁工具                                     |
| `EventStore`、`SnapshotStore`、`KernelStore`、`PairedStore`、`StoreError`         | 可失败存储契约、单事务 `commit_entry`、`CompactionPolicy` 与内存实现 |
| `export_action_log_ndjson`、`parse_action_log_ndjson`、`import_action_log_ndjson_into_store`、`replay_action_log_ndjson` | NDJSON 双向无损互转与确定性离线重放 |
| `SqliteKernelStore`（`sqlite-store` feature）                                     | 可选 SQLite WAL 磁盘后端（`SqliteStoreConfig`、`SqliteSynchronous`、`CURRENT_SCHEMA_VERSION`） |
| `KernelHandle`（`async-handle` feature）                                          | 跨线程同步/异步门面与变更事件广播器                                  |

## 使用示例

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

## 测试与基准

```bash
# 运行全部测试（包含 async-handle）
cargo test -p ironside-kernel --all-features --locked

# 运行热点路径基准测试
cargo bench -p ironside-kernel --bench kernel_hotpaths
```

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
