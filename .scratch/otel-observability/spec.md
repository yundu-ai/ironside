# 阶段 2E：W3C Trace Context 与 OpenTelemetry 语义约定及导出

**Status:** done

---

## 问题陈述

阶段 1 已落地 Sans-I/O 无头确定性 **Agent Kernel**（`ironside-kernel`）、统一 **Semantic Tree**、6 步治理管线（**Actor** / **Action** / **Revision** / **EditLease** / **Capability** / **Approval** / **Action Log**）与本地 **Protocol Adapter**（JSON-RPC 2.0 / MCP、标准化 `--json` CLI），`ironside-core` 也已在 `ActionRequest` 与 `ActionLogEntry` 中预留了 `trace: Option<TraceContext>`（含 `traceparent` / `tracestate`）。但在多主体协同、远端接入与生产排障场景下，现有可观测性仍存在四类核心缺口：

1. **缺少 W3C Trace Context 规范校验与安全降级机制**：当前 MCP（`crates/protocol/src/mcp/server.rs`）与 CLI（`crates/protocol/src/cli/runner.rs`）直接将原始字符串装入 `TraceContext` 并写入 `ActionLogEntry.trace`，未校验版本 `ff`、全零 `trace-id`/`parent-id`、长度/十六进制格式与 `tracestate` 长度和条目上限；畸形输入可能污染 **Action Log** 或在下游分布式追踪系统中引发链路断裂。
2. **缺少内核级非侵入式观测钩子**：`AgentKernel::dispatch`（6 步管线）与 `AgentKernel::decide_approval` 尚无零重依赖的观测回调接口，无法在不破坏 Sans-I/O 确定性与零网络依赖红线的前提下采集阶段耗时、并发/租约冲突、审批挂起与裁决指标。
3. **缺少跨边界 OpenTelemetry 语义约定与敏感参数脱敏规范**：外部传入的 `traceparent`、**Protocol Adapter** 入口（MCP `tools/call` / `resources/read` / `resources/subscribe`、无头 CLI、阶段 2A HTTP/SSE 网关）与跨线程运行的 `KernelHandle` 之间尚未形成统一的 Span 命名、父子 `trace_id`/`parent_span_id` 传递链路、Span 状态映射、核心指标集合与业务参数脱敏红线。
4. **缺少零外网离线端到端观测验证 Seam**：缺乏基于 `opentelemetry_sdk` 内存导出器的离线自动化回归，无法在 CI 中确定性验证全链路 Span 父子连续性、**Action Log** 一致性、脱敏合规性与非法 `traceparent` 安全降级行为。

## 解决方案

严格遵循 `ADR-0013`、`ADR-0014` 的五层单向依赖与 Contract-First 规范，采用「核心零重依赖协议与钩子 + 协议层可选特性隔离导出」的双层设计，分四部分交付阶段 2E：

1. **第 2 层（`ironside-core`）— 零外部依赖 W3C Trace Context 单一真源**：
   - 将 `TraceContext` 迁入独立子模块 `crates/core/src/agent/trace.rs`（原路径 `ironside_core::agent::TraceContext` 100% 兼容重导出），新增 `ParsedTraceParent`、`ParsedTraceState`、`TraceContextError` 与 `TraceContext::normalize()`。
   - 完整实现 W3C Trace Context Level 1 校验与规范化（含未来版本前向兼容与 `tracestate` 条目/长度安全防护），为 **Agent Kernel**、MCP、CLI 以及阶段 2A HTTP 网关提供唯一解析真源，消除重复实现。
   - 在 `ActionLogEntry` 上补充只读便捷访问器 `traceparent(&self) -> Option<&str>`，保持现有 JSON Schema 与 NDJSON 线格式（`trace: Option<TraceContext>`）100% 向后兼容。
2. **第 3 层（`ironside-kernel`）— Sans-I/O 零依赖内核观测钩子**：
   - 新增 `crates/kernel/src/trace.rs`，定义零外部依赖的 `KernelTraceObserver` Trait、`NoopTraceObserver`、`KernelTraceSpanToken`、`ActionStage`、`TraceDiagnostic` 等纯类型。
   - 在 `AgentKernel` 上以可选 `Option<Arc<dyn KernelTraceObserver>>` 挂接（默认 `None`，保持 `KernelConfig: PartialEq + Eq` 不变且未注入时零虚调用与零时钟开销）。
   - `AgentKernel::dispatch` 与 `decide_approval` 在入口强制执行 `TraceContext::normalize()`：合法值透传并驱动观测钩子，非法值安全降级并触发 `TraceDiagnostic` 告警，**严禁阻断业务 Action 且确保 `ActionLogEntry.trace` 仅持久化合法规范值或 `None`**。
