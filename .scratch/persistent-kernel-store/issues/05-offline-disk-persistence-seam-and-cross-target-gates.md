# 05: 离线磁盘持久化集成测试 Seam、文档同步与三目标工程门禁

**What to build:** 在 `crates/kernel/tests/persistent_sqlite_store.rs` 构建基于零外部依赖 RAII 临时目录的 100% 离线磁盘持久化集成测试 Seam，端到端验证重启字节级一致、批量写入断线追赶、日志压缩越窗重置、NDJSON 双向无损互转与 7 类损坏/截断/高版本错误注入；同步更新 `crates/kernel` 双语文档与 CI 门禁配置，完成默认特性与 `sqlite-store` 特性的全量质量门禁验收。

**Blocked by:** `03: 进程重启确定性恢复与可选 SnapshotableKernelApp 状态快照扩展点`, `04: 日志压缩窗口裁剪与 NDJSON 双向无损互转`

**Status:** done

## 测试 Seam 与交付清单

- **零外置依赖的离线临时目录 Seam（`crates/kernel/tests/persistent_sqlite_store.rs`，`#![cfg(feature = "sqlite-store")]`）**：
  - 使用标准库 `std::env::temp_dir()` + 进程 PID + `AtomicU64` 构建 RAII `TempDir`，实现 `Drop` 自动清理目录及其 `.db` / `-wal` / `-shm` 文件，无需新增 `dev-dependencies`、无网络与全局状态依赖。
  - 复用同一测试领域模型构建标准 `KernelApp` 与 `SnapshotableKernelApp` 两套测试夹具，覆盖确定性投影、多风险动作、审批与租约。
- **五大端到端集成测试矩阵**：
  1. **重启前后字节级一致**：连续执行 `Applied`、权限 `Rejected`、`RevisionConflict`、`PendingApproval`、审批批准/拒绝、`advance_clock`、**EditLease** 申请与 W3C `traceparent` 透传 → 显式 `drop(kernel)` 关闭连接 → 重开同一文件执行 `open_with_store` → 断言 `revision`、`semantic_tree`、`pending_approvals`、`clock`、`action_log`、`export_action_log_ndjson` 完全一致、旧 `EditLease` 归零，随后继续执行新 **Action** 并裁决遗留 **Approval**，验证 `Revision` 与 `seq` 单调连续。
  2. **批量写入与多点断线追赶**：连续提交 60 笔状态变更，分别从 `Revision(0)`、`Revision(17)`、`Revision(42)`、`Revision(60)` 与非法未来版本 `Revision(99)` 校验 `patches_since` 四态与 `catch_up_since`，逐条应用 RFC 6902 补丁验证还原出的 `SemanticTree` 与当前真相源完全相等。
  3. **日志压缩与越窗重同步**：
     - `PrunePatchesBefore`：越窗查询精确返回 `PatchRange::WindowExceeded` 与 `CatchUpResponse::ResyncRequired`，保留窗口内继续连续补发，且标准 `KernelApp` 重启全量重放依旧精确恢复；
     - `PurgeEntriesBefore`：无应用状态快照时默认返回 `StoreError::CompactionRejected`；启用 `SnapshotableKernelApp` 后安全物理裁剪，重启经 `open_with_snapshotable_store` 快速增量恢复并与崩溃前完全一致。
  4. **NDJSON 双向无损互转**：验证 `SQLite → NDJSON → 新 SQLite → NDJSON` 导出条目与行文本完全等价，且经由 `replay_action_log_ndjson` 与 `open_with_store` 还原出一致的 **Semantic Tree** 与 **Revision**。
  5. **全量故障与损坏注入（全部零 panic 且命中精确 `StoreError`）**：
     - 截断 `.db` 文件（16 字节头截断 / 尾部页截断）→ `StoreError::Corruption`；
     - 非 SQLite 随机垃圾文件 → `StoreError::Corruption`；
     - 篡改 `PRAGMA user_version = 99` → `StoreError::SchemaVersionTooNew { found: 99, .. }`；
     - 预建无 `user_version` 的无关表 → `StoreError::Corruption`；
     - SQL 注入损坏 `entry_json` / `patch_json` / `semantic_tree_json` → `StoreError::Serialization`；
     - SQL 篡改快照树与重放结果不一致 → `StoreError::RecoveryMismatch`；
     - 不同 `app_id` 的 **KernelApp** 打开已有库 → `StoreError::RecoveryMismatch`。
- **文档与 CI 门禁同步**：
  - 更新 `crates/kernel/README.md` 与 `crates/kernel/README.zh-CN.md`，补充 `sqlite-store` 启用方式、WAL 配置、重启恢复边界与 `SnapshotableKernelApp`。
  - 按开放问题 3 决策更新 `.github/workflows/ci.yml`（至少在 `ubuntu-latest` 主检查 Job 增加 `--features sqlite-store` 及 `--features "sqlite-store,async-handle"` 门禁；若批准多端矩阵则补齐 macOS/Windows 原生 Runner）。

## 验收清单

- [x] `crates/kernel/tests/persistent_sqlite_store.rs` 全部 5 组端到端用例 100% 离线通过且测试结束后零临时文件残留
- [x] `crates/kernel/README.md` 与 `crates/kernel/README.zh-CN.md` 双语同步更新
- [x] 核查 `crates/kernel/src/**/*.rs` 与 `crates/kernel/tests/persistent_sqlite_store.rs` 全部文件严格 ≤ 500 行
- [x] `ironside-kernel` 默认特性与三目标 `clippy --no-deps -D warnings`、`cargo test --no-default-features`、`cargo fmt -p ironside-kernel -- --check` 全绿（全 workspace 门禁与 CI 配置在合流波次统一收口）
- [x] `sqlite-store` 特性门禁全绿：`cargo clippy --no-deps -p ironside-kernel --all-targets --features "sqlite-store,async-handle" -- -D warnings`、`cargo test -p ironside-kernel --features sqlite-store`、`cargo test -p ironside-kernel --features "sqlite-store,async-handle"`

## 实现与验证步骤

1. 编写 `crates/kernel/tests/persistent_sqlite_store.rs` 离线临时目录测试夹具与 5 组端到端集成测试。
2. 更新 `crates/kernel` 双语 README 与 CI 门禁步骤。
3. 运行全量默认特性 + `sqlite-store` 特性门禁与单文件 ≤ 500 行检查。

## Comments

- 本 Issue 完成后即标志阶段 2D 全量交付收口，进入双轴 Code Review（Standards + Spec）。
