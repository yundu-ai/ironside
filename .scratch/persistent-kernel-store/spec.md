# 持久化磁盘存储后端（SQLite WAL / `EventStore` 与 `SnapshotStore`，阶段 2D）

**Status:** done

---

## 问题陈述

阶段 1 已在 `crates/kernel` 落地 Sans-I/O 无头确定性 **Agent Kernel**，并抽象出 `EventStore`、`SnapshotStore` Trait、有界内存环形实现（`InMemoryEventStore` / `InMemorySnapshotStore`）与标准 NDJSON 导出/离线回放能力。但在进程常驻、崩溃恢复与长周期审计场景下，现有存储层存在五类核心缺口：

1. **存储 Trait 签名不可失败且借用受限**：`crates/kernel/src/store.rs` 中 `EventStore::append/entries/oldest_patch_base/patches_since` 与 `SnapshotStore::save_snapshot/latest_snapshot` 均为不可失败同步签名，无法向调用方返回磁盘 I/O、损坏、迁移或反序列化错误；同时 `latest_snapshot(&self) -> Option<(Revision, &SemanticTree)>` 要求返回引用，迫使磁盘后端要么常驻缓存整棵 **Semantic Tree**、要么无法按需反序列化。
2. **缺少单事务原子落盘边界**：`crates/kernel/src/kernel/dispatch.rs` 与 `approval_ops.rs` 当前分两步先后调用 `snapshot_store.save_snapshot(...)` 与 `event_store.append(...)`。在磁盘后端下，若两步之间进程崩溃或 I/O 失败，将导致快照 **Revision** 领先于 **Action Log**，破坏崩溃一致性。
3. **`patches_since` 语义折叠且缺少日志压缩机制**：现有 `patches_since` 仅返回 `Option<Vec<RevisionPatch>>`，将「非法未来版本 `since > current`」与「日志压缩越窗需重同步」混为一谈；同时缺乏对磁盘历史补丁或过期日志条目的显式窗口裁剪/压缩能力。
4. **缺少进程重启后的确定性恢复闭环**：`KernelApp` 当前不要求实现业务状态序列化，现有 `replay_action_log_ndjson` 会在重放时重复写入日志且无法直接挂载既有持久化库；缺少「元数据校验 + 无重复落盘确定性重放 + 最新 **Semantic Tree** 快照严格核验」以及面向大日志量的可选应用状态快照快速恢复扩展点。
5. **缺少离线持久化故障测试 Seam 与跨平台编译隔离方案**：尚无基于临时目录的重启一致性、断线追赶、越窗重置、NDJSON 互转及损坏/截断/高版本 schema 错误注入回归体系；同时 `rusqlite` `bundled` 的 C 编译 `build.rs` 在三目标交叉 `clippy` 下存在宿主机工具链约束，需在设计期提前冻结特性隔离与门禁分层策略。

## 解决方案

在严格维护 `crates/kernel`（第 3 层）默认特性 **Sans-I/O 零磁盘 I/O、零重外部依赖** 的前提下，在阶段 2D 构建可插拔的可失败存储契约与可选 SQLite WAL 磁盘后端：