3. **第 4 层（`ironside-protocol`）— 可选 `otel` / `otel-otlp` 特性与统一语义约定**：
   - 保持默认特性 `default = ["schema", "mcp", "cli"]` 零改动；新增默认关闭的 `otel` 特性（仅引入纯 Rust `opentelemetry` 与 `opentelemetry_sdk`，零 `tokio` / `tonic` / 原生 TLS 依赖）与独立子特性 `otel-otlp`（按需启用纯 Rust OTLP/HTTP Protobuf 导出）。
   - 落地 `crates/protocol/src/telemetry.rs`（零重依赖 `ProtocolTelemetry` 钩子，供 MCP/CLI 复用）与 `crates/protocol/src/otel/` 子模块，实现 Ironside OpenTelemetry 语义约定、敏感参数严格脱敏、`OtelKernelTraceObserver`、`OtelProtocolTelemetry`、核心轻量指标以及与阶段 2A `HttpObservabilityHook` 的对接契约。
   - 通过显式 W3C `traceparent` 在 `ActionRequest.trace` 中跨 `KernelHandle` 后台单写者线程传递，形成 `外部 traceparent → Protocol Adapter 入口 Span → ironside.kernel.action Span → ActionLogEntry.trace.traceparent` 的完整父子链路。
4. **100% 离线内存导出端到端测试 Seam**：
   - 基于 `opentelemetry_sdk` 的 `InMemorySpanExporter` 与 `InMemoryMetricExporter`，复用既有内存双工 MCP（`serve_stream`）与 CLI（`execute_cli_with_telemetry`）入口构建零网络、零端口、零外置 Collector 的确定性 E2E 回归套件。

## User Stories

### 依赖边界与安全部署

1. 作为纯无头或极简嵌入式集成者，我希望 `ironside-core`、`ironside-kernel` 与默认编译的 `ironside-protocol` 不引入任何 OpenTelemetry、gRPC 或异步网络依赖，以便保持极简依赖树与快速编译。
2. 作为平台维护者，我希望 `otel` 核心导出/语义约定与 `otel-otlp` 网络推送分离为两档默认关闭特性，以便离线测试与自定义 Exporter 无需拉入网络栈，且 macOS / Linux / Windows 三目标 `clippy` 零告警。

### W3C Trace Context 规范与安全降级

3. 作为分布式 Agent 编排平台开发者，我希望通过 MCP `_meta.traceparent`、CLI `--traceparent` 或阶段 2A HTTP 请求头传入 W3C `traceparent` 与 `tracestate`，在观测后台看到从编排器到 **Protocol Adapter** 再到 **Agent Kernel** 与 **Action Log** 的连续父子追踪树。
4. 作为生产系统运维者，我希望当外部客户端发送畸形 `traceparent`（如 `version=ff`、全零 `trace-id`/`parent-id`、非法十六进制或超长 `tracestate`）时，业务 **Action** 不被中断、**Action Log** 不写入脏数据，且监控系统能收到结构化诊断告警计数。

### 内核治理可见性与敏感数据保护

5. 作为可观测性工程师，我希望在单条 `ironside.kernel.action` Span 内直观看到 6 步管线各阶段（校验、**Capability**、乐观并发、**EditLease**、**Approval** 门禁、提交与 **Revision** 推进）的执行事件与异步审批裁决关联，同时通过核心指标监控动作吞吐、耗时分布、审批流转与冲突率。
6. 作为安全合规负责人，我希望系统严禁将原始业务 `ActionRequest.params`、`ActionOutcome.output` 或未受控原始错误文本写入 Span 属性或指标标签，确保隐私与敏感载荷零泄露。

## 实现决策

### 1. 五层依赖与 Cargo Feature 拆分设计

| Crate | 层级 | 新增依赖 | Feature 变更 | 核心职责 |
|---|---|---|---|---|
| `ironside-core` | 第 2 层 | **无** | 无（复用既有 `schema`） | `agent/trace.rs`：W3C `traceparent`/`tracestate` 解析、校验、规范化与错误枚举；`ActionLogEntry::traceparent()` 便捷方法 |
| `ironside-kernel` | 第 3 层 | **无** | 无（复用既有 `async-handle`） | `src/trace.rs`：`KernelTraceObserver` Trait、`NoopTraceObserver`、`ActionStage`、`TraceDiagnostic` 及 `dispatch`/`decide_approval` 埋点 |
| `ironside-protocol` | 第 4 层 | `otel`: `opentelemetry`, `opentelemetry_sdk`<br>`otel-otlp`: `opentelemetry-otlp`, `tokio` | 默认 `default` 不变；新增 `otel = []` 与 `otel-otlp = ["otel", ...]` | `src/telemetry.rs` 协议观测钩子；`src/otel/` 语义约定、内核/协议适配器、脱敏工具、内存测试 Seam 与可选 OTLP/HTTP 导出 |

#### `otel` 与 `otel-otlp` 拆分取舍

