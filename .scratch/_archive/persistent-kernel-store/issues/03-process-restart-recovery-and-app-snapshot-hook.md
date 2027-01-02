# 03: 进程重启确定性恢复与可选 `SnapshotableKernelApp` 状态快照扩展点

**What to build:** 在保持现有 `KernelApp` Trait 零破坏的前提下，为 **Agent Kernel** 建立双路径进程重启恢复机制：`open_with_store`（面向所有既有 **KernelApp**：元数据 `app_id` 校验 + 无重复落盘确定性 **Action Log** 重放 + 最新 **Semantic Tree** 快照严格核验）与 `open_with_snapshotable_store`（面向实现可选 `SnapshotableKernelApp` 的应用：基线应用状态快照跃迁 + 尾部增量 **Action Log** 重放），保证重启后业务状态、**Semantic Tree**、挂起 **Approval**、逻辑时钟与单调递增 **Revision** 精确一致。

**Blocked by:** `01: 可失败存储 Trait、结构化 StoreError 与单事务 KernelStore`, `02: 可选 sqlite-store 特性、SQLite WAL 后端与 user_version Schema 迁移`

**Status:** done

## 模块与 API 设计

- **可选应用状态快照扩展点（`crates/kernel/src/app.rs`）**：
  - 既有 `KernelApp` 签名保持不变；新增可选扩展 Trait：
    - `SnapshotableKernelApp: KernelApp`
    - `fn capture_state_snapshot(&self) -> Result<serde_json::Value, String>`
    - `fn restore_state_snapshot(&mut self, state: &serde_json::Value) -> Result<(), String>`
  - 新增 `mount_snapshotable_with_store` / `open_with_snapshotable_store`（或通过内核内部可选回调钩子在每次提交 `Revision` 时捕获 `app_state_json`），由 `commit_entry` 在同一事务中将 `app_state_json` 与 `SemanticTree` 快照原子落盘。
- **共享无重复落盘重放核心（`crates/kernel/src/replay.rs` + `crates/kernel/src/kernel/`）**：
  - 从 `replay_action_log_ndjson` 抽离内部确定性重放引擎 `replay_entries_into_kernel(..., persist_entries: bool)`：
    - 离线 NDJSON 重放（`persist_entries = true`）：保持既有行为，向新内存内核写入日志；
    - 磁盘重启恢复（`persist_entries = false`）：绝不重复向 `store` 追加既有 `ActionLogEntry` 或重复递增已落盘的 `seq`。
  - 重放过程逐条还原：
    - `clock` 推进至 `max(clock, entry.tick)`；
    - `Applied` → 校验 `revision_before`、执行 `app.execute(req)` 并推进 `revision` 至 `revision_after`；
    - `PendingApproval { approval_id }` → 还原挂起审批单并断言生成的 `ApprovalId == approval_id`；
    - `ApprovalDecided { approval_id, status, decided_by, reason, .. }` → 还原审批裁决（`Approved` 同步推进状态与 `revision`，妥善处理 `Rejected`/`Cancelled`/`Expired`）；
    - `Rejected` → 仅同步 `clock` 与 `seq` 游标；
    - 恢复结束后设定 `next_log_seq = max_seq + 1`、`last_patch`（最近带补丁记录），并**主动清空瞬态 `EditLease`**（旧附着界面进程已终止，杜绝重启后僵尸租约）。
- **双路径启动挂载与一致性护栏**：
  - `AgentKernel::open_with_store(app, config, store) -> Result<Self, KernelMountError>`：
    1. 空库 → 初始化 `store_meta` 与 `Revision(0)` 快照；
    2. 非空库 → 校验 `app.metadata().id == meta.app_id` 且 `meta.compacted_before_revision == 0`（若历史日志已物理删除则立即返回 `StoreError::RecoveryMismatch`）；
    3. 全量无回写重放 `ActionLog`；
    4. 投影 `app.project_semantic_tree()` 并与 `store.latest_snapshot()` 严格比对 `(revision, semantic_tree)`，任何差异返回 `StoreError::RecoveryMismatch`。
  - `AgentKernel::open_with_snapshotable_store(app, config, store) -> Result<Self, KernelMountError>`：
    1. 查询最新含非空 `app_state_json` 的检查点快照 `(snap_rev, snap_tree, app_state, created_at_seq)`；
    2. 存在则调用 `app.restore_state_snapshot(&app_state)` 跃迁至 `snap_rev`、核验投影匹配 `snap_tree`，仅重放 `seq > created_at_seq` 的增量记录；不存在则回退全量重放；
    3. 完成最终 `Revision` 与最新 `SemanticTree` 快照严格核验。

## 验收清单

- [x] `SnapshotableKernelApp` 定义于 `crates/kernel/src/app.rs` 并由 `crates/kernel/src/lib.rs` 导出，全部既有 `KernelApp` 零改动编译通过
- [x] `AgentKernel::open_with_store` 覆盖空库初始化与非空库恢复，恢复期零重复日志写入，重启后 `Revision`、`SemanticTree`、`clock`、`next_log_seq`、`pending_approvals`、`last_patch` 精确一致且 `active_leases()` 为空
- [x] 恢复后继续提交新 **Action** 或裁决重启前挂起 **Approval**，产出的 `seq`、`approval_id` 与 **Revision** 连续递增无冲突
- [x] `AgentKernel::open_with_snapshotable_store` 实现基线 `app_state_json` 快照跃迁 + 尾部增量重放，结果与全量重放字节级一致
- [x] 针对 `app_id` 失配、磁盘快照被篡改、损坏 `app_state_json`、以及无应用状态快照却已被物理压缩的库均返回 `StoreError::RecoveryMismatch`
- [x] `replay_action_log_ndjson` 复用共享重放核心、既有测试全绿，所有文件严格 ≤ 500 行

## 实现与验证步骤

1. 在 `crates/kernel/src/app.rs` 新增 `SnapshotableKernelApp` 并在 `AgentKernel` 接入可选快照捕获钩子。
2. 抽离 `crates/kernel/src/replay.rs` 共享无回写重放引擎，实现 `open_with_store` 与 `open_with_snapshotable_store`。
3. 编写内存与 SQLite 重启恢复单元/集成测试并运行 `clippy` 与 `test`。

## Comments

- 若开放问题 4 选定保留最近 $K$ 份检查点快照，`latest_app_state_snapshot()` 将直接选取最新带 `app_state_json` 的检查点，与本设计完全正交。