1. **演进可失败存储 Trait 与单事务原子 `KernelStore`**：在 `crates/kernel/src/store/` 定义结构化 `StoreError` 与四态 `PatchRange`，将 `EventStore` / `SnapshotStore` 演进为返回 `Result<..., StoreError>` 且快照读取返回拥有值 `SemanticTree`；新增统一原子写入 Trait `KernelStore: EventStore + SnapshotStore`（提供单事务 `commit_entry` 与 `compact`）及 `PairedStore<E, S>` 适配器，保持 `InMemoryEventStore` / `InMemorySnapshotStore` 与 `AgentKernel::mount` 默认路径零摩擦。
2. **在可选 feature `sqlite-store` 下落地 SQLite WAL 后端**：新增默认关闭的 Cargo feature `sqlite-store = ["dep:rusqlite"]`（启用 `bundled`），提供 `SqliteKernelStore`：启用 `PRAGMA journal_mode = WAL`、可配置 `synchronous`、`foreign_keys = ON` 与打开期完整性快检；基于 `PRAGMA user_version` 实现版本检测、事务化 schema 迁移与高版本拒绝；单事务原子写入 `action_log`、独立 `patch_json`、`snapshots` 与 `store_meta`。
3. **建立双层进程重启恢复模型**：不破坏现有 `KernelApp` Trait，提供 `AgentKernel::open_with_store`（`app_id` 校验 + 无重复落盘确定性 **Action Log** 重放 + 最新 **Semantic Tree** 快照严格比对 + 瞬态 **EditLease** 清理 + 挂起 **Approval** / `clock` / `next_log_seq` 精确还原）；并新增零侵入可选扩展 Trait `SnapshotableKernelApp`，支持「基线应用状态快照 + 增量 **Action Log** 重放」的 $O(\Delta)$ 快速恢复与安全物理日志压缩。
4. **打通日志压缩与 NDJSON 双向无损互转**：支持按策略裁剪旧补丁窗口（释放大体积 RFC 6902 载荷并触发 `PatchRange::WindowExceeded` → `CatchUpResponse::ResyncRequired`）及在存在应用状态基线快照时的安全物理删行；实现 `SQLite ↔ NDJSON` 双向无损导出/导入。
5. **构建 100% 离线磁盘持久化测试 Seam 与分层三目标门禁**：使用零外部依赖 RAII 临时目录在 `crates/kernel/tests/persistent_sqlite_store.rs` 覆盖重启一致性、断线追赶、压缩越窗、NDJSON 互转与全量损坏/截断/高版本错误注入；明确默认三目标交叉 `clippy` 与 `sqlite-store` 本机/多平台原生 Runner 门禁边界。

## User Stories

### 特性隔离与可失败存储契约

1. 作为无头纯内存或嵌入式/移动端使用者，我希望默认构建下的 `ironside-kernel` 保持零 SQLite、零磁盘 I/O 与零 C 编译依赖，以便继续满足 Sans-I/O 与极速三目标交叉检查要求。
2. 作为持久化后端开发者，我希望 `EventStore`、`SnapshotStore` 与统一 `KernelStore` 返回结构化 `StoreError` 且提供单事务原子落盘入口，以便可靠传播磁盘 I/O、损坏、序列化与版本不兼容错误，避免进程崩溃导致日志与快照分裂。

### SQLite WAL 持久化与范围查询

3. 作为本地桌面或常驻 Agent 服务运维者，我希望启用 `sqlite-store` feature 后使用 SQLite WAL 模式持久化全部 **Action Log**、RFC 6902 `RevisionPatch` 与最新 **Semantic Tree** 快照，并按场景配置 `synchronous` 等级，以便在吞吐与崩溃持久性之间灵活权衡。
4. 作为长期演进应用的维护者，我希望存储层基于 `PRAGMA user_version` 管理 schema 版本与事务化迁移，并在旧版本进程误打开更高版本数据库时明确返回不兼容错误，以便杜绝静默数据破坏。
5. 作为断线重连的外部 AI Agent 或渲染面客户端，我希望 `patches_since(since, current)` 明确区分「已在最新」「连续补发」「非法 `since > current`」与「压缩越窗需重置」，以便准确执行增量同步或摘要重同步。

### 进程重启恢复、压缩与 NDJSON 互转

6. 作为基于既有 **KernelApp** 的开发者，我希望无需修改业务状态序列化代码即可通过 `open_with_store` 在进程重启后精确恢复 **KernelApp** 内部状态、**Semantic Tree**、挂起 **Approval**、逻辑时钟与单调递增 **Revision**，且自动验证与磁盘快照完全一致。
7. 作为高频长周期应用开发者，我希望按需实现可选的 `SnapshotableKernelApp` 扩展点，以便在物理压缩历史 **Action Log** 后仍能通过「应用状态基线快照 + 增量重放」实现 $O(\Delta)$ 快速重启恢复。
8. 作为审计、调试与迁移人员，我希望在 `SqliteKernelStore` 与标准 NDJSON 文件之间执行双向无损导出/导入，以便跨环境复现问题、做离线归档或重建数据库。
9. 作为安全与稳定性测试人员，我希望截断的数据库文件、随机损坏字节、非法 JSON 行、迁移失败或跨应用 `app_id` 混用均被拦截并返回清晰的结构化 `StoreError`，绝不 panic 或以错乱状态启动。

## 实现决策

### 1. `EventStore` / `SnapshotStore` 可失败演进与单事务原子性

经全局检索，当前 Workspace 仅 `crates/kernel` 内部定义并实现 `EventStore` / `SnapshotStore`，外部 crate 仅有 3 处只读日志/追赶调用（`crates/protocol/src/cli/runner.rs`、`crates/protocol/src/mcp/resources.rs`、`crates/protocol/tests/mcp_protocol_adapter.rs`），且仓库处于 `0.4.0` 预发布阶段。

