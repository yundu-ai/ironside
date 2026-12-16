# 02: 协议层 `otel` 特性隔离、语义约定与内核 Span/指标导出器

**What to build:** 在第 4 层 `crates/protocol`（`ironside-protocol`）新增默认关闭的纯本地可选特性 `otel`（仅依赖 `opentelemetry` 与 `opentelemetry_sdk`，零 `tokio` / `tonic` / 网络栈），落地 Ironside OpenTelemetry 语义约定常量与脱敏工具、W3C ↔ OTel 上下文双向桥接、`OtelKernelTraceObserver`（覆盖内核 Span、6 步管线 Span Events 与 4+1 核心轻量指标）以及基于内存导出器的离线测试夹具。

**Blocked by:** `01: 核心层 W3C Trace Context 规范校验与内核零依赖观测钩子`

**Status:** done

## 目标文件与行数预算（单文件严格 ≤ 500 行）

- `Cargo.toml`、`crates/protocol/Cargo.toml`、`crates/protocol/src/lib.rs`
- `crates/protocol/src/otel/mod.rs`（约 150 行）：重导出与 `OtelTelemetryBundle`
- `crates/protocol/src/otel/semconv.rs`（约 180 行）：语义约定常量与安全脱敏映射
- `crates/protocol/src/otel/context.rs`（约 140 行）：W3C ↔ OTel 上下文双向桥接
- `crates/protocol/src/otel/kernel.rs`（约 280 行）：`OtelKernelTraceObserver` 与 4+1 核心指标
- `crates/protocol/src/otel/testing.rs`（约 130 行）：内存导出离线测试夹具

## 交付清单

- [x] **Cargo Feature 与纯本地依赖隔离**：
  - 在根 `Cargo.toml` 锁定同一兼容 `rust-version = "1.85"` minor 系列的 `opentelemetry` 与 `opentelemetry_sdk`（启用 `trace`、`metrics`、`testing` 特性）
  - 保持 `ironside-protocol` 的 `default = ["schema", "mcp", "cli"]` 不变，新增 `otel = ["dep:opentelemetry", "dep:opentelemetry_sdk"]` 并在 `lib.rs` 以 `#[cfg(feature = "otel")] pub mod otel;` 隔离导出；严禁在 `otel` 特性拉入 `tokio`、`tonic` 或任何 C/OpenSSL 依赖
- [x] **语义约定与脱敏模块（`otel/semconv.rs`）**：
  - 统一定义 Span 名（`ironside.kernel.action`、`ironside.kernel.approval.decide`、`ironside.protocol.mcp.*`、`ironside.protocol.cli.command`）、6 步阶段事件名（`ironside.stage.*`）、诊断事件名（`ironside.trace.invalid_context`）、属性键与 4+1 指标名常量
  - 实现 `ActionError` / `TraceContextError` 到受控低基数 `error.type` 枚举码的转换，严禁原始 `params`、`output` 或未受控自由文本错误原因进入 Span 或指标
- [x] **W3C ↔ OpenTelemetry 上下文桥接（`otel/context.rs`）**：
  - 实现 `ParsedTraceParent` + `tracestate` 到远程 `opentelemetry::Context` / `SpanContext`（`is_remote = true`）的确定性构造
  - 实现从已启动 Span 提取规范小写 W3C `TraceContext`（`00-<trace_id>-<span_id>-<flags>` + 原 `tracestate`），用于写入 `KernelTraceSpanToken.effective_trace` 与下游父子透传
- [x] **内核观测适配器与核心指标（`otel/kernel.rs`）**：
  - 实现 `OtelKernelTraceObserver`（`impl KernelTraceObserver`）：创建 `ironside.kernel.action`（`SpanKind::Internal`）与 `ironside.kernel.approval.decide`（按原挂起 `request.trace` 关联）
  - 记录 6 步管线 Span Events 并按语义约定设置 `Status::Ok`（`Applied`）/ `Status::Unset`（`PendingApproval`）/ `Status::Error`（拒绝错误码）；在 Observer 内用 `Instant::now()` 计算耗时而不破坏内核 Sans-I/O 确定性
  - 注册并记录核心低基数指标：`ironside.kernel.actions.total`、`ironside.kernel.approvals.total`、`ironside.kernel.conflicts.total`、`ironside.kernel.action.duration`（单位 `s`）与 `ironside.trace.invalid_context.total`（严禁混入 `actor.id` / `approval.id` / `trace_id` / `semantic_key`）
- [x] **统一装配与离线夹具（`otel/{mod,testing}.rs`）**：
  - 实现无全局状态污染的 `OtelTelemetryBundle`（含 Resource 属性 `service.name`/`service.version`/`ironside.app.*`、`force_flush()`、`shutdown()`）与 `OtelTelemetryBundle::in_memory(...)`（基于 `InMemorySpanExporter` + `SimpleSpanProcessor` 与 `InMemoryMetricExporter`）
  - 编写单测验证直连 `AgentKernel` 与跨线程 `KernelHandle` 下的 Span 父子链接、阶段事件、审批关联、核心指标计数与脱敏红线

## 验收标准与质量门禁

- 默认编译与 `--no-default-features` 均零 `opentelemetry` 依赖
- 执行全部门禁通过：
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo clippy -p ironside-protocol --all-targets --features otel --locked -- -D warnings`（含 Linux/Windows 双交叉目标）
  - `cargo test --workspace --locked` 与 `cargo test -p ironside-protocol --features otel --locked`
- 扫描确认全部生产源文件严格 ≤ 500 行

## Comments