- **推荐拆分为 `otel` + `otel-otlp` 两个独立特性**（两者默认均关闭）：
  - `otel` 仅依赖 `opentelemetry` 与 `opentelemetry_sdk`（同一锁定 minor 系列，兼容 `rust-version = "1.85"` 与 Rust Edition 2024，开启 `trace`、`metrics`、`testing` 特性），**零 `tokio`、零 `tonic`、零 HTTP/TLS 栈**，可独立支持内存测试 Seam、标准输出/自定义 SpanProcessor 与嵌入式宿主复用既有 Provider。
  - `otel-otlp` 依赖 `otel`、`opentelemetry-otlp`（采用 OTel 规范默认推荐的 `http-proto` + 纯 Rust `rustls`，**不引入 `tonic` / `protoc` / C `openssl`**）与最小特性 `tokio`，专门提供生产环境 OTLP/HTTP Protobuf 批量推送能力，确保 macOS / Linux / Windows 三目标交叉 `clippy` 零系统依赖障碍。

### 2. W3C Trace Context Level 1 校验与安全降级规则

`crates/core/src/agent/trace.rs` 严格落实 W3C Trace Context Level 1 规范：

1. **`traceparent` 语法与语义校验**：
   - 基本结构：`{version}-{trace-id}-{parent-id}-{trace-flags}`（由 `'-'` 分隔）。
   - `version`：2 位十六进制，**严禁 `ff`**；当 `version == 00` 时总长度必须严格为 **55 字节**；当 `version` 为 `01..=fe`（未知未来版本）时，前 55 字节必须满足 4 段格式，若总长度 `> 55` 则第 56 字节必须为 `'-'`，后续扩展字段忽略但保留前 4 段校验，实现前向兼容。
   - `trace-id`：32 位十六进制，**严禁全 0**（`00000000000000000000000000000000`）。
   - `parent-id`：16 位十六进制，**严禁全 0**（`0000000000000000`）。
   - `trace-flags`：2 位十六进制（bit 0 = `0x01` 表示 `sampled`）。
   - 大小写规范：**遵循 W3C Level 1 严格小写十六进制规则**（仅接受 `[0-9a-f]`，拒绝大写 `A-F`；规范化输出始终为 55 字节小写 `00-{trace-id}-{parent-id}-{flags}`，未来版本保留其合法 2 位版本号）。同时裁剪首尾 ASCII 空白（OWS），拒绝内部空白与控制字符。
2. **`tracestate` 透传与安全防护**：
   - 依赖有效 `traceparent`：若 `traceparent` 缺失或非法，按 W3C §3.3 **一并丢弃 `tracestate`**，规范化结果为 `None`。
   - 合法 `traceparent` 下的 `tracestate` 防护上限：总字节数上限 `MAX_TRACESTATE_BYTES = 512`、最大条目数 `MAX_TRACESTATE_ENTRIES = 32`；逐条校验 W3C key（`[a-z][a-z0-9_\-*/]{0,255}` 或 `{tenant}@{system}`）与 value（可打印 ASCII `0x20..=0x7E`，不含 `,` / `=`，末尾非空格，长度 `<= 256`），按最左优先去重。
   - 若 `tracestate` 超长或含非法条目：**不丢弃已合法的 `traceparent`**，安全剔除非法或超限条目（全非法时 `tracestate = None`）并发出 `TraceDiagnostic { field: TraceState, reason }`。
3. **安全降级与 `Action Log` 不变量**：
   - 非法 `traceparent` **绝不**返回 `ActionError` 或阻断业务 **Action**。
   - 入口校验失败时向 `ProtocolTelemetry` / `KernelTraceObserver` 发送结构化 `TraceDiagnostic`（含错误分类枚举，**不回显未受控原始头字符串**），并将请求上下文降级为无外部父上下文。
   - **硬不变量**：`AgentKernel::dispatch` 落盘的 `ActionLogEntry.trace`（及其 `traceparent`）**始终只包含合法规范 W3C 值或 `None`**；即使调用方绕过 **Protocol Adapter** 直接调用 `AgentKernel::dispatch`，内核仍执行纵深校验保证该不变量成立。

### 3. 核心零依赖类型与跨线程全链路父子传递机制

#### 3.1 第 2 层与第 3 层最小公开契约

在 `crates/core/src/agent/trace.rs` 与 `crates/kernel/src/trace.rs` 中仅引入零外部依赖的纯数据结构与钩子 Trait：