- **方案对比与推荐选型**：
  - *备选方案（双轨 `TryEventStore` + Blanket Impl）*：保留不可失败旧 Trait 并另增 `TryEventStore` / `TrySnapshotStore`。虽对假想外部实现零破坏，但会造成 5 套并行存储 Trait 长期并存，且无法消除 `latest_snapshot -> Option<(Revision, &SemanticTree)>` 的借用锁死。
  - **推荐方案（直接演进为可失败 Trait + 统一原子 `KernelStore`）**：将 `EventStore`、`SnapshotStore` 直接演进为返回 `Result<..., StoreError>`，并通过 `KernelStore` 收敛单事务原子提交：

```rust
#[derive(Debug, Clone, PartialEq)]
pub enum PatchRange {
    UpToDate,
    Patches(Vec<RevisionPatch>),
    WindowExceeded { oldest_available: Option<Revision> },
    InvalidRange { since: Revision, current: Revision },
}

pub trait EventStore {
    fn append(&mut self, entry: ActionLogEntry) -> Result<(), StoreError>;
    fn entries(&self) -> Result<Vec<ActionLogEntry>, StoreError>;
    fn oldest_patch_base(&self) -> Result<Option<Revision>, StoreError>;
    fn patches_since(&self, since: Revision, current: Revision) -> Result<PatchRange, StoreError>;
}

pub trait SnapshotStore {
    fn save_snapshot(&mut self, revision: Revision, tree: SemanticTree) -> Result<(), StoreError>;
    fn latest_snapshot(&self) -> Result<Option<(Revision, SemanticTree)>, StoreError>;
}

pub trait KernelStore: EventStore + SnapshotStore {
    fn load_metadata(&self) -> Result<Option<StoreMetadata>, StoreError>;
    fn initialize(&mut self, meta: &StoreMetadata, initial: SnapshotRecord) -> Result<(), StoreError>;
    fn commit_entry(
        &mut self,
        entry: ActionLogEntry,
        meta: &StoreMetadata,
        snapshot: Option<SnapshotRecord>,
    ) -> Result<(), StoreError>;
    fn latest_snapshot_record(&self) -> Result<Option<SnapshotRecord>, StoreError>;
    fn latest_app_state_snapshot(&self) -> Result<Option<SnapshotRecord>, StoreError>;
    fn compact(&mut self, policy: CompactionPolicy) -> Result<CompactionReport, StoreError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreMetadata {
    pub app: KernelAppMetadata,
    pub current_revision: Revision,
    pub current_tick: LogicalTick,
    pub next_log_seq: u64,
    pub patch_window_floor_revision: Revision,
    pub compacted_before_revision: Revision,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SnapshotRecord {
    pub revision: Revision,
    pub semantic_tree: SemanticTree,
    pub app_state: Option<serde_json::Value>,
    pub created_at_seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactionPolicy {
    PrunePatchesBefore { keep_from_revision: Revision },
    PurgeEntriesBefore {
        keep_from_revision: Revision,
        allow_without_app_snapshot: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactionReport {
    pub pruned_patches: usize,
    pub purged_entries: usize,
    pub patch_window_floor_revision: Revision,
    pub compacted_before_revision: Revision,
}
```

