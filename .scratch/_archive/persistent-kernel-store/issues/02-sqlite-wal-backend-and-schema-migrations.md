# 02: 可选 `sqlite-store` 特性、SQLite WAL 后端与 `user_version` Schema 迁移

**What to build:** 在默认关闭的可选 Cargo feature `sqlite-store` 下落地基于 `rusqlite`（`bundled`）的 `SqliteKernelStore`，实现 WAL 模式与可配置 `synchronous`/`foreign_keys`/`busy_timeout` 初始化、打开期文件头与 `quick_check` 完整性检查、基于 `PRAGMA user_version` 的版本检测与事务化 schema 迁移、单事务原子写入 `ActionLogEntry` + `RevisionPatch` + 最新 **Semantic Tree** 快照 + `store_meta`，以及索引化的四态 `patches_since` 范围查询。

**Blocked by:** `01: 可失败存储 Trait、结构化 StoreError 与单事务 KernelStore`

**Status:** done

## 模块与 API 设计

- **Cargo 特性隔离（保持默认 Sans-I/O 纯净）**：
  - 根 `Cargo.toml` `[workspace.dependencies]` 声明 `rusqlite = { version = "...", default-features = false, features = ["bundled"] }`（兼容 MSRV 1.85）。
  - `crates/kernel/Cargo.toml` 新增 `sqlite-store = ["dep:rusqlite"]` 且不纳入 `default`；默认特性下 `cargo tree -p ironside-kernel` 零 `rusqlite` / `libsqlite3-sys` 依赖。
  - `crates/kernel/src/store/sqlite/` 严禁出现 `#[cfg(target_os = ...)]` 条件编译分支，确保三端源码完全一致。
- **子目录模块化拆分（每文件严格 ≤ 500 行）**：
  - `crates/kernel/src/store/sqlite/mod.rs`：
    - 定义 `SqliteSynchronous::{Normal, Full, Off}` 与 `SqliteStoreConfig`（含 `synchronous`、`busy_timeout_ms`、`integrity_check_on_open`）；
    - 提供 `SqliteKernelStore::open(path, config)` 与 `open_in_memory(config)`；
    - 打开阶段顺序执行：非空文件 16 字节 SQLite 魔数探测 → `PRAGMA foreign_keys = ON` → `PRAGMA busy_timeout` → `PRAGMA journal_mode = WAL`（文件路径校验返回值确为 `wal`）→ `PRAGMA synchronous` → 可选 `PRAGMA quick_check(1)` → `schema::ensure_schema`。
    - 为 `SqliteKernelStore` 实现 `EventStore`、`SnapshotStore`、`KernelStore`。
  - `crates/kernel/src/store/sqlite/schema.rs`：
    - 常量 `CURRENT_SCHEMA_VERSION: u32 = 1`；
    - `user_version == 0` 且无用户表 → 单事务建 `store_meta`、`action_log`（含部分索引 `idx_action_log_patch_to`）、`snapshots` 并置 `PRAGMA user_version = 1`；
    - `user_version == 0` 但存在未知表 → 返回 `StoreError::Corruption`；
    - `0 < user_version < CURRENT` → 顺序事务化迁移，单步失败立即回滚并返回 `StoreError::MigrationFailed { from, to, reason }`；
    - `user_version > CURRENT` → 返回 `StoreError::SchemaVersionTooNew { found, max_supported }`。
  - `crates/kernel/src/store/sqlite/queries.rs`：
    - `initialize` 与 `commit_entry` 统一在 `BEGIN IMMEDIATE ... COMMIT` 单事务中写入 `action_log`（`entry_json` 与 `patch_json` 分列存储）、可选 `snapshots`（含 `app_state_json` 扩展列）并更新 `store_meta`；
    - `patches_since(since, current)` 利用 `idx_action_log_patch_to` 仅反序列化目标区间 `patch_json`，精确区分 `UpToDate`、`Patches`、`InvalidRange` 与 `WindowExceeded`；
    - 统一将 `rusqlite::Error` 映射为结构化 `StoreError`（`SQLITE_NOTADB`/`SQLITE_CORRUPT` → `Corruption`、JSON 异常 → `Serialization`、文件系统失败 → `Io`、其余 → `Backend`），绝不对外暴露 `rusqlite` 类型。
  - `crates/kernel/src/store/sqlite/tests.rs`：覆盖 WAL 模式验证、各 `synchronous` 配置、单事务失败回滚、四态 `patches_since`、`user_version` 高版本拒绝、截断/非 SQLite 头部与损坏 JSON 单元测试。

## 验收清单

- [x] `sqlite-store` 特性默认关闭，`cargo tree -p ironside-kernel`（默认特性）不含 `rusqlite` 或 `libsqlite3-sys`
- [x] 文件数据库打开后生效 `journal_mode = wal`、`foreign_keys = ON` 与指定 `synchronous` 等级，且 `:memory:` 模式正常工作
- [x] `PRAGMA user_version` 覆盖空库初始化、外来非空库拒绝、顺序事务迁移回滚与高版本返回 `StoreError::SchemaVersionTooNew`
- [x] `commit_entry` 单事务原子落盘 `action_log`、`patch_json`、`snapshots` 与 `store_meta`，事务内故障完整回滚无残留
- [x] `patches_since` 经部分索引准确返回 `UpToDate` / `Patches` / `InvalidRange` / `WindowExceeded`
- [x] `crates/kernel/src/store/sqlite/*.rs` 全部 ≤ 500 行，本机 `--features sqlite-store` 及 `--features "sqlite-store,async-handle"` `clippy --no-deps -D warnings` 与 `test` 全绿，默认三目标 `clippy --no-deps` 无回归

## 实现与验证步骤

1. 在根 `Cargo.toml` 与 `crates/kernel/Cargo.toml` 注册可选 `sqlite-store` 特性与 `rusqlite`（`bundled`）。
2. 实现 `store/sqlite/{mod,schema,queries,tests}.rs` 并导出 `SqliteKernelStore` / `SqliteStoreConfig` / `SqliteSynchronous`。
3. 运行默认特性三目标 `clippy` 与本机 `--features sqlite-store` 全套 `clippy`/`test`。

## Comments

- `rusqlite` `bundled` 在非原生交叉目标缺少 C 编译器时的分层验证策略见 `spec.md` 第 5 节与 Issue 05。
