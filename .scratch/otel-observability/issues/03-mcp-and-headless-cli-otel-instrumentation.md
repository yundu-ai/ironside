# 03: MCP 与无头 CLI 协议适配器观测埋点及 2A HTTP 钩子契约对接

**What to build:** 为第 4 层 `ironside-protocol` 建立零重依赖的 `ProtocolTelemetry` 统一观测钩子，并在 `otel` 特性下提供 `OtelProtocolTelemetry` 实现，完整覆盖 MCP 服务端 **Protocol Adapter**（`tools/call`、`resources/read`、`resources/subscribe`/`unsubscribe`）、无头 CLI 命令（全局 `--traceparent`/`--tracestate` 与 `execute_cli_with_telemetry`）以及与阶段 2A HTTP/SSE 网关（`HttpObservabilityHook`）的对接契约，闭合跨边界父子 Span 传递链路。

**Blocked by:** `02: 协议层 otel 特性隔离、语义约定与内核 Span/指标导出器`

**Status:** done

## 目标文件与行数预算（单文件严格 ≤ 500 行）

- `crates/protocol/src/telemetry.rs`（新增，约 140 行）：零重依赖 `ProtocolTelemetry` Trait 与 `NoopProtocolTelemetry`
- `crates/protocol/src/mcp/{server,resources}.rs`（更新后均 ≤ 440 行）
- `crates/protocol/src/cli/{args,runner,mod}.rs`（更新后 `runner.rs` ≤ 450 行）
- `crates/protocol/src/otel/protocol.rs`（新增，约 220 行）与 `crates/protocol/src/otel/http_bridge.rs`（新增，约 140 行）

## 交付清单

- [x] **零重依赖协议层观测钩子（`crates/protocol/src/telemetry.rs`）**：
  - 定义 `ProtocolTelemetry: Send + Sync` Trait、`NoopProtocolTelemetry`、`ProtocolSpanToken`（含 `propagated_trace: Option<TraceContext>` 供入口适配器注入 `ActionRequest.trace`）、MCP 与 CLI 入口/完成事件结构体
  - 确保未启用 `otel` 特性时 MCP 与 CLI 仍统一调用 `TraceContext::normalize()` 执行 W3C 校验、安全降级与诊断通知，避免在业务适配层堆砌 `#[cfg(feature = "otel")]` 样板
- [x] **MCP 协议适配器埋点（`crates/protocol/src/mcp/{server,resources}.rs`）**：
  - 保留 `McpServerAdapter::new(...)` 向后兼容，新增 `McpServerAdapter::with_telemetry(kernel, actor, telemetry)`
  - 为 `tools/call`、`resources/read`、`resources/subscribe`/`unsubscribe` 提取 `_meta.traceparent` 与 `_meta.tracestate` 并规范化；非法值记录诊断并安全降级，合法值作为 `ironside.protocol.mcp.*` 入口 Span 的远程父上下文
  - 在 `tools/call` 中将入口 Span 返回的 `propagated_trace`（`00-<trace_id>-<mcp_span_id>-<flags>`）注入 `ActionRequest.trace`，打通 `外部 → MCP Span → Kernel Action Span → ActionLogEntry.trace` 4 跳父子链
  - 将动态资源 URI 归一化为低基数模板 `ironside.mcp.resource_template`（如 `ironside://semantic/node/{semantic_key}`），并记录 `ironside.schema.validation`、`rpc.jsonrpc.error_code` 与受控 `error.type`
- [x] **无头 CLI 协议适配器埋点（`crates/protocol/src/cli/{args,runner,mod}.rs`）**：
  - 将 `--traceparent` 与 `--tracestate` 设为 `CliArgs` 的 `global = true` 可选参数（完全兼容既有 `invoke --traceparent`，同时覆盖 `observe`/`actions`/`approvals`/`log`），不隐式读取环境变量以保持测试纯净
  - 保留 `execute_cli(...)` 兼容，新增 `execute_cli_with_telemetry(...)`；在全部子命令入口创建 `ironside.protocol.cli.command`（`SpanKind::Server`），记录 `ironside.cli.command`、`ironside.cli.json_mode`、`ironside.cli.exit_code` 与 `ironside.actor.*`
  - 在 `invoke` 中注入 CLI 入口 Span 的 `propagated_trace` 至 `ActionRequest.trace`；非法 `--traceparent` 触发诊断告警，且在 `--json` 模式下严禁污染 `stdout` 契约信封
- [x] **OTel 协议适配器与阶段 2A HTTP 桥接契约（`otel/{protocol,http_bridge}.rs`）**：
  - 实现 `OtelProtocolTelemetry`（`impl ProtocolTelemetry`），落实 `SpanKind::Server` 状态映射（客户端/业务 4xx 类拒绝为 `Status::Unset` + `error.type`，内部故障为 `Status::Error`）与严禁记录原始参数的脱敏红线
  - 在 `http_bridge.rs` 落地零冲突的 `HttpTraceBridge` / `OtelHttpTraceAdapter`（按 OTel HTTP 语义约定记录 `{method} {http.route}`、`http.request.method`、`http.route`、`http.response.status_code`、`ironside.problem.type` 与 SSE 生命周期事件，并返回子 `TraceContext`）及独立单元测试，确保阶段 2A 落地后零改造对接

## 验收标准与质量门禁

- 既有 MCP（`tests/mcp_protocol_adapter.rs`）与 CLI（`tests/headless_cli_contract.rs`）回归测试 100% 通过
- 新增单测覆盖 MCP 3 类入口、CLI 全子命令、`http_bridge` 语义属性与子 `traceparent` 注入
- 执行全部门禁通过：
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo clippy -p ironside-protocol --all-targets --features otel --locked -- -D warnings`（含 Linux/Windows 双交叉目标）
  - `cargo test --workspace --locked` 与 `cargo test -p ironside-protocol --features otel --locked`
- 扫描确认全部生产源文件严格 ≤ 500 行

## Comments