- **对 `InMemoryEventStore` 与既有调用方的兼容策略**：
  - 提供 `PairedStore<E, S>` 将任意独立 `E: EventStore` 与 `S: SnapshotStore` 适配为 `KernelStore`，并定义默认类型别名 `pub type InMemoryKernelStore = PairedStore<InMemoryEventStore, InMemorySnapshotStore>;`。
  - `AgentKernel<A, St = InMemoryKernelStore>` 的 `mount(app)` 与 `mount_with_config(app, config)` 保持 `Result<Self, SemanticTreeError>` 签名零变更；保留 `mount_with_stores(app, config, event_store, snapshot_store)` 并新增 `mount_with_store`、`open_with_store`、`open_with_snapshotable_store`，统一返回 `Result<Self, KernelMountError>`。
  - **写路径原子性与一致性边界**：`dispatch` 与 `decide_approval` 先调用 `store.commit_entry(...)`，成功后再推进内存中的 `revision` / `semantic_tree` / `last_patch`；在 `ironside-core` 的 `ActionError` 新增 `StorageFailed { reason: String }`（同步更新 `ironside-protocol` JSON Schema 回归）以区分存储故障与业务执行失败。因 `KernelApp::execute` 不要求事务回滚，若 `app.execute` 已改写内存状态但磁盘 `COMMIT` 失败，磁盘仍停留在上一完整 **Revision**，调用方应通过 `open_with_store` 从磁盘重建一致实例。
  - **读路径错误传播**：`AgentKernel::action_log()`、`catch_up_since()`、`latest_stored_snapshot()` 与 `KernelHandle` 对应方法直接返回 `Result<..., StoreError>`（同步更新 `crates/protocol` 3 处调用），严禁静默吞掉磁盘损坏或 I/O 错误。在 `catch_up_since` 中，`PatchRange::WindowExceeded` 与 `PatchRange::InvalidRange` 均映射为既有协议枚举 `CatchUpResponse::ResyncRequired` 以保持 MCP/CLI 线协议稳定，而 `EventStore::patches_since` 保留完整四态供精确判定。

### 2. SQLite WAL 架构、Schema 版本迁移与 `StoreError`

- **特性隔离与依赖**：
  - 根 `Cargo.toml`：`rusqlite = { version = "0.37", default-features = false, features = ["bundled"] }`（落地时锁定当前 crates.io 兼容 MSRV 1.85 的稳定版）。
  - `crates/kernel/Cargo.toml`：`default = []`、`async-handle = []`、`sqlite-store = ["dep:rusqlite"]`。默认构建零 SQLite/C 依赖。
- **连接配置与打开校验（`SqliteStoreConfig`）**：
  - `SqliteSynchronous`: `Normal`（默认，WAL 模式标准持久性与性能平衡）、`Full`（最高 fsync 持久性）、`Off`（仅限临时非持久场景）。
  - 打开顺序：检查已有非空文件的 SQLite 16 字节头部魔数（快速识别截断与非 SQLite 文件）→ `PRAGMA foreign_keys = ON` → `PRAGMA busy_timeout = <ms>`（默认 5000 ms）→ `PRAGMA journal_mode = WAL`（对文件路径断言返回 `wal`，`:memory:` 允许 `memory`）→ `PRAGMA synchronous = <mode>` → `integrity_check_on_open`（默认 `true`，执行 `PRAGMA quick_check(1)`）→ 读取 `PRAGMA user_version`。
- **Schema 版本状态机（`CURRENT_SCHEMA_VERSION = 1`）**：
  - `user_version == 0` 且 `sqlite_master` 无业务表：单事务创建 v1 表与索引并设置 `PRAGMA user_version = 1`。
  - `user_version == 0` 但存在未知业务表：返回 `StoreError::Corruption`（拒绝误接管外部 SQLite 数据库）。
  - `0 < user_version < CURRENT_SCHEMA_VERSION`：按序在独立事务中执行迁移脚本并递增 `user_version`，任一步失败 `ROLLBACK` 并返回 `StoreError::MigrationFailed { from, to, reason }`。
  - `user_version > CURRENT_SCHEMA_VERSION`：拒绝打开并返回 `StoreError::SchemaVersionTooNew { found, max_supported }`。
- **V1 DDL 草案**：

```sql
CREATE TABLE store_meta (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    app_id TEXT NOT NULL,
    app_name TEXT NOT NULL,
    app_version TEXT NOT NULL,
    current_revision INTEGER NOT NULL,
    current_tick INTEGER NOT NULL,
    next_log_seq INTEGER NOT NULL,
    patch_window_floor_revision INTEGER NOT NULL DEFAULT 0,
    compacted_before_revision INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE action_log (
    seq INTEGER PRIMARY KEY,
    revision_before INTEGER NOT NULL,
    revision_after INTEGER NOT NULL,
    tick INTEGER NOT NULL,
    entry_json TEXT NOT NULL,      -- 不含 patch 的 ActionLogEntry JSON，避免重复载荷
    patch_from INTEGER NULL,
    patch_to INTEGER NULL,
    patch_json TEXT NULL           -- 独立存储 RFC 6902 RevisionPatch JSON，支持轻量补丁裁剪
);

CREATE INDEX idx_action_log_patch_to
    ON action_log(patch_to)
    WHERE patch_json IS NOT NULL;

CREATE TABLE snapshots (
    revision INTEGER PRIMARY KEY,
    semantic_tree_json TEXT NOT NULL,
    app_state_json TEXT NULL,      -- 可选 SnapshotableKernelApp 业务状态快照
    created_at_seq INTEGER NOT NULL
);
```

