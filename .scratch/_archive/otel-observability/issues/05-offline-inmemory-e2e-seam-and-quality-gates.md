# 05: 离线内存导出端到端测试 Seam 与阶段 2E 质量门禁收口

**What to build:** 基于 `opentelemetry_sdk` 内存 Span/指标导出器（`InMemorySpanExporter` / `InMemoryMetricExporter`）构建 100% 离线、零端口、零外置 Collector 的端到端测试 Seam（`crates/protocol/tests/otel_observability_e2e.rs`），串联既有内存双工 MCP 通道与 Headless CLI 入口直连 `KernelHandle` 与 **Action Log**，全面验证跨线程父子追踪连续性、6 步管线事件与核心指标、敏感参数零泄露、非法 `traceparent`/`tracestate` 安全降级与全量 Workspace 三目标工程门禁。

**Blocked by:** `03: MCP 与无头 CLI 协议适配器观测埋点及 2A HTTP 钩子契约对接`, `04: 可选 otel-otlp 导出器与 SDK 生命周期管理`

**Status:** done

## 目标文件与行数预算（生产源文件严格 ≤ 500 行）

- `crates/protocol/src/otel/testing.rs`（完善内存导出断言辅助，≤ 200 行）
- `crates/protocol/tests/otel_observability_e2e.rs`（新增离线端到端集成测试套件）

## 交付清单

- [x] **离线端到端测试夹具与通用断言（`otel/testing.rs`、`tests/otel_observability_e2e.rs`）**：
  - 使用 `#[cfg(feature = "otel")]` 门控端到端测试套件，通过 `OtelTelemetryBundle::in_memory(...)` 串联 `AgentKernel::with_trace_observer` → `KernelHandle::spawn` → `McpServerAdapter::with_telemetry` / `execute_cli_with_telemetry`
  - 封装确定性断言工具：校验导出 Span 树的 `trace_id` / `parent_span_id` / `span_id` 连续性、检索 `ActionStage` 事件序列、读取核心指标聚合值，并遍历全部导出 Span 与指标标签验证敏感哨兵值零出现
- [x] **Seam A — 内存双工 MCP 全链路端到端回归**：
  - 复用 `serve_stream` 内存双工流发送携带真实 W3C `traceparent`（`00-T-S_ext-01`）与 `tracestate`（`vendor=ok,ironside=v1`）的 `tools/call`、`resources/read` 与 `resources/subscribe` JSON-RPC 报文
  - 断言完整 4 跳父子链路连续：`external(T, S_ext)` → `ironside.protocol.mcp.tools.call(T, parent=S_ext, span=S_mcp)` → `ironside.kernel.action(T, parent=S_mcp, span=S_kernel)` → `ActionLogEntry.trace.traceparent == "00-T-S_kernel-01"` 且 `tracestate` 完整保留
  - 覆盖 Schema 校验失败、越权 `PermissionDenied`、乐观并发 `RevisionConflict` 与 `EditLease` 冲突，断言 6 步 `ironside.stage.*` 事件顺序、`SpanKind::Server` vs `SpanKind::Internal` 状态映射与 `ironside.kernel.actions.total` / `conflicts.total` / `action.duration` 指标精确匹配
- [x] **Seam B — Headless CLI 全链路与异步审批闭环回归**：
  - 通过 `execute_cli_with_telemetry` 携带 `--traceparent` / `--tracestate` 依次执行 `observe`、`invoke`（触发高风险 `PendingApproval`）、`approvals approve`（人工 `Actor` 批准提交）与 `log export`
  - 断言 CLI 入口 Span、内核挂起 Span（`Status::Unset`）与异步 `ironside.kernel.approval.decide` Span 共享原始 `trace_id` 且父子关系连续；断言 `ironside.kernel.approvals.total` 计入 `created` 与 `approved`，且导出的 NDJSON **Action Log** 可经 `replay_action_log_ndjson` 确定性重放
- [x] **Seam C — 敏感参数脱敏与非法 W3C 上下文安全降级回归**：
  - 在 `ActionRequest.params` 与 `ActionOutcome.output` 中注入哨兵字符串（如 `SECRET_PAYLOAD_DO_NOT_LEAK_42`），断言全部导出 Span 属性/事件/Status 描述与全部指标标签均**不含**该哨兵值，仅保留 `params.kind` / `params.key_count` / `params.byte_len`
  - 传入 `version=ff`、全零 `trace-id`、全零 `parent-id`、大写十六进制、畸形/超长 `tracestate`，断言业务 **Action** 正常提交且 **Revision** 推进、非法 `traceparent` 场景 `ActionLogEntry.trace == None`、仅 `tracestate` 非法场景保留合法 `traceparent`，且 `ironside.trace.invalid_context` 事件与 `ironside.trace.invalid_context.total` 计数准确递增
- [x] **阶段 2E 全量工程门禁与行数审计收口**：
  - 扫描 `crates/*/src/**/*.rs`，确认全部手写生产源文件严格 **≤ 500 行**
  - 验证 `ironside-core` / `ironside-kernel` 依赖树零网络与零 OpenTelemetry 依赖，第 4 层各 crate 严格零横向依赖
  - 核对所有 4+1 核心指标名称与属性集合完全遵守低基数红线，并完成全特性矩阵与三目标门禁收口验证

## 验收标准与质量门禁

- `crates/protocol/tests/otel_observability_e2e.rs` 在完全离线环境下 100% 确定性通过，零外网请求、零端口占用、零全局状态串扰
- 执行以下全量门禁全部通过（0 error、0 warning）：
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`（含 Linux / Windows 双交叉目标）
  - `cargo clippy -p ironside-protocol --all-targets --features otel --locked -- -D warnings`（含 Linux / Windows 双交叉目标）
  - `cargo clippy -p ironside-protocol --all-targets --features otel-otlp --locked -- -D warnings`（含 Linux / Windows 双交叉目标）
  - `cargo test --workspace --locked`、`cargo test -p ironside-protocol --features otel --locked`、`cargo test -p ironside-protocol --features otel-otlp --locked`
  - `cargo build -p ironside-ui --examples --locked`

## Comments