```rust
// crates/core/src/agent/trace.rs (Layer 2: ironside-core, 零新增依赖)
pub struct ParsedTraceParent {
    pub version: u8,
    pub trace_id: [u8; 16],
    pub parent_id: [u8; 8],
    pub trace_flags: u8,
}
pub struct TraceNormalizationOutcome {
    pub normalized: Option<TraceContext>,          // 仅含合法规范 W3C 值或 None
    pub parsed_parent: Option<ParsedTraceParent>,  // 供协议层与 OTel 桥接直接消费
    pub diagnostics: Vec<TraceContextError>,       // 非法 traceparent / tracestate 结构化告警
}

// crates/kernel/src/trace.rs (Layer 3: ironside-kernel, 零新增依赖)
pub struct KernelTraceSpanToken {
    pub effective_trace: Option<TraceContext>,     // 内核 Span 自身 W3C traceparent（Noop 返回 None）
    pub span_id: u64,                              // Observer 内部分配的不透明句柄
}
pub trait KernelTraceObserver: Send + Sync {
    fn on_invalid_trace(&self, diagnostic: &TraceDiagnostic) {}
    fn start_action_span(&self, ctx: &ActionStartContext<'_>) -> Option<KernelTraceSpanToken> { None }
    fn on_action_stage(&self, token: &KernelTraceSpanToken, stage: ActionStage, outcome: &ActionStageOutcome) {}
    fn finish_action_span(&self, token: KernelTraceSpanToken, ctx: &ActionFinishContext<'_>) {}
    fn start_approval_decide_span(&self, ctx: &ApprovalDecideStartContext<'_>) -> Option<KernelTraceSpanToken> { None }
    fn finish_approval_decide_span(&self, token: KernelTraceSpanToken, ctx: &ApprovalDecideFinishContext<'_>) {}
}
```

- `AgentKernel` 默认 `trace_observer: None`（零分配、零虚调用、零时钟访问）；通过 `AgentKernel::with_trace_observer(Arc<dyn KernelTraceObserver>)` 与 `set_trace_observer(...)` 按需挂载，完全不破坏 `KernelConfig: Debug + Clone + PartialEq + Eq` 派生契约。
- `ActionStartContext` 与 `ActionFinishContext` 仅暴露已脱敏的 `ParamsMetadata { kind, key_count, byte_len }` 与受控错误码，**从接口类型层面杜绝原始 `request.params` / `outcome.output` 泄漏至观测层**。

#### 3.2 跨 `KernelHandle` 线程边界的显式 W3C 传递链路

由于 `KernelHandle` 将 `AgentKernel` 运行在独立单写者后台线程（`ironside-agent-kernel`），线程局部 `opentelemetry::Context::current()` 无法跨越 `mpsc::channel`。阶段 2E 采用**显式 W3C `TraceContext` 逐跳传递**机制：

```text
外部调用方 (trace_id=T, span_id=S_ext)
  │  传入 traceparent = 00-T-S_ext-01 (+ tracestate)
  ▼
Protocol Adapter 入口 Span (MCP / CLI / HTTP)
  │  trace_id=T, parent_span_id=S_ext, span_id=S_adapter
  │  将 00-T-S_adapter-01 (+ tracestate) 注入 ActionRequest.trace
  ▼  (跨越 KernelHandle mpsc 线程边界，零 thread-local 耦合)
AgentKernel::dispatch → KernelTraceObserver::start_action_span
  │  提取 parent_trace (00-T-S_adapter-01) 创建 ironside.kernel.action Span
  │  trace_id=T, parent_span_id=S_adapter, span_id=S_kernel
  │  返回 KernelTraceSpanToken { effective_trace: Some(00-T-S_kernel-01), ... }
  ▼
ActionLogEntry.trace.traceparent = Some("00-T-S_kernel-01")
  (当未挂载 OTel 观察者时，默认保持规范化后的入参 traceparent，维持 100% 确定性无随机数)
```

- **异步 `Approval` 关联**：当 `dispatch` 返回 `PendingApproval` 时，`ApprovalRecord.request.trace` 自动保留上述 `effective_trace`（`00-T-S_kernel-01`）。后续人工/系统调用 `AgentKernel::decide_approval` 时，内核无需修改现有方法签名，即可将该 `request.trace` 传给 `KernelTraceObserver::start_approval_decide_span`，使 `ironside.kernel.approval.decide` Span 在同一 `trace_id = T` 下以 `S_kernel` 为父级（或在存在独立裁决者入口 Span 时以 OTel Span Link 关联），完整闭合异步审批追踪链路。

### 4. Ironside OpenTelemetry 语义约定表

#### 4.1 Span 定义与状态映射