- **结构化 `StoreError`（默认特性导出，零 `rusqlite` 类型泄漏）**：

| 错误变体 | 典型触发场景 |
| :--- | :--- |
| `Io { path, message }` | 目录不存在、权限拒绝、只读介质、磁盘满等文件系统 I/O 错误 |
| `Corruption { detail }` | 截断 `.db` 文件、非 SQLite 头部、`SQLITE_CORRUPT`/`SQLITE_NOTADB`、`quick_check` 失败、日志 `seq`/`Revision` 链断裂、未知外来表 |
| `SchemaVersionTooNew { found, max_supported }` | `PRAGMA user_version > CURRENT_SCHEMA_VERSION` |
| `MigrationFailed { from, to, reason }` | `vN -> v(N+1)` 事务迁移脚本执行失败（已自动回滚） |
| `Serialization { context, reason }` | `entry_json` / `patch_json` / `semantic_tree_json` / `app_state_json` 或导入 NDJSON 损坏 |
| `RecoveryMismatch { reason }` | `app_id` 不匹配、重放后 `Revision`/`SemanticTree` 与磁盘快照失配、无应用状态快照却已物理压缩 |
| `CompactionRejected { reason }` | 未持有基线 `app_state_json` 或存在跨基线未决 **Approval** 时请求安全物理删行 |
| `Backend { code, reason }` | SQLite 锁超时（`SQLITE_BUSY`）、约束冲突等底层引擎错误 |

### 3. 进程重启恢复边界与 `KernelApp` 状态演进

- **零破坏性可选扩展点（`crates/kernel/src/app.rs`）**：

```rust
pub trait SnapshotableKernelApp: KernelApp {
    fn capture_state_snapshot(&self) -> Result<serde_json::Value, String>;
    fn restore_state_snapshot(&mut self, state: &serde_json::Value) -> Result<(), String>;
}
```

- **双路径恢复契约**：
  1. **标准 `KernelApp`（`AgentKernel::open_with_store`）**：
     - 空库 → 投影初始 `Revision(0)` 语义树，单事务调用 `store.initialize(...)`；
     - 非空库 → 校验 `app.metadata().id == meta.app_id` 且 `meta.compacted_before_revision == 0` → 在**无日志回写模式**下沿 `seq ASC` 确定性重放全部 `ActionLog`（覆盖 `Applied`、`PendingApproval`、`ApprovalDecided`、`Rejected` 与 `tick` 推进），还原 `app`、`approvals`（含 `approval_id` 序列）、`clock`、`next_log_seq` 与 `last_patch` → **主动清空瞬态 `EditLease`**（旧渲染面会话已断开，杜绝僵尸租约）→ 投影 `app.project_semantic_tree()` 并与 `store.latest_snapshot()` 执行严格相等比对，失配即返 `StoreError::RecoveryMismatch`。
  2. **实现 `SnapshotableKernelApp` 的应用（`AgentKernel::open_with_snapshotable_store`）**：
     - 查找带非空 `app_state_json` 的最新检查点快照 `(snap_rev, snap_tree, app_state, created_at_seq)` → 调用 `app.restore_state_snapshot(&app_state)` 跃迁至 `snap_rev` 并核验投影树与 `snap_tree` 相等 → 仅重放 `seq > created_at_seq` 的尾部增量 `ActionLog` → 核验最终 `Revision` 与最新 `SemanticTree` 快照严格一致；若库中尚无 `app_state_json` 快照，自动回退为全量重放路径。

### 4. 日志压缩与 NDJSON 双向无损互转

- **`CompactionPolicy` 双模式**：
  - `PrunePatchesBefore { keep_from_revision: Revision }`：单事务将 `revision_after <= keep_from_revision` 的 `patch_json`/`patch_from`/`patch_to` 置空并推进 `patch_window_floor_revision`。体积最大的 JSON Patch 被释放、`patches_since` 越窗返回 `PatchRange::WindowExceeded`（驱动 `CatchUpResponse::ResyncRequired`），但仍完整保留 `entry_json` 以支持标准 `KernelApp` 全量重放恢复。
  - `PurgeEntriesBefore { keep_from_revision: Revision, allow_without_app_snapshot: bool }`：单事务物理删除基线快照之前的历史 `action_log` 行并推进 `compacted_before_revision` 与 `patch_window_floor_revision`。默认（`allow_without_app_snapshot == false`）强制要求存在对应基线的 `app_state_json` 快照且无跨越基线的未决 `PendingApproval`，否则返回 `StoreError::CompactionRejected`。
