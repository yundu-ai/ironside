# 01: 可失败存储 Trait、结构化 `StoreError` 与单事务 `KernelStore`

**What to build:** 将 `crates/kernel/src/store.rs` 重构为高内聚的 `crates/kernel/src/store/` 子目录，定义结构化 `StoreError`、`KernelMountError` 与四态 `PatchRange`，将 `EventStore` / `SnapshotStore` 演进为可失败 `Result<..., StoreError>` 契约并引入单事务原子 `KernelStore` Trait 与 `PairedStore<E, S>` 适配器，改造 **Agent Kernel** 写/读路径实现原子提交与精确错误传播，同时保持默认特性零新依赖与既有内存挂载零摩擦。

**Blocked by:** None

**Status:** done

## 模块与 API 设计

- **子目录模块化拆分（每文件严格 ≤ 500 行）**：
  - `crates/kernel/src/store/mod.rs`：定义并导出 `EventStore`、`SnapshotStore`、`KernelStore`、`PatchRange`、`SnapshotRecord`、`StoreMetadata`、`CompactionPolicy`、`CompactionReport`。
  - `crates/kernel/src/store/error.rs`：定义结构化 `StoreError`（`Io`、`Corruption`、`SchemaVersionTooNew`、`MigrationFailed`、`Serialization`、`RecoveryMismatch`、`CompactionRejected`、`Backend`）与 `KernelMountError`（`SemanticTree(SemanticTreeError)`、`Store(StoreError)`），实现 `Display` 与 `std::error::Error`。
  - `crates/kernel/src/store/memory.rs`：迁移 `InMemoryEventStore`、`InMemorySnapshotStore`，新增 `PairedStore<E, S>` 与默认别名 `InMemoryKernelStore = PairedStore<InMemoryEventStore, InMemorySnapshotStore>`。
  - `crates/kernel/src/store/ndjson.rs`：保留 `export_action_log_ndjson` / `parse_action_log_ndjson`，提供向 `StoreError::Serialization` 映射的统一内部辅助。
  - `crates/kernel/src/store/tests.rs`：内存环形窗口、四态 `PatchRange`、`PairedStore` 原子组合与假故障存储注入单测。
- **Trait 与内核路径演进**：
  - `EventStore::patches_since(since, current)` 返回 `Result<PatchRange, StoreError>`，显式区分 `UpToDate`、`Patches(Vec<RevisionPatch>)`、`WindowExceeded { oldest_available }` 与 `InvalidRange { since, current }`。
  - `SnapshotStore::latest_snapshot(&self)` 改为返回拥有值 `Result<Option<(Revision, SemanticTree)>, StoreError>`，消除磁盘后端借用生命周期限制。
  - `AgentKernel<A, St = InMemoryKernelStore>` 保持 `mount` 与 `mount_with_config` 返回 `Result<Self, SemanticTreeError>` 签名零变化；保留 `mount_with_stores(app, config, event_store, snapshot_store)` 并新增 `mount_with_store(app, config, store)`，返回 `Result<Self, KernelMountError>`。
  - `dispatch` 与 `decide_approval` 改为先通过 `store.commit_entry(entry, &meta, snapshot)` 完成单次原子落盘，再推进内存 `revision`、`semantic_tree` 与 `last_patch`；写入失败时返回 `ActionError::StorageFailed { reason }`（在 `ironside-core` 新增变体并同步刷新 `ironside-protocol` Schema 回归），内存版本保持未前移。
  - 读路径 `action_log()`、`catch_up_since()`、`latest_stored_snapshot()` 与 `KernelHandle`（`async-handle`）同步返回 `Result<..., StoreError>`，更新 `crates/protocol` 仅有的 3 处只读调用（`cli/runner.rs`、`mcp/resources.rs`、`tests/mcp_protocol_adapter.rs`），杜绝静默吞错。
- **跨包影响面核查（精确可控）**：
  - `crates/core/src/agent/mod.rs`：在 `ActionError` 新增 `StorageFailed { reason: String }` 与 `Display` 分支；
  - `crates/kernel/src/{lib,kernel/mod,kernel/dispatch,kernel/approval_ops,handle}.rs`：切换至单泛型 `St: KernelStore = InMemoryKernelStore` 并统一走 `commit_entry`；
  - `crates/kernel/tests/{observation_patch_replay_and_handle,state_machine_properties}.rs`：解包可失败读路径并新增故障假 Store 测试；
  - `crates/protocol/src/{cli/runner,mcp/resources}.rs` 与 `crates/protocol/tests/`：适配可失败读返回并刷新 `ActionError` JSON Schema 校验。

## 验收清单

- [x] `crates/kernel/src/store/` 五文件拆分完成，单文件均 ≤ 500 行，默认特性 `Cargo.toml` 零新增外部依赖
- [x] `EventStore`、`SnapshotStore`、`KernelStore` 全部采用 `Result<..., StoreError>` 可失败签名，`PatchRange` 完整区分四态
- [x] `AgentKernel::dispatch` 与 `decide_approval` 通过 `commit_entry` 单次原子提交；注入失败假 Store 回归验证内存 `Revision` / `SemanticTree` 不前移且精确返回 `ActionError::StorageFailed`
- [x] `AgentKernel::mount` / `mount_with_config` 与既有内存单测、属性测试（`proptest`）100% 兼容通过
- [x] `KernelHandle`（`--features async-handle`）与 `crates/protocol`（CLI / MCP / JSON Schema 校验）全部适配并通过测试
- [x] `ironside-kernel` 与 `crates/protocol`（lib + MCP + CLI 契约）单包门禁通过（`--no-deps` 三目标 `clippy -D warnings` 与 `cargo test` 全绿；全 workspace 门禁待合并层一并清理 `crates/core/src/agent/trace.rs:427,432` 及其他并行波次变更）

## 实现与验证步骤

1. 拆分 `store/` 目录并定义 `StoreError`、`PatchRange`、`KernelStore` 与 `PairedStore`。
2. 在 `ironside-core` 增加 `ActionError::StorageFailed` 并改造 `AgentKernel` / `KernelHandle` 写读路径。
3. 同步更新 `crates/protocol` 3 处调用与 Schema 测试，运行全量三目标门禁。

## Comments

- 待 triage 拍板：`spec.md` 开放问题 1（直接演进 vs `TryEventStore`）与开放问题 2（`ActionError::StorageFailed` 归属）。