| Span 名称 | `SpanKind` | 所属层 | 核心属性（均经脱敏） | `Status` 映射规则 |
|---|---|---|---|---|
| `ironside.kernel.action` | `Internal` | `kernel` | `ironside.app.id`, `ironside.app.version`, `ironside.action.name`, `ironside.action.risk`, `ironside.actor.kind`, `ironside.actor.id`, `ironside.actor.session_id`, `ironside.target.semantic_key`, `ironside.revision.expected`, `ironside.revision.before`, `ironside.revision.after`, `ironside.action.params.kind`, `ironside.action.params.key_count`, `ironside.action.params.byte_len`, `ironside.action.outcome`, `ironside.capability.effect`, `ironside.lease.conflict`, `ironside.approval.id`, `ironside.patch.op_count`, `error.type` | `Applied` → `Ok`；`PendingApproval` → `Unset`；任意 `ActionError` → `Error(error_code)` |
| `ironside.kernel.approval.decide` | `Internal` | `kernel` | `ironside.app.id`, `ironside.approval.id`, `ironside.action.name`, `ironside.approval.decision`, `ironside.approval.status`, `ironside.actor.kind`, `ironside.actor.id`, `ironside.revision.before`, `ironside.revision.after`, `error.type` | 裁决成功 → `Ok`；返回 `ActionError`（含 `ApprovalStale` / `PermissionDenied`）→ `Error(error_code)` |
| `ironside.protocol.mcp.tools.call` | `Server` | `protocol/mcp` | `ironside.protocol="mcp"`, `rpc.system="jsonrpc"`, `rpc.method="tools/call"`, `ironside.mcp.protocol_version`, `ironside.action.name`, `ironside.actor.kind`, `ironside.actor.id`, `ironside.schema.validation`, `ironside.action.outcome`, `rpc.jsonrpc.error_code`, `error.type` | 正常/挂起 → `Ok`/`Unset`；客户端 4xx 类业务拒绝 → `Unset` + `error.type`；`ERR_INTERNAL_ERROR` / `output_schema` 违规 → `Error` |
| `ironside.protocol.mcp.resources.read` | `Server` | `protocol/mcp` | `ironside.protocol="mcp"`, `rpc.system="jsonrpc"`, `rpc.method="resources/read"`, `ironside.mcp.resource_template`, `ironside.actor.kind`, `rpc.jsonrpc.error_code`, `error.type` | 成功 → `Ok`；非法参数/未找到 → `Unset` + `error.type`；内部错误 → `Error` |
| `ironside.protocol.mcp.resources.subscribe` | `Server` | `protocol/mcp` | `ironside.protocol="mcp"`, `rpc.system="jsonrpc"`, `rpc.method="resources/subscribe"\|"resources/unsubscribe"`, `ironside.mcp.resource_template`, `ironside.actor.kind`, `rpc.jsonrpc.error_code` | 成功 → `Ok`；非法参数 → `Unset`；内部错误 → `Error` |
| `ironside.protocol.cli.command` | `Server` | `protocol/cli` | `ironside.protocol="cli"`, `ironside.cli.command`, `ironside.cli.json_mode`, `ironside.cli.exit_code`, `ironside.actor.kind`, `ironside.actor.id`, `ironside.action.name`, `ironside.approval.id`, `error.type` | `EXIT_OK` → `Ok`；`EXIT_APPROVAL_PENDING` / 业务与契约拒绝 → `Unset` + `error.type`；`EXIT_INTERNAL` → `Error` |
| `{method} {http.route}`（对接阶段 2A） | `Server` | `protocol/http` | `ironside.protocol="http"`, `http.request.method`, `http.route`, `http.response.status_code`, `ironside.actor.kind`, `ironside.problem.type`, `error.type` | `2xx`/`3xx` → `Ok`/`Unset`；`4xx` → `Unset` + `error.type`；`5xx` → `Error` |

#### 4.2 `ironside.kernel.action` 6 步管线阶段 Span Events

严格对齐 `crates/kernel/src/kernel/dispatch.rs` 真实执行顺序，在 `ironside.kernel.action` 上记录轻量结构化 Span Events（避免为微秒级内存步骤创建 6 倍冗余子 Span）：

1. `ironside.stage.validate`：`ironside.stage.status`（`ok` / `rejected`），可选 `error.type`
2. `ironside.stage.capability`：`ironside.capability.effect`（`allow` / `require_approval` / `deny`），`ironside.stage.status`
3. `ironside.stage.concurrency`：`ironside.stage.status`（`ok` / `skipped` / `conflict`），可选 `ironside.revision.expected` / `ironside.revision.before`
4. `ironside.stage.edit_lease`：`ironside.lease.conflict`（bool），`ironside.stage.status`（`ok` / `rejected` / `escalated`）
5. `ironside.stage.approval_gate`：`ironside.stage.status`（`skipped` / `pending` / `whitelisted` / `rejected`），可选 `ironside.approval.id`
6. `ironside.stage.commit`：`ironside.revision.before`，`ironside.revision.after`，`ironside.patch.op_count`，`ironside.stage.status`

若入参包含非法 W3C 上下文，额外记录诊断事件 `ironside.trace.invalid_context`（属性仅含 `ironside.trace.field` 与 `ironside.trace.error` 枚举码）。

#### 4.3 核心轻量指标约定（严控低基数标签）

| 指标名称 | 乐器类型 | 单位 | 低基数属性集（严禁含 `actor.id` / `trace_id` / `approval.id` / `semantic_key`） |
|---|---|---|---|
| `ironside.kernel.actions.total` | `Counter<u64>` | `{action}` | `ironside.action.name`, `ironside.action.risk`, `ironside.actor.kind`, `ironside.action.outcome`, 可选 `error.type` |
| `ironside.kernel.approvals.total` | `Counter<u64>` | `{approval}` | `ironside.action.name`, `ironside.approval.event`（`created`/`approved`/`rejected`/`cancelled`/`expired`/`stale`）, `ironside.actor.kind` |
| `ironside.kernel.conflicts.total` | `Counter<u64>` | `{conflict}` | `ironside.action.name`, `ironside.conflict.kind`（`revision`/`edit_lease`/`edit_lease_escalated`/`approval_stale`）, `ironside.actor.kind` |
| `ironside.kernel.action.duration` | `Histogram<f64>` | `s` | `ironside.action.name`, `ironside.action.risk`, `ironside.action.outcome`（由 `OtelKernelTraceObserver` 外部测量，不向 `AgentKernel` 引入系统时钟） |
| `ironside.trace.invalid_context.total` | `Counter<u64>` | `{event}` | `ironside.protocol`（`kernel`/`mcp`/`cli`/`http`）, `ironside.trace.field`, `ironside.trace.error` |

