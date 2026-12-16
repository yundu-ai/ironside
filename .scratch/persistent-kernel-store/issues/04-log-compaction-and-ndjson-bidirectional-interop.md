# 04: 日志压缩窗口裁剪与 NDJSON 双向无损互转

**What to build:** 为 `SqliteKernelStore` 与 `InMemoryKernelStore` 实现显式日志压缩/窗口裁剪能力（区分「仅裁剪补丁载荷窗口」与「基于基线快照的安全物理删行」），确保越窗后 `patches_since` 与 `catch_up_since` 确定性返回 `WindowExceeded` / `ResyncRequired`；同时打通 `SqliteKernelStore` 与标准 NDJSON 格式之间的双向无损导出与单事务批量导入。

**Blocked by:** `02: 可选 sqlite-store 特性、SQLite WAL 后端与 user_version Schema 迁移`, `03: 进程重启确定性恢复与可选 SnapshotableKernelApp 状态快照扩展点`

**Status:** done

## 模块与 API 设计

- **双模式日志压缩（`CompactionPolicy` & `CompactionReport`）**：
  - `CompactionPolicy::PrunePatchesBefore { keep_from_revision: Revision }`：
    - 在单一 SQLite 事务内将 `revision_after <= keep_from_revision` 的 `action_log.patch_json`、`patch_from`、`patch_to` 置空，更新 `store_meta.patch_window_floor_revision = max(old, keep_from_revision)`；
    - 回收体积最大的 RFC 6902 补丁数据并使越窗查询稳定触发重置提示，同时**保留全部 `entry_json`**，保证未实现 `SnapshotableKernelApp` 的标准 **KernelApp** 仍可通过全量 **Action Log** 重放恢复。
  - `CompactionPolicy::PurgeEntriesBefore { keep_from_revision: Revision, allow_without_app_snapshot: bool }`：
    - 默认（`allow_without_app_snapshot = false`）执行两项前置保护校验：
      1. 存在 `revision >= keep_from_revision`（或精确基线）且含非空 `app_state_json` 的检查点快照；
      2. 不存在产生于被裁剪区间内、截至当前仍处于 `Pending` 状态的 **Approval**（防止裁剪后丢失挂起审批上下文）。
    - 校验不通过返回 `StoreError::CompactionRejected`；通过后在单一事务内物理删除对应旧 `action_log` 行并推进 `compacted_before_revision` 与 `patch_window_floor_revision`。
  - 在 `AgentKernel::compact_log(&mut self, policy: CompactionPolicy) -> Result<CompactionReport, StoreError>` 与 `KernelHandle`（可选 `async-handle`）提供统一入口，返回 `CompactionReport { pruned_patches, purged_entries, patch_window_floor, compacted_before }`。
- **压缩后的 `patches_since` 范围契约**：
  - `since == current` → 始终返回 `PatchRange::UpToDate`；
  - `since > current` → 始终返回 `PatchRange::InvalidRange { since, current }`；
  - `since < current` 且 `since < patch_window_floor_revision` 或中间补丁链条因裁剪断裂 → 返回 `PatchRange::WindowExceeded { oldest_available }`，`AgentKernel::catch_up_since` 映射为 `CatchUpResponse::ResyncRequired { current_revision, summary }`；
  - `since >= patch_window_floor_revision` 且链条连续 → 正常返回 `PatchRange::Patches(...)`。
- **NDJSON 双向无损互转（`crates/kernel/src/store/ndjson.rs` + `sqlite/queries.rs`）**：
  - 导出：`export_action_log_ndjson(&store.entries()?)` 将分列存储的 `entry_json` 与 `patch_json` 重建为完整 `ActionLogEntry` 后逐行编码，字段顺序与语义与内存后端完全一致。
  - 导入：`import_action_log_ndjson_into_store(&mut store, &metadata, raw) -> Result<usize, StoreError>`：
    1. 经 `parse_action_log_ndjson` 解析并校验全部 JSON 行（畸形行返 `StoreError::Serialization`）；
    2. 校验 `seq` 严格递增、`revision_before`/`revision_after` 演进连续（异常返 `StoreError::Corruption`）；
    3. 校验目标库当前为空（非空库拒绝覆盖并返 `StoreError::Corruption`）；
    4. 在单一 `BEGIN IMMEDIATE ... COMMIT` 事务内批量写入 `action_log` 并更新 `store_meta`（`current_revision`、`current_tick`、`next_log_seq`）。

## 验收清单

- [x] `PrunePatchesBefore` 在 SQLite 与内存存储上正确裁剪旧补丁并推进 `patch_window_floor_revision`，越窗返回 `PatchRange::WindowExceeded` 与 `CatchUpResponse::ResyncRequired`，且标准 **KernelApp** 重启全量重放仍精确一致
- [x] `PurgeEntriesBefore` 在缺 `app_state_json` 基线快照或存在跨基线 `Pending` **Approval** 时返回 `StoreError::CompactionRejected`；满足前提时安全删行，重启通过 `open_with_snapshotable_store` 精确恢复
- [x] 压缩单事务执行，保留窗口内 `patches_since` 继续按序补发、`since == current` 返回 `UpToDate`、`since > current` 返回 `InvalidRange`
- [x] `SQLite → NDJSON → 新 SQLite → NDJSON` 对未压缩库满足 `Vec<ActionLogEntry>` 结构、NDJSON 行文本与重放恢复状态完全等价；坏 JSON、乱序 `seq`、非空库导入返回对应 `StoreError`
- [x] 所有涉及文件均 ≤ 500 行，默认特性与 `--features "sqlite-store,async-handle"` `clippy --no-deps -D warnings` 与 `test` 全绿

## 实现与验证步骤

1. 在 `store/memory.rs` 与 `store/sqlite/queries.rs` 实现 `compact` 双模式与前置保护校验。
2. 在 `store/ndjson.rs` 与 `SqliteKernelStore` 实现单事务 `import_action_log_ndjson_into_store` 并接入 `AgentKernel::compact_log` / `KernelHandle`。
3. 编写压缩越窗与 NDJSON 双向等价单元测试并跑全套门禁。

## Comments

- 可按需在 `SqliteKernelStore` 暴露独立运维方法 `checkpoint_wal()`，避免在热路径压缩事务中阻塞读连接。
