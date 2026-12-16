# 01: 核心层 W3C Trace Context 规范校验与内核零依赖观测钩子

**What to build:** 在不引入任何外部重依赖的前提下，为第 2 层 `ironside-core` 建立 W3C Trace Context Level 1（`traceparent` + `tracestate`）解析、校验与规范化的单一真源，并为第 3 层 `ironside-kernel` 建立零网络、零时钟、零外部依赖的 `KernelTraceObserver` 观测钩子，将安全降级与 **Action Log** 合法性不变量下沉到 **Agent Kernel** 6 步管线与 **Approval** 裁决入口。

**Blocked by:** None

**Status:** done

## 目标文件与行数预算（单文件严格 ≤ 500 行）

- `crates/core/src/agent/trace.rs`（新增，约 230 行）与 `crates/core/src/agent/trace_tests.rs`（新增，约 200 行）
- `crates/core/src/agent/mod.rs`（约 325 行）与 `crates/core/src/agent/log.rs`（约 166 行）
- `crates/kernel/src/trace.rs`（新增，约 210 行）与 `crates/kernel/src/trace_tests.rs`（新增，约 180 行）
- `crates/kernel/src/kernel/{mod,dispatch,approval_ops}.rs`（必要时拆出 `kernel/trace_hooks.rs` 确保 `dispatch.rs` ≤ 450 行）

## 交付清单

- [x] **第 2 层 W3C Trace Context 单一真源（`crates/core/src/agent/trace.rs`）**：
  - 将既有 `TraceContext` 从 `agent/mod.rs` 迁入 `trace.rs` 并原路径重导出，保证 JSON Schema 与 NDJSON 线格式 100% 向后兼容
  - 实现 `ParsedTraceParent`（`version: u8`、`trace_id: [u8; 16]`、`parent_id: [u8; 8]`、`trace_flags: u8`）及 `is_sampled()`、`trace_id_hex()`、`parent_id_hex()`、`to_canonical_header()`、`with_parent_id([u8; 8])`
  - 严格落实 W3C Level 1 `traceparent` 校验：拒绝 `version == ff`、拒绝全零 `trace-id` / `parent-id`、拒绝大写及非法十六进制；`version == 00` 强制严格 55 字节，`01..=fe` 未来版本支持第 56 字节为 `'-'` 的前向扩展并校验前 4 段
  - 实现 `ParsedTraceState` 与 `TraceContext::normalize() -> TraceNormalizationOutcome`：限制 `tracestate` 最大 512 字节与 32 条目、校验 W3C key/value 并最左去重；`traceparent` 缺失或非法时连带丢弃 `tracestate` 返回 `None`；仅 `tracestate` 畸形/超限时保留合法 `traceparent` 并产出 `TraceContextError`
  - 为 `ActionLogEntry`（`agent/log.rs`）新增只读便捷方法 `traceparent(&self) -> Option<&str>`
- [x] **第 3 层 Sans-I/O 内核观测钩子（`crates/kernel/src/trace.rs`）**：
  - 定义 `KernelTraceObserver: Send + Sync` Trait、`NoopTraceObserver`、`KernelTraceSpanToken`（含可选 `effective_trace: Option<TraceContext>`）、`ActionStage`（6 步枚举）、`ActionStageOutcome`、`ParamsMetadata { kind, key_count, byte_len }` 与 `TraceDiagnostic`
  - 从接口类型层阻断原始载荷泄露：回调上下文仅包含 `ParamsMetadata` 与受控错误码，不暴露原始 `ActionRequest.params` 或 `ActionOutcome.output`
  - 在 `AgentKernel` 增加可选 `trace_observer: Option<Arc<dyn KernelTraceObserver>>`（默认 `None` 零热路径开销，不破坏 `KernelConfig: PartialEq + Eq`），暴露 `with_trace_observer` 与 `set_trace_observer`
- [x] **管线与审批裁决埋点（`crates/kernel/src/kernel/{dispatch,approval_ops}.rs`）**：
  - `AgentKernel::dispatch` 入口强制执行 `TraceContext::normalize()`：非法值触发 `on_invalid_trace` 告警且**绝不阻断业务 Action**，保障 `ActionLogEntry.trace`（及其 `traceparent`）永远仅持久化合法规范值或 `None`
  - 按真实顺序为 6 步管线（`Validate` → `Capability` → `Concurrency` → `EditLease` → `ApprovalGate` → `Commit`）触发 `on_action_stage` 与 `finish_action_span`；若 `start_action_span` 返回 `effective_trace`，同步写入 `ActionLogEntry.trace` 与挂起 `ApprovalRecord.request.trace`
  - `AgentKernel::decide_approval` 读取 `snapshot.request.trace` 触发 `start_approval_decide_span` / `finish_approval_decide_span`，保持现有公开方法签名不变
- [x] **单元测试与 `proptest` 性质回归（`trace_tests.rs`）**：
  - 覆盖 `version=00`、未知未来版本、`version=ff`、全零 `trace-id`/`parent-id`、大写十六进制、超长/超条目/重复 key `tracestate` 及 `proptest` 随机字符串无 panic 验证
  - 通过内存 `MockTraceObserver` 验证 6 步回调顺序、审批挂起与裁决 trace 关联、`effective_trace` 写入及非法 `traceparent` 放行且 `ActionLogEntry.trace == None`

## 验收标准与质量门禁

- `ironside-core` 与 `ironside-kernel` 零新增外部依赖，无网络或系统时钟调用
- 执行全部门禁通过：
  - `cargo fmt --all -- --check`
  - `cargo check -p ironside-core --no-default-features --locked`
  - `cargo check -p ironside-kernel --no-default-features --locked`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`（含 Linux `x86_64-unknown-linux-gnu` 与 Windows `x86_64-pc-windows-msvc` 交叉目标）
  - `cargo test --workspace --locked`
- 扫描确认全部生产源文件严格 ≤ 500 行

## Comments

- 注：`crates/core/src/agent/trace.rs:427,432` 在 Rust 1.100 clippy 下存在 2 处 `clippy::manual_is_ascii_check`（`matches!(x, b'a'..=b'z')` -> `x.is_ascii_lowercase()`），待 `crates/core` 合并窗口一并清理。