#### 4.4 敏感参数脱敏策略（硬安全红线）

- **严禁记录原始载荷**：`ActionRequest.params` 与 `ActionOutcome.output` 的任何值或完整 JSON 序列化字符串**严禁**写入 Span 属性、Span 事件或指标标签；仅提取无敏感信息的形态摘要（`params.kind`、`params.key_count`、`params.byte_len`、`patch.op_count`）。
- **严禁泄露原始错误/诊断正文**：Span 的 `error.type` 与 `Status::Error` 描述仅使用受控枚举码（如 `invalid_params`、`permission_denied`、`revision_conflict`），不拼接可能包含用户输入的 `ActionError::InvalidParams { reason }` 或 `ApprovalDecision` 自由文本；`ironside.trace.invalid_context` 仅记录字段名与错误分类码，**严禁回显原始非法头字符串**。
- **URI / 路由低基数化**：MCP 资源观测在 `ironside.mcp.resource_template` 上记录规范模板（如 `ironside://semantic/node/{semantic_key}`、`ironside://semantic/catch-up/{last_revision}`），避免动态参数导致指标或属性基数爆炸。

### 5. 模块拆分规划与阶段 2A HTTP 网关对齐（单文件严格 ≤ 500 行）

```text
crates/core/src/agent/
├── trace.rs               # TraceContext 迁移至此 + ParsedTraceParent / ParsedTraceState / normalize() (~230 行)
└── trace_tests.rs         # W3C 边界用例与 proptest 性质测试 (~200 行)

crates/kernel/src/
├── trace.rs               # 零依赖 KernelTraceObserver Trait、NoopTraceObserver、ActionStage、TraceDiagnostic (~210 行)
├── trace_tests.rs         # 内核观测钩子、非法 traceparent 安全降级与 ActionLog 不变量单测 (~180 行)
└── kernel/
    ├── mod.rs             # 新增 trace_observer: Option<Arc<dyn KernelTraceObserver>> 及 builder/setter (~285 行)
    ├── dispatch.rs        # 集成规范化校验与 6 阶段钩子调用 (~425 行；若逼近上限则拆出 kernel/trace_hooks.rs)
    └── approval_ops.rs    # 集成 decide_approval 观测钩子与原请求 trace 关联 (~205 行)

crates/protocol/src/
├── telemetry.rs           # 零重依赖 ProtocolTelemetry Trait（MCP/CLI 共用，默认 Noop）(~140 行)
└── otel/                  # #[cfg(feature = "otel")]
    ├── mod.rs             # 公共重导出与 OtelTelemetryBundle（统一组装 + flush/shutdown 生命周期）(~150 行)
    ├── semconv.rs         # Span 名、事件名、指标名、属性键常量与安全脱敏摘要函数 (~180 行)
    ├── context.rs         # ParsedTraceParent / TraceContext ↔ opentelemetry::Context / SpanContext 双向桥接 (~140 行)
    ├── kernel.rs          # OtelKernelTraceObserver（Span + 6 阶段事件 + 4+1 核心指标）(~280 行)
    ├── protocol.rs        # OtelProtocolTelemetry（MCP + CLI 入口 Span 与子 traceparent 注入）(~220 行)
    ├── http_bridge.rs     # 阶段 2A HttpObservabilityHook 桥接契约与 OTel 适配器 (~140 行)
    ├── testing.rs         # 基于 InMemorySpanExporter / InMemoryMetricExporter 的离线测试 Seam 构造器 (~130 行)
    └── otlp.rs            # #[cfg(feature = "otel-otlp")] 纯 Rust OTLP/HTTP Protobuf 导出器封装 (~150 行)
```

#### 与阶段 2A（`protocol-http-gateway`）的协同契约

由于阶段 2A 当前同处于 `needs-triage` 状态，两个阶段需在以下三点保持单一真源对齐：
1. 阶段 2A `http/trace.rs` 直接复用本阶段 `ironside_core::agent::TraceContext::normalize()`，不再维护第二套 W3C 解析器；
2. 阶段 2A `HttpObservabilityHook::on_request_start` 建议返回轻量 `HttpRequestSpanToken`（含可选的入口 Span 子 `TraceContext`），使 `POST /v1/actions/{action}` 可将 HTTP 入口 Span 的 `traceparent` 注入 `ActionRequest.trace`，复用与 MCP/CLI 完全一致的 4 跳父子链路；
3. 本阶段先在 `crates/protocol/src/otel/http_bridge.rs` 落地零冲突的 HTTP 观测桥接契约与自测；待阶段 2A 合入后，仅需通过 `#[cfg(all(feature = "otel", feature = "http"))]` 为 `HttpObservabilityHook` 实现转发即可零修改接入。