- **NDJSON 双向无损互转**：
  - 导出：`export_action_log_ndjson(&store.entries()?)` 将 `entry_json` 与 `patch_json` 重建为标准 `ActionLogEntry` 后逐行序列化。
  - 导入：`import_action_log_ndjson_into_store(&mut store, &metadata, raw)` 经 `parse_action_log_ndjson` 解析并校验 `seq` 严格递增、`Revision` 链连续与目标库为空后，在单事务内批量写入 `action_log` 与同步 `store_meta`。未压缩场景下 `SQLite → NDJSON → 新 SQLite → NDJSON` 满足条目集合与重放状态双向无损等价。

### 5. 三目标交叉编译兼容性评估与门禁策略

针对仓库既有三目标门禁（macOS 本机 + `x86_64-unknown-linux-gnu` + `x86_64-pc-windows-msvc`）：

- **根因分析**：`rusqlite` 开启 `bundled` 时，`libsqlite3-sys/build.rs` 会在 `rustc` 执行前通过 `cc` 为目标三元组编译 `sqlite3.c`。即使仅执行 `cargo clippy`（不做最终链接），只要启用 `--features sqlite-store` 且目标三元组与宿主不同，若宿主机未安装目标交叉 C 编译器与系统头文件（如 Linux GNU GCC 交叉工具链或 Windows MSVC/clang-cl + Windows SDK），`build.rs` 必然失败；而去掉 `bundled` 改用系统库则会在 Windows/macOS/Linux 原生开发机引入外部 `libsqlite3` 依赖摩擦且仍需运行 `build.rs`。
- **工程化分层门禁策略**：
  1. **默认特性零 C 依赖**：`sqlite-store` 默认关闭，现有三条 `cargo clippy --workspace --all-targets --locked`（本机 + Linux + Windows 目标）完全不编译 `rusqlite`，100% 绿色无额外交叉工具链负担。
  2. **`sqlite-store` 源码零平台分支**：`crates/kernel/src/store/sqlite/` 仅使用标准库 `std::path::Path` 与 `rusqlite` 跨平台接口，严禁任何 `#[cfg(target_os = ...)]` 条件编译分叉，从源码层消除三端漂移。
  3. **多平台 `sqlite-store` 验证分层**：本地与现有单机 CI 必跑 `cargo clippy -p ironside-kernel --all-targets --features sqlite-store --locked -- -D warnings`、`--features "sqlite-store,async-handle"` 与对应 `cargo test`；跨 OS 的 `sqlite-store` 验证在 GitHub Actions 中通过原生 Runner 矩阵（`ubuntu-latest`、`macos-latest`、`windows-latest`）或预装 C 交叉工具链（`cargo-zigbuild`/`xwin`）的专用 Job 执行，不在无目标 C 工具链的宿主上对 `rusqlite/bundled` 强跑 `--target` 交叉 `clippy`。

### 6. 模块化与 500 行红线规划

将 `crates/kernel/src/store.rs` 拆分为高内聚子目录（所有文件严格 ≤ 500 行）：

```text
crates/kernel/src/store/
├── mod.rs            # EventStore / SnapshotStore / KernelStore、PatchRange、Compaction*、Metadata
├── error.rs          # StoreError、KernelMountError
├── memory.rs         # InMemoryEventStore、InMemorySnapshotStore、PairedStore、InMemoryKernelStore
├── ndjson.rs         # export / parse / import_action_log_ndjson_into_store
├── tests.rs          # 内存存储、PatchRange、NDJSON 单元测试
└── sqlite/           # #[cfg(feature = "sqlite-store")]
    ├── mod.rs        # SqliteStoreConfig、SqliteKernelStore 打开/WAL/完整性校验与 Trait 接入
    ├── schema.rs     # CURRENT_SCHEMA_VERSION、user_version 检测与事务化迁移
    ├── queries.rs    # 单事务 commit_entry、patches_since、compact 与批量 NDJSON 导入
    └── tests.rs      # SQLite 单元与错误注入测试
```

## 测试决策