### 6. SDK 生命周期、Resource 约定与可选 OTLP 导出

- **统一装配入口 `OtelTelemetryBundle`（`crates/protocol/src/otel/mod.rs`）**：
  - 统一管理 `SdkTracerProvider`、`SdkMeterProvider`、`Arc<OtelKernelTraceObserver>` 与 `Arc<OtelProtocolTelemetry>`，避免污染全局静态 `opentelemetry::global`（支持多测试并行隔离与多应用实例并存）。
  - **OTel Resource 最小约定**：默认注入 `service.name`（默认 `"ironside-protocol"`，可配置）、`service.version`（工作区版本）、`ironside.app.id` 与 `ironside.app.version`（取自 `KernelAppMetadata`）。
  - **优雅刷盘与停机**：提供 `force_flush()` 与 `shutdown()`（在 `Drop` 或显式退出前触发），确保批处理缓冲区内未发出的 Span 与指标不丢失。
- **可选 `otel-otlp` 导出配置（`crates/protocol/src/otel/otlp.rs`）**：
  - `OtlpExporterConfig`：支持配置 `endpoint`（默认 `http://127.0.0.1:4318`，按需读取或覆盖）、自定义请求头（脱敏打印，不落入 Span/Debug 明文）、`timeout`、`batch_max_queue_size`、`batch_scheduled_delay` 与 `metric_export_interval`。
  - 默认使用纯 Rust `opentelemetry-otlp` 的 `http-proto`（OTLP/HTTP Protobuf）+ `rustls`，零 `protoc`、零 OpenSSL C 依赖；在线生产导出启用 `BatchSpanProcessor` / `PeriodicReader`，离线测试 Seam 使用 `SimpleSpanProcessor` + `InMemorySpanExporter` 确保零竞态同步断言。

## 测试决策

- **什么构成好测试**：只断言外部可观察的分布式追踪与指标契约——包括 W3C `traceparent`/`tracestate` 合法与非法边界、导出的真实 OTel Span 树父子 `trace_id`/`parent_span_id` 连续性、`ActionLogEntry.trace.traceparent` 一致性、6 步管线 Span Events 与核心指标数值、敏感参数哨兵值零泄露，以及非法 `traceparent` 下的业务放行与结构化诊断告警；不断言 OTel SDK 内部私有结构。
- **100% 离线端到端测试 Seam（`crates/protocol/tests/otel_observability_e2e.rs`）**：
  - 基于 `opentelemetry_sdk` 内存导出器（锁定版本对应 `opentelemetry_sdk::testing::trace::InMemorySpanExporter` 及其指标导出器，搭配 `SimpleSpanProcessor` 保证同步确定性刷盘），通过 `OtelTelemetryBundle::in_memory(...)` 一键构造隔离测试夹具；
  - **Seam A（内存双工 MCP → `KernelHandle` → `Action Log`）**：复用既有 `McpServerAdapter::with_telemetry(...)` 与 `serve_stream` 内存双工流，发送携带真实 `traceparent`/`tracestate` 的 `tools/call`、`resources/read`、`resources/subscribe` JSON-RPC 报文，断言导出 Span 树满足 `external → ironside.protocol.mcp.tools.call → ironside.kernel.action` 父子关系与 `ActionLogEntry.trace.traceparent` 完全匹配；
  - **Seam B（Headless CLI → `KernelHandle` → `Action Log`）**：通过 `execute_cli_with_telemetry` 传入 `--traceparent` / `--tracestate` 执行 `observe`、`invoke`（含高风险挂起审批）、`approvals approve`、`log export`，验证 CLI 入口 Span、内核 Action Span、异步 Approval 裁决 Span 的 `trace_id` 关联与核心指标计数准确；
  - **Seam C（安全脱敏与非法降级回归）**：在 `params`/`output` 中注入哨兵敏感字符串（如 `SECRET_TOKEN_98765`），遍历全部导出 Span 的属性/事件/状态描述及全部导出指标标签，断言**零出现**；传入 `version=ff`、全零 `trace-id`、全零 `parent-id`、大写十六进制、畸形/超长 `tracestate`，断言业务 **Action** 正常提交、`ActionLogEntry.trace` 严格合法或为 `None`，且诊断事件与 `ironside.trace.invalid_context.total` 指标准确递增。

### 工程质量门禁与特性组合矩阵

每个 Issue 合入前均须执行以下全量门禁，并保证 `crates/*/src/**/*.rs` 所有生产源文件严格 **≤ 500 行**：

```bash
cargo fmt --all -- --check
cargo check -p ironside-core --no-default-features --locked
cargo check -p ironside-kernel --no-default-features --locked
cargo check -p ironside-protocol --no-default-features --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p ironside-protocol --all-targets --features otel --locked -- -D warnings
cargo clippy -p ironside-protocol --all-targets --features otel-otlp --locked -- -D warnings
# Linux / Windows 交叉检查（覆盖默认与 otel / otel-otlp 特性）
cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings
cargo clippy -p ironside-protocol --all-targets --features otel --locked --target x86_64-unknown-linux-gnu -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo clippy -p ironside-protocol --all-targets --features otel --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked
cargo test -p ironside-protocol --features otel --locked
cargo build -p ironside-ui --examples --locked
```

### Issue 拆分与依赖拓扑

| 序号 | Issue 文件 | 依赖 | 交付焦点 |
|---|---|---|---|
| 01 | `issues/01-core-w3c-trace-context-and-kernel-observer-hook.md` | 无 | 第 2 层 W3C 解析/校验与第 3 层零依赖 `KernelTraceObserver` 埋点 |
| 02 | `issues/02-protocol-otel-feature-semconv-and-kernel-exporter.md` | `01` | 第 4 层 `otel` 特性、语义约定、脱敏、`OtelKernelTraceObserver` 与内存导出 |
| 03 | `issues/03-mcp-and-headless-cli-otel-instrumentation.md` | `02` | `ProtocolTelemetry`、MCP / Headless CLI 埋点及 2A `HttpObservabilityHook` 契约 |
| 04 | `issues/04-optional-otlp-exporter-and-sdk-lifecycle.md` | `02` | 默认关闭的 `otel-otlp` 纯 Rust OTLP/HTTP 导出与 `OtelTelemetryBundle` 生命周期 |
| 05 | `issues/05-offline-inmemory-e2e-seam-and-quality-gates.md` | `03`, `04` | 内存双工 MCP + CLI 离线 E2E 回归 Seam 与全特性三目标门禁收口 |

## Out of Scope

- 部署或集成外部可观测性后端基础设施（Jaeger、Grafana Tempo、Prometheus、Datadog、OpenTelemetry Collector 编排配置）
- OpenTelemetry Logs Signal 导出或替代 `tracing` 日志框架（**Action Log** 仍是内核确定性审计与回放的唯一真源）
- gRPC/Tonic OTLP 传输（本阶段 `otel-otlp` 优先采用零 `protoc`/零 OpenSSL 的纯 Rust OTLP/HTTP Protobuf；gRPC 传输留作后续按需扩展）
- 动态尾部采样（Tail-based Sampling）与跨进程分布式 Baggage 传播（`baggage` 头）
- 桌面 GPU/Terminal 渲染帧耗时（RenderScene / Layout）的性能剖析 Span（归属渲染引擎独立性能追踪议题）

## 待用户确认的决策点

以下 5 项设计决策已在本文给出推荐方案，请维护者在进入实施（切换为 `ready-for-agent`）前确认：

1. **Cargo Feature 二级拆分（`otel` vs `otel-otlp`）**：推荐在 `ironside-protocol` 拆分为默认关闭的纯本地 `otel`（仅 `opentelemetry` + `opentelemetry_sdk`，零网络/零 `tokio`）与按需网络导出 `otel-otlp`（纯 Rust OTLP/HTTP Protobuf，不引入 `tonic`/OpenSSL），以最小化依赖并保障三目标 `clippy` 稳定性。是否确认？
2. **`traceparent` 十六进制大小写策略**：W3C Trace Context Level 1 规范要求严格小写十六进制（`[0-9a-f]`），推荐采用**严格小写校验**（拒绝大写 `A-F` 并安全降级），并同步作为阶段 2A HTTP 网关的唯一校验真源；还是倾向宽容接受大写并规范化为小写？
3. **`ActionLogEntry.trace.traceparent` 在启用 OTel 时的记录粒度**：推荐在挂载 `OtelKernelTraceObserver` 时写入内核 `ironside.kernel.action` Span 自身的 W3C `traceparent`（便于从审计日志一键精准跳转该次内核执行 Span），未挂载观察者时原样写入规范化后的入参 `traceparent`（保持零随机数确定性）。是否确认？
4. **Headless CLI 的 `--traceparent` / `--tracestate` 作用范围**：推荐将 `--traceparent` 与 `--tracestate` 提升为 `CliArgs` 的 `global = true` 可选参数（兼容既有 `invoke --traceparent` 用法，同时覆盖 `observe`/`approvals`/`log`），且核心 `execute_cli` 不隐式读取进程 `TRACEPARENT` 环境变量以保持测试纯净。是否确认？
5. **阶段 2A `HttpObservabilityHook` 签名协同**：确认在阶段 2A 进入实施前同步将 `HttpObservabilityHook::on_request_start` 调整为返回轻量 `HttpRequestSpanToken`（含可选子 `TraceContext`），并让 `http/trace.rs` 直接复用 `ironside_core::agent::TraceContext::normalize()`？