1. **100% 离线临时目录测试 Seam（`crates/kernel/tests/persistent_sqlite_store.rs`）**：
   - 内置零外部依赖 RAII `TempDir`（`std::env::temp_dir()` + 进程 PID + 原子自增计数，`Drop` 自动清理 `.db` / `-wal` / `-shm`），不依赖网络或外部 CLI。
   - **重启一致性回归**：执行混合 `Applied`、`Rejected`、`PendingApproval`、`ApprovalDecided`、`advance_clock`、**EditLease** 与 `traceparent` 工作流 → 关闭释放 `AgentKernel` 与 `SqliteKernelStore` → 重开同一文件执行 `open_with_store` → 断言重启前后 `Revision`、`SemanticTree`、`pending_approvals`、`clock`、`action_log` 与导出 NDJSON 字节级完全一致，旧 `EditLease` 归零，继续提交新 **Action** 后 `Revision` 与 `seq` 严格递增。
   - **批量写入与断线追赶**：连续提交 50+ 笔变更，验证从任意中间 `Revision` 调用 `patches_since` 与 `catch_up_since`，逐条应用 RFC 6902 补丁后还原的 `SemanticTree` 与当前真相源完全一致；验证 `since == current` 与 `since > current` 返回精确变体。
   - **日志压缩与越窗重同步**：测试 `PrunePatchesBefore`（越窗返回 `PatchRange::WindowExceeded` → `CatchUpResponse::ResyncRequired`，且标准 `KernelApp` 重启全量重放仍成功）与 `PurgeEntriesBefore`（无应用状态快照时默认返回 `StoreError::CompactionRejected`；实现 `SnapshotableKernelApp` 后安全物理裁剪并通过 `open_with_snapshotable_store` 实现 $O(\Delta)$ 增量恢复）。
   - **NDJSON 双向无损互转**：验证 `SQLite → NDJSON → 新 SQLite → NDJSON` 导出结果与重放状态完全等价。
   - **损坏与不兼容错误注入**：对截断文件、非 SQLite 随机字节、`PRAGMA user_version = 99`、未知外来表、损坏 `entry_json`/`patch_json`/`semantic_tree_json`、快照与重放结果篡改失配、跨应用 `app_id` 打开分别断言命中精确 `StoreError` 变体且零 panic。
2. **质量门禁**：
   - 默认特性全量：`cargo fmt --all -- --check`、三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo build -p ironside-ui --examples --locked`。
   - `sqlite-store` 特性全量：`cargo clippy -p ironside-kernel --all-targets --features sqlite-store --locked -- -D warnings`、`cargo clippy -p ironside-kernel --all-targets --features "sqlite-store,async-handle" --locked -- -D warnings`、`cargo test -p ironside-kernel --features "sqlite-store,async-handle" --locked`、`cargo publish -p ironside-kernel --dry-run --locked`。

## 范围之外

- 不在阶段 2D 引入多进程并发写或分布式复制（SQLite 单写者架构与 **Agent Kernel** 单写者模型天然对齐）。
- 不在本阶段引入透明加密（SQLCipher）、远程对象存储备份或流式归档服务。
- 不在本阶段将 SQLite 持久化设为 `ironside-ui` 示例应用的强制默认模式。

## 待确认开放问题

1. **`EventStore` 演进路线确认**：是否同意推荐方案（在 `0.4.0` 预发布阶段直接将 `EventStore` / `SnapshotStore` 演进为可失败 `Result<..., StoreError>` 并同步更新 `crates/protocol` 3 处调用），还是坚持保留不可失败旧 Trait 并另起 `TryEventStore`？
2. **`ActionError::StorageFailed` 归属确认**：是否允许在 `ironside-core` 的 `ActionError` 新增 `StorageFailed { reason: String }` 变体（同步刷新 `ironside-protocol` Schema 回归），还是收敛进既有 `ActionError::ExecutionFailed` 以保持 `ironside-core` 线协议零变更？
3. **CI `sqlite-store` 跨平台矩阵**：是否在本阶段向 `.github/workflows/ci.yml` 增加 `macos-latest` / `windows-latest` 的 `ironside-kernel --features sqlite-store` 校验 Job，或先在 `ubuntu-latest` 执行 `sqlite-store` 门禁并在发版前矩阵复核？
4. **快照保留策略默认值**：`snapshots` 表默认仅保留最新 1 份快照（覆写旧快照以最小化体积），还是按可配置间隔保留最近 $K$ 份检查点快照（便于时间点回溯与安全压缩）？
