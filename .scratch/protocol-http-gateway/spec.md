# 阶段 2A：HTTP / OpenAPI / RFC 9457 / SSE 远端接入网关（HTTP Protocol Adapter）

**Status:** done

---

## 问题陈述

阶段 1 已完成 Sans-I/O 无头确定性 **Agent Kernel**（`ironside-kernel`）、统一 **Semantic Tree**、治理管线（**Actor** / **Action** / **Revision** / **EditLease** / **Capability** / **Approval** / **Action Log**）以及本地 **Protocol Adapter**（JSON-RPC 2.0 / MCP stdio 与 Unix Domain Socket、标准化 `--json` CLI）。然而，当 AI Agent、Web 控制台、自动化流水线或分布式协同服务需要跨网络边界访问无头或带界面的 Ironside 应用时，现有协议层存在五类核心缺口：

1. **缺少标准 HTTP/REST 远端接入通道**：现有 MCP 适配器仅支持本地 `stdio` 与 Unix Domain Socket，无法被远端 Agent 宿主、浏览器调试工具、CI/CD 脚本或跨语言 HTTP 客户端直接接入。
2. **缺少机器可读的 HTTP API 契约真源**：虽然 `ironside-protocol::schema` 已具备基于 `schemars` 1.2 的 JSON Schema Draft 2020-12 导出与 `jsonschema` 0.66 校验能力，但尚无符合 **OpenAPI 3.1** 的统一接口规范文档，外部客户端无法自动发现端点、鉴权规则、请求/响应 Schema 与错误形态。
3. **缺少统一的 HTTP 错误语义与异步审批状态表达**：内核 `ActionError`、`SchemaValidationError`、乐观并发冲突、**EditLease** 冲突与高风险 **Approval** 挂起尚未建立遵循 **RFC 9110** 与 **RFC 9457（Problem Details）** 的精确状态码和结构化错误体映射。
4. **缺少面向远端订阅者的实时增量同步流**：外部客户端目前只能轮询 `observe` 或 `catch_up_since`，尚无基于 **WHATWG SSE** 的 RFC 6902（JSON Patch）实时变更流与 `Last-Event-ID` 断线追赶/超窗重置机制。
5. **缺少远端接入的统一身份边界与全链路追踪透传**：HTTP 请求需要严格的可信 **Actor** 身份认证与默认拒绝（Default-Deny）**Capability** 鉴权边界，同时需安全解析并透传 W3C `traceparent` 到 **Action Log**，并为阶段 2E（OpenTelemetry 可观测性）预留非侵入式观测钩子。

## 解决方案

遵循 `ADR-0013` 与 `ADR-0014` 确立的五层单向依赖与「所有外部边界遵循对应领域权威规范（Contract-First）」红线，在阶段 2A 为第 4 层 `crates/protocol`（`ironside-protocol`）新增默认关闭的可选 Cargo feature `http`，落地完整的 HTTP/SSE **Protocol Adapter**，并在标杆应用 `crates/ui/examples/todo-agent.rs` 提供可选挂载模式：

1. **严格分层与特性隔离**：
   - 全部 HTTP 路由、鉴权、OpenAPI 3.1 文档装配、RFC 9457 错误映射与 WHATWG SSE 引擎均收敛在 `crates/protocol/src/http/` 内，受 `#[cfg(feature = "http")]` 门控（默认关闭，不污染 `default = ["schema", "mcp", "cli"]`）。
   - `ironside-core` 与 `ironside-kernel` 保持零网络、零 HTTP、零异步运行时绑定；仅在 `crates/kernel/src/handle.rs` 补充 2 个零重依赖的纯只读转发方法（`approvals()` 与 `evaluate_capability(...)`），确保 HTTP 网关直接复用内核单一真源且不破坏 Sans-I/O 架构。
   - 第 4 层各 crate（`platform` / `render-gpu` / `render-terminal` / `plugins` / `protocol`）维持严格零横向依赖。
2. **Contract-First 协议基线（RFC 9110 + OpenAPI 3.1.0 + RFC 9457 + WHATWG SSE）**：
   - **OpenAPI 3.1.0 单一真源**：直接基于现有 `schemars` 1.2（Draft 2020-12）从 `ironside-core` 契约类型与 HTTP DTO 导出并归并 `components.schemas`，避免引入平行 Schema 派生宏导致契约漂移，通过 `GET /openapi.json` 对外暴露。
   - **完整资源与治理端点**：覆盖健康检查（`GET /healthz`）、OpenAPI 规范（`GET /openapi.json`）、语义树摘要/全树/局部按 **SemanticKey** 与角色分页查询（含 RFC 9110 `ETag` / `If-None-Match` 协商）、获授权 **Action** 目录与带 Draft 2020-12 校验和 `expected_revision` / `If-Match` 协商的 **Action** 提交（严格区分 `200 OK` 即时生效与 `202 Accepted` 审批挂起）、**EditLease** 申请/续约/释放、**Approval** 查询与批准/拒绝/取消裁决、**Action Log** 标准 `application/x-ndjson` 导出以及基于 `Last-Event-ID` / `last_revision` 的 RFC 6902 SSE 增量补丁流。
   - **RFC 9457 统一错误体**：所有 `4xx`/`5xx` 错误统一返回 `application/problem+json`，携带稳定 URN `type`、机器可读 `code`、`traceparent` 与结构化扩展字段。
   - **安全认证、Default-Deny 鉴权与全链路追踪**：引入可插拔 `HttpActorAuthenticator`（默认 Bearer 令牌表，严禁默认盲信客户端自报 `Actor` 头），全部 `/v1/**` 端点统一接入内核 Default-Deny `CapabilityPolicy`；严格校验 W3C `traceparent`/`tracestate`（非法值安全降级并回传合法头），并预留轻量零重依赖的 `HttpObservabilityHook` 供阶段 2E 对接 OpenTelemetry。
3. **标杆应用同进程多端挂载（`todo-agent.rs`）**：
   - `crates/ui/Cargo.toml` 新增默认关闭的可选 feature `http = ["ironside-protocol/http"]`，且由 `ironside-protocol::http` 封装运行时生命周期（`HttpServerHandle`），避免 `ironside-ui` 直接依赖 `tokio` 或 `axum`。
   - `crates/ui/examples/todo-agent.rs` 新增 `--http <addr>` 模式，既支持单独无头运行，也支持与 `--terminal` 或 `--gpu` 同进程共享同一个 `KernelHandle`（远端 HTTP Agent 发起高风险操作时，本地终端或桌面窗口实时弹出原生审批面板）。

## User Stories

### 架构隔离与部署边界

1. 作为纯无头或本地 CLI/MCP 开发者，我希望 `ironside-protocol` 默认不编译任何 HTTP/网络/异步运行时依赖，以便在不需要远端网关的场景中保持极简依赖树与快速编译。
2. 作为服务端或桌面应用集成者，我希望仅通过启用 `ironside-protocol` 的 `http` 特性即可将任意 **KernelApp** 暴露为标准 HTTP/SSE 服务，而无需修改 **KernelApp** 业务代码或打破 `ironside-kernel` 的 Sans-I/O 约束。
3. 作为跨平台维护者，我希望 HTTP 网关依赖栈为纯 Rust 且不绑定平台特定 C/TLS 原生库，以便 macOS、Linux 与 Windows 三目标 `clippy` 交叉检查与离线 CI 回归稳定通过。

### 契约发现与语义观测

4. 作为外部 AI Agent 或 SDK 生成器开发者，我希望通过 `GET /openapi.json` 获取符合 OpenAPI 3.1.0 且内嵌 Draft 2020-12 Schema 的完整契约文档，以便零手写文档自动生成强类型客户端。
5. 作为远端 AI Agent，我希望通过 `GET /v1/semantic/summary` 与 `GET /v1/semantic/nodes/{*key}`（支持角色过滤、`offset`/`limit` 分页与 `If-None-Match` 条件请求）按需观测 **Semantic Tree**，以便以最小带宽获取精确语义上下文。
6. 作为运维探针或编排器，我希望通过 `GET /healthz` 获取最小存活状态与当前 **Revision**，以便完成就绪探活且不泄露应用敏感业务数据。

### 类型化 Action 执行、乐观并发与 RFC 9457 错误契约

7. 作为远端 AI Agent，我希望通过 `GET /v1/actions` 仅发现当前 **Actor** 依据 **Capability** 策略获授权的 **Action** 及其 Draft 2020-12 `input_schema`，并通过 `POST /v1/actions/{action}` 提交带 `expected_revision` 或 `If-Match` 的操作请求。
8. 作为客户端开发者，我希望当请求触发入参 Schema 校验失败、越权、未知动作/节点、乐观并发 `Revision` 冲突或 **EditLease** 冲突时，服务端统一返回符合 RFC 9457 的 `application/problem+json` 错误体和精确 HTTP 状态码，以便编写确定性的重试、降级与提示逻辑。
9. 作为远端 AI Agent，我希望当我发起的高风险 **Action** 触发原生 **Approval** 策略拦截时，收到明确的 `202 Accepted`（附带 `Location: /v1/approvals/{id}` 与标准 `DispatchOutcome::PendingApproval` 载荷）而非错误状态码，以便正确区分「审批等待中」与「请求失败」。

### 治理协同、审计导出与全链路追踪

10. 作为远端协同渲染面或工具，我希望通过 `PUT /v1/leases/{*key}` 与 `DELETE /v1/leases/{*key}` 申请、续约与释放软性 **EditLease**，以便在远端编辑时同样享有并发冲突保护。
11. 作为附着在 Web/移动端控制台的人类审批者，我希望通过 `GET /v1/approvals` 浏览挂起审批单，并通过 `POST /v1/approvals/{id}/approve`（或 `/reject`、`/cancel`）完成安全裁决，且系统严格阻断非人类/系统主体自批以及基于过期 **Revision** 的误执行。
12. 作为审计与回放工程师，我希望通过 `GET /v1/action-log` 导出标准 `application/x-ndjson` 格式的 **Action Log**，并在离线环境中直接喂入 `replay_action_log_ndjson` 还原等价状态。
13. 作为分布式系统观测者，我希望在 HTTP 请求中传入 W3C `traceparent` 头后，合法值被透传并持久化进内核 **Action Log** 且回传在响应头中，而畸形非法值被安全降级且不中断业务或不污染日志。

### WHATWG SSE 增量同步与多端标杆演示

14. 作为远端 AI Agent 或实时看板，我希望连接 `GET /v1/events` 持续接收 RFC 6902 增量补丁（`event: patch`）与审批队列变动通知（`event: approval_update`），并在网络断开重连时凭标准 `Last-Event-ID`（或 `?last_revision`）自动补发窗口内缺失补丁，或在超出窗口时收到明确的 `event: resync` 与最新摘要完成无缝重同步。
15. 作为协同演示体验者，我希望运行 `todo-agent --terminal --http 127.0.0.1:8080`（或 `--gpu --http` / 单独 `--http`），在终端或桌面 GPU 窗口与远端 HTTP/SSE 客户端之间共享同一个 `KernelHandle` 实时完成人机协同审批闭环。

## 实现决策

### 1. 依赖选型对比与 Cargo Feature 边界

#### 1.1 HTTP 服务器栈选型

| 候选方案 | 优点 | 缺点与取舍结论 |
|---|---|---|
| **`axum 0.8` + 最小特性 `tokio 1` + `tower 0.5` + `http 1` + `tokio-stream` / `futures-core`**（**推荐**） | 与 `KernelFuture`（标准 `std::future::Future`）零适配直接 `.await`；原生支持 `{*key}` 通配路径与 WHATWG SSE；通过 `tower::ServiceExt::oneshot` 天然提供零端口内存 Router 测试 Seam；纯 Rust 无平台 C 依赖，三目标交叉编译稳定。 | 引入异步生态依赖，但完全隔离在 `ironside-protocol` 可选 `http` feature 内（默认关闭），零污染 `core`/`kernel`/`engine` 与默认编译。 |
| `hyper 1` 手写路由与 SSE | 依赖极轻。 | 需手写路径匹配、Query/JSON Extractor、SSE 帧编码与中间件组合，样板代码多且易偏离 RFC 9110 细节，放弃。 |
| `actix-web` / `rocket` | 功能完备。 | 自带运行时模型或重 proc-macro，不支持标准 `tower::Service` 离线 `oneshot` Seam，放弃。 |

#### 1.2 OpenAPI 工具链与版本基线选型（单一真源分析）

现有工作区已锁定 `schemars = "1.2"`（原生生成 **JSON Schema Draft 2020-12**）与 `jsonschema = { version = "0.66", default-features = false }`（原生校验 Draft 2020-12）。`crates/core/src/agent/` 与 `crates/core/src/semantic/` 中全部核心契约类型均已通过 `#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]` 统一导出 Schema（含 `SemanticKey` 的自定义正则与 `#[serde(deny_unknown_fields)]`）。

| 候选方案 | 与 `schemars 1.2` Draft 2020-12 兼容性 | 架构影响与结论 |
|---|---|---|
| **基于 `schemars 1.2` 单一真源装配 OpenAPI 3.1.0 文档**（**推荐**） | **100% 原生一致**：OpenAPI 3.1.0 完整对齐 JSON Schema Draft 2020-12（`jsonSchemaDialect: "https://json-schema.org/draft/2020-12/schema"`）；直接从 `schemars::SchemaGenerator` 收集 `ironside-core` 与 HTTP DTO 的全部定义并统一重写 `$defs` 引用至 `#/components/schemas/<Name>`。 | 零侵入 `ironside-core`，无平行派生宏，无 Schema 漂移；测试中直接用现有 `jsonschema 0.66` + 内嵌离线 OpenAPI 3.1.0 JSON Schema 校验文档结构与真实响应实例。 |
| `utoipa 5`（`#[derive(ToSchema)]`） | 与 `schemars` 是两套独立体系，容易在 `#[serde(tag = ...)]`、`deny_unknown_fields`、`SemanticKey` 自定义模式上出现漂移。 | 要么迫使第 2 层 `ironside-core` 引入 `utoipa` 重依赖（破坏极简核心原则），要么在 `protocol` 重复维护全套 DTO 镜像（破坏单一真源），放弃。 |
| `aide` | 深度绑定历史 `schemars 0.8`（Draft 7），与当前工作区 `schemars 1.2` 存在版本分裂。 | 引入双版本 `schemars` 与隐式宏复杂性，放弃。 |
| 锁定 OpenAPI 3.2.1 | 3.2.x 新增 SSE `itemSchema` 等特性，但当前 Rust 生态与离线标准校验器尚不成熟。 | 阶段 2A **锁定 OpenAPI 3.1.0**（通过 `x-ironside-sse-events` 扩展或 `text/event-stream` 描述并引用 `components.schemas` 中的 `RevisionPatch` / `SseResyncPayload`），待生态稳定后平滑演进 3.2.1。 |

#### 1.3 Cargo Feature 与依赖边界设计

- `crates/protocol/Cargo.toml`：
  - 保持 `default = ["schema", "mcp", "cli"]` 不变。
  - 新增可选 feature：`http = ["schema", "ironside-kernel/async-handle", "dep:axum", "dep:http", "dep:tokio", "dep:tokio-stream", "dep:futures-core", "dep:tower"]`（测试中仅 `dev-dependencies` 启用 `tower/util`、`http-body-util` 等离线测试辅助工具，不引入外网客户端依赖；真实 TCP Seam 直接用 `tokio::net::TcpStream` 或轻量 `hyper-util`/`http` 本地环回解析，确保依赖最小化）。
- `crates/kernel/src/handle.rs`（最小只读转发补齐，保持 `ironside-kernel` 零网络/零重依赖）：
  - 新增 `KernelHandle::approvals(&self) -> KernelFuture<Vec<ApprovalRecord>>`（转发 `AgentKernel::approvals()`，支撑 `GET /v1/approvals?status=all` 与 `GET /v1/approvals/{id}`）；
  - 新增 `KernelHandle::evaluate_capability(&self, actor: Actor, action: String, risk: ActionRisk, target: Option<SemanticKey>) -> KernelFuture<CapabilityEffect>`（转发 `AgentKernel::policy().evaluate(...)`，使 HTTP 网关与内核共享同一套 Default-Deny 权限评估逻辑）。
- `crates/ui/Cargo.toml`：
  - 新增 `[features]`：`default = []`、`http = ["ironside-protocol/http"]`。`ironside-ui` 不直接依赖 `tokio` 或 `axum`。

### 2. `crates/protocol/src/http/` 子模块拆分规划（单文件严格 ≤ 500 行）

```text
crates/protocol/src/http/
├── mod.rs             # 公共重导出、build_router(KernelHandle, HttpGatewayConfig) 与 HttpServerHandle（封装后台 Tokio 线程与优雅关停）
├── config.rs          # HttpGatewayConfig（监听安全约束、body 大小上限、SSE 心跳/缓冲/retry 配置、公开元端点开关、观测钩子注入）
├── auth.rs            # HttpActorAuthenticator Trait、StaticTokenAuthenticator（恒定时间校验）、可选 LoopbackHeaderAuthenticator 与 Axum Extractor
├── trace.rs           # W3C traceparent / tracestate 严格解析与安全降级、响应头回传中间件
├── hooks.rs           # HttpObservabilityHook Trait、HttpRequestContext / HttpRequestOutcome / SseLifecycleEvent、NoopObservabilityHook（预留 2E 接入点）
├── problem.rs         # RFC 9457 ProblemDetails 结构（派生 JsonSchema）及 ActionError / SchemaValidationError / Rejection 精确转换
├── dto.rs             # HTTP 专属请求/响应 DTO（派生 Serialize/Deserialize/JsonSchema）、RFC 9110 ETag / If-Match / If-None-Match 解析工具
├── openapi.rs         # 基于 schemars 1.2 单一真源装配 OpenAPI 3.1.0 文档（components.schemas 归并 + 全端点与 ProblemDetails 定义）
├── handlers/
│   ├── mod.rs         # 路由表组装、统一中间件层（trace -> hooks -> auth）与 404/405 RFC 9457 fallback
│   ├── semantic.rs    # GET /healthz、/v1/semantic/summary、/v1/semantic/tree、/v1/semantic/nodes[/{*key}]
│   ├── actions.rs     # GET /v1/actions、POST /v1/actions/{action}（Draft 2020-12 入参/出参校验、If-Match/expected_revision、200 vs 202）
│   ├── governance.rs  # GET/PUT/DELETE /v1/leases[/{*key}]、GET/POST /v1/approvals*、GET /v1/action-log (application/x-ndjson)
│   └── sse.rs         # GET /v1/events（单订阅 broadcast 桥接、无竞态 catch-up + live 去重、resync、approval_update、心跳与优雅关停）
└── tests.rs           # 模块级轻量单测（traceparent 边界、ETag 解析、ProblemDetails 序列化等）
```

每个源文件目标行数控制在 120–350 行，严格满足生产代码 ≤ 500 行硬红线。

### 3. 完整 HTTP 路由表与 RFC 9110 语义契约

所有 `/v1/**` 路径中的 `{*key}` 在捕获后执行百分号解码（拒绝非法 UTF-8）并交由 `SemanticKey::new(...)` 严格校验（天然拒绝空段、首尾 `/`、`.`、`..` 与非法字符）。

| 方法与路径 | 功能说明 | 鉴权与能力要求 | 成功响应与关键 HTTP 头 |
|---|---|---|---|
| `GET /healthz` | 最小健康探针（`{ status, app_id, app_version, revision }`） | 默认公开（可配置收紧） | `200 OK`, `Cache-Control: no-store`, `ETag: "rev-<n>"` |
| `GET /openapi.json` | 导出 OpenAPI 3.1.0 JSON 文档（单一真源） | 默认公开（可配置收紧） | `200 OK`, `Content-Type: application/openapi+json; charset=utf-8`, `Cache-Control: no-cache` |
| `GET /v1/semantic/summary` | 获取 **Semantic Tree** 摘要（可选 `?collapse_threshold=<usize>`） | `Actor` + `semantic.observe` (`Read`) | `200 OK`, `ETag: "rev-<n>"`, `X-Ironside-Revision: <n>`；命中 `If-None-Match` → `304 Not Modified` |
| `GET /v1/semantic/tree` | 获取完整 **Semantic Tree** 快照 | `Actor` + `semantic.observe` (`Read`) | `200 OK`, `ETag: "rev-<n>"`, `X-Ironside-Revision: <n>`；命中 `If-None-Match` → `304 Not Modified` |
| `GET /v1/semantic/nodes` 与 `GET /v1/semantic/nodes/{*key}` | 按可选 `SemanticKey`、角色过滤（`?role=<snake_case>` 可重复）与分页（`?offset=0&limit=<usize>`）查询 `SemanticSubtree` | `Actor` + `semantic.observe` (`Read`, `target=Some(key)`) | `200 OK`, `ETag: "rev-<n>"`, `X-Ironside-Revision: <n>`；命中 `If-None-Match` → `304 Not Modified` |
| `GET /v1/actions` | 查询当前 `Actor` 获授权的 `ActionDescriptor` 目录 | `Actor`（按 `CapabilityPolicy::may_invoke_action` 自动过滤） | `200 OK`, `ETag: "rev-<n>"` |
| `POST /v1/actions/{action}` | 提交类型化 **Action**（Body：`{ params, target?, expected_revision? }`，可选 `If-Match: "rev-<n>"`） | `Actor` + 内核 `dispatch()` 完整 6 步管线 | 立即生效：`200 OK`（`DispatchOutcome::Applied`, `ETag: "rev-<new>"`）；触发审批：**`202 Accepted`**（`Location: /v1/approvals/{id}`, `DispatchOutcome::PendingApproval`） |
| `GET /v1/leases` | 列出当前全部活动 **EditLease** | `Actor` + `semantic.observe` (`Read`) | `200 OK`, `X-Ironside-Revision: <n>` |
| `PUT /v1/leases/{*key}` | 申请或续约软性 **EditLease**（Body：`{ ttl_ticks }`，同一持有者幂等续约） | `Actor` + `lease.manage` (`Write`, `target=Some(key)`) | `200 OK`（返回 `EditLease`） |
| `DELETE /v1/leases/{*key}` | 释放本人持有的 **EditLease** | `Actor` + `lease.manage` (`Write`, `target=Some(key)`) | `204 No Content`（若不存在本人持有的该租约 → `404 Not Found`） |
| `GET /v1/approvals` | 查询审批单列表（`?status=pending` 默认，支持 `all`/`approved`/`rejected`/`expired`/`cancelled`） | `Actor` + `approval.read` (`Read`) | `200 OK`, `X-Ironside-Revision: <n>` |
| `GET /v1/approvals/{id}` | 查询单条 **Approval** 详情（与 `202 Accepted` `Location` 头形成闭环） | `Actor` + `approval.read` (`Read`) | `200 OK`（返回 `ApprovalRecord`） |
| `POST /v1/approvals/{id}/approve` | 批准挂起审批单并执行（Body：`{ reason? }`） | `Actor`（内核强校验 `Human`/`System`） | `200 OK`（`ApprovalResolutionDto`, 新 `ETag: "rev-<new>"`） |
| `POST /v1/approvals/{id}/reject` | 拒绝挂起审批单（Body：`{ reason }`） | `Actor`（内核强校验 `Human`/`System`） | `200 OK`（`ApprovalResolutionDto`） |
| `POST /v1/approvals/{id}/cancel` | 取消挂起审批单（Body：`{ reason }`） | `Actor`（内核强校验原发起者 / `Human` / `System`） | `200 OK`（`ApprovalResolutionDto`） |
| `GET /v1/action-log` | 导出当前窗口的 **Action Log**（标准 NDJSON） | `Actor` + `action_log.export` (`Read`) | `200 OK`, `Content-Type: application/x-ndjson; charset=utf-8`, `X-Ironside-Revision: <n>` |
| `GET /v1/events` | WHATWG SSE 增量变更流（`Last-Event-ID` 优先，其次 `?last_revision=<u64>`） | `Actor` + `semantic.subscribe` (`Read`) | `200 OK`, `Content-Type: text/event-stream; charset=utf-8`, `Cache-Control: no-cache, no-transform`, `X-Accel-Buffering: no` |

#### 关于 `202 Accepted` vs `4xx`/`409` 语义边界

- **`202 Accepted`（成功响应，非错误）**：当 `POST /v1/actions/{action}` 经内核返回 `DispatchOutcome::PendingApproval(record)` 时，请求本身合法且已被内核受理挂起，必须返回 `202 Accepted`、`Content-Type: application/json`、`Location: /v1/approvals/{id}` 与 `DispatchOutcome::PendingApproval` 响应体，**严禁**返回 `4xx` 或 `application/problem+json`。
- **`403` / `404` / `409`（RFC 9457 错误响应）**：无头模式 `ImmediateReject` 拒绝审批请求属于权限拦截（`403 Forbidden`）；审批单不存在（`404 Not Found`）；审批单已终态（`ApprovalNotPending`）或因状态演进而过时作废（`ApprovalStale`）属于状态冲突（`409 Conflict`）。

### 4. RFC 9457 Problem Details 结构与精确映射表

所有错误响应统一使用 `Content-Type: application/problem+json`，顶层结构如下（派生 `schemars::JsonSchema` 并注册至 `components.schemas.ProblemDetails`）：

```json
{
  "type": "urn:ironside:problem:revision-conflict",
  "title": "Revision Conflict",
  "status": 409,
  "detail": "revision conflict: expected `rev:1`, current `rev:2`",
  "instance": "/v1/actions/todo.toggle",
  "code": "revision_conflict",
  "traceparent": "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
  "revision": 2,
  "errors": null,
  "details": { "code": "revision_conflict", "expected": 1, "current": 2 }
}
```

| 触发条件 / 内部错误 | HTTP 状态码 | `type` URN | `code` | 关键扩展字段 / 附加头 |
|---|---|---|---|---|
| 畸形 JSON / 非法 `SemanticKey` / 非法 query 参数 / 非法 `Last-Event-ID` / `If-Match` 与 `expected_revision` 矛盾 | `400 Bad Request` | `urn:ironside:problem:bad-request` | `bad_request` | `detail` |
| 缺失或无效认证凭证 | `401 Unauthorized` | `urn:ironside:problem:unauthorized` | `unauthorized` | 响应头 `WWW-Authenticate: Bearer` |
| `ActionError::PermissionDenied` / Default-Deny 能力守卫拒绝 / 非 `Human`/`System` 审批裁决 | `403 Forbidden` | `urn:ironside:problem:permission-denied` | `permission_denied` | `details`（含 `actor`, `action`, `reason`） |
| `ActionError::UnknownAction` / `TargetNotFound` / `ApprovalNotFound` / 未匹配路由 / 未持有待释放租约 | `404 Not Found` | `urn:ironside:problem:not-found` | `unknown_action` / `target_not_found` / `approval_not_found` / `not_found` | `details`（含 `action` / `target` / `id`） |
| 不支持的 HTTP 方法 | `405 Method Not Allowed` | `urn:ironside:problem:method-not-allowed` | `method_not_allowed` | 响应头 `Allow` |
| `ActionError::RevisionConflict`（由 Body `expected_revision` 触发） | `409 Conflict` | `urn:ironside:problem:revision-conflict` | `revision_conflict` | `details`（`expected`, `current`） |
| `ActionError::LeaseConflict`（动作或申请租约与活动租约冲突） | `409 Conflict` | `urn:ironside:problem:lease-conflict` | `lease_conflict` | `details`（`target`, `held_by`, `expires_at`） |
| `ActionError::ApprovalNotPending` / `ActionError::ApprovalStale` | `409 Conflict` | `urn:ironside:problem:approval-conflict` | `approval_not_pending` / `approval_stale` | `details`（`id`, `status` / `requested_at`, `current`） |
| `If-Match` 请求头与当前 `Revision` 不匹配 | `412 Precondition Failed` | `urn:ironside:problem:revision-conflict` | `precondition_failed` | `details`（`expected`, `current`） |
| 请求体超限 | `413 Content Too Large` | `urn:ironside:problem:payload-too-large` | `payload_too_large` | `detail` |
| 需 JSON 请求体但 `Content-Type` 非 `application/json` | `415 Unsupported Media Type` | `urn:ironside:problem:unsupported-media-type` | `unsupported_media_type` | `detail` |
| Draft 2020-12 `input_schema` 校验失败 / `ActionError::InvalidParams` | `422 Unprocessable Content` | `urn:ironside:problem:validation-failed` | `schema_validation_failed` / `invalid_params` | `errors: Vec<String>`（逐条校验错误） |
| `output_schema` 违反 / `ExecutionFailed` / `InvalidSemanticTree` / 内部异常 | `500 Internal Server Error` | `urn:ironside:problem:internal-error` | `internal_error` | `details` |

### 5. `Actor` 认证、统一 Default-Deny 鉴权、W3C `traceparent` 与 2E 钩子

1. **`Actor` 身份认证（`HttpActorAuthenticator`）**：
   - 定义 `pub trait HttpActorAuthenticator: Send + Sync + 'static { fn authenticate(&self, headers: &http::HeaderMap) -> Result<Actor, AuthError>; }`。
   - **默认实现 `StaticTokenAuthenticator`**：解析 `Authorization: Bearer <token>`，通过恒定时间字节比对将已登记令牌映射到不可由请求体篡改的 `Actor`（含 `kind`、`id` 与可选 `session_id`）。默认空表即全部返回 `401 Unauthorized`。
   - **可选受限模式 `LoopbackHeaderAuthenticator`**：仅用于本地受信任环回开发或特定测试场景（需显式开启且仅允许绑定环回地址），从 `X-Ironside-Actor-Kind` / `X-Ironside-Actor-Id` / `X-Ironside-Session-Id` 解析 `Actor`。默认关闭，杜绝远端请求伪造 `ActorKind::Human` 绕过审批边界。
2. **统一 Default-Deny `CapabilityPolicy` 守卫**：
   - `POST /v1/actions/{action}`、`GET /v1/actions` 与 `POST /v1/approvals/{id}/*` 直接由 `AgentKernel` 内置规则判定；
   - 非 Action 端点通过 `KernelHandle::evaluate_capability(...)` 复用同一份内核 `CapabilityPolicy`，采用保留系统能力名：
     - `semantic.observe`（`ActionRisk::Read`，子树查询携带 `target = Some(key)` 支持 `target_prefix` 精细隔离）
     - `semantic.subscribe`（`ActionRisk::Read`）
     - `lease.manage`（`ActionRisk::Write`，携带 `target = Some(key)`）
     - `approval.read`（`ActionRisk::Read`）
     - `action_log.export`（`ActionRisk::Read`）
   - `CapabilityPolicy::human_and_system_default()` 对 `Human`/`System` 自动放行，对 `Agent`/`Plugin` 严格默认拒绝，需显式配置规则方可观测、订阅或导出日志。
3. **W3C `traceparent` / `tracestate` 全链路透传与安全降级**：
   - 按 W3C Trace Context Level 1 严格校验 `traceparent`：`{2 hex version}-{32 hex trace-id}-{16 hex parent-id}-{2 hex flags}`（55 ASCII 字符，`version != "ff"`，`trace-id` 与 `parent-id` 均不得全为 `0`，规范化为小写十六进制）。
   - 合法 `traceparent`（及清理后的可选 `tracestate`，限制长度与可见 ASCII 字符）写入 `TraceContext` 并传入 `ActionRequest::with_trace(...)` 落盘至 `ActionLogEntry.trace`，同时原样回传到 HTTP 响应头 `traceparent` 与 RFC 9457 错误体中。
   - 非法 `traceparent` 触发安全降级：丢弃非法 `traceparent` 及关联 `tracestate`，通过 `HttpObservabilityHook::on_invalid_traceparent` 上报计数，**不中断业务请求、不写入脏数据到 `Action Log`、不回传非法响应头**。
4. **阶段 2E 观测钩子预留（`HttpObservabilityHook`）**：
   - 在 `http/hooks.rs` 定义零外部依赖的 `HttpObservabilityHook` Trait（默认 `NoopObservabilityHook`），暴露 `on_request_start`、`on_request_complete`、`on_sse_lifecycle`、`on_invalid_traceparent` 四个回调，传递路由模板、方法、**Actor** 类别、状态码、RFC 9457 `type`、耗时微秒与合法 `traceparent`。阶段 2E 可直接注入 OpenTelemetry Metrics/Tracing 实现而无需修改协议层源码。

### 6. WHATWG SSE 增量补丁流与无竞态追赶协议（`GET /v1/events`）

- **单订阅 broadcast 桥接**：网关构建时仅向 `KernelHandle::subscribe(...)` 注册一个非阻塞转发器，将 `KernelChangeEvent` 推入有界 `tokio::sync::broadcast::Sender`（默认容量 256，可配置），避免多 SSE 连接竞争内核订阅锁或阻塞内核单写者线程。
- **建连与无竞态追赶流程**：
  1. 先调用 `tx.subscribe()` 获取实时事件接收器 `rx`；
  2. 确定客户端游标：`Last-Event-ID` 头优先，其次 `?last_revision=<u64>`（非法数值在建连前返回 RFC 9457 `400 Bad Request`）；
  3. 若携带游标，调用 `kernel.catch_up_since(last_rev).await`：
     - `UpToDate { revision }` → 发射 `event: connected`（`id: <rev>`，`retry: <ms>`）；
     - `Patches { patches, to, .. }` → 按序逐条发射 `event: patch`（`id: <patch.to>`，`data: <RevisionPatch>`），记 `last_sent_rev = to`；
     - `ResyncRequired { current_revision, summary }` → 发射 `event: resync`（`id: <current_revision>`，`data: { reason, current_revision, summary }`），记 `last_sent_rev = current_revision`；
  4. 进入流式推送循环：
     - 收到含 `patch` 的 `KernelChangeEvent`：若 `patch.to <= last_sent_rev` 跳过（去重）；若 `patch.from == last_sent_rev` 发射 `event: patch`（`id: <patch.to>`）并推进 `last_sent_rev`；若出现版本间隙（或 `broadcast` 返回 `RecvError::Lagged`）自动回退调用 `catch_up_since(last_sent_rev)` 补齐或发射 `event: resync`；
     - 收到 `patch == None` 的事件（审批挂起/拒绝/过期导致 `pending_approvals` 变更）：发射 `event: approval_update`（**不带 `id:` 字段**，避免覆盖客户端最后应用成功的 RFC 6902 `Revision` 游标）；
     - 按配置间隔发送 SSE 注释心跳 `: keep-alive\n\n`；监听网关关停信号立即优雅结束流。

### 7. 标杆应用挂载（`crates/ui/examples/todo-agent.rs`）

- 在 `todo-agent.rs` 新增 `--http <addr>`（配合可选 `--http-token <token>` 或环境变量 `IRONSIDE_HTTP_TOKEN`），支持三种模式：
  1. **纯无头 HTTP 网关**：`todo-agent --http 127.0.0.1:8080`；
  2. **终端 + HTTP 同进程协同**：`todo-agent --terminal --http 127.0.0.1:8080`；
  3. **桌面 GPU + HTTP 同进程协同**：`todo-agent --gpu --http 127.0.0.1:8080`。
- 安全默认：若绑定非环回地址且未显式提供令牌，启动时明确报错拒绝；在环回地址且未提供 `--http-token` 时，自动生成演示令牌并打印到 `stderr`（明确区分人类审批令牌与 Agent 令牌，遵守 Default-Deny）。
- 未启用 `--features http` 而传入 `--http` 时，向 `stderr` 输出清晰编译提示并以非零码退出。

## 测试决策

- **什么构成好测试**：仅验证外部可观察 HTTP/SSE 协议行为与机器可读契约一致性——向真实 `Router` 或本地环回 TCP 端口发送标准 HTTP 请求与 SSE 连接，断言状态码、RFC 9110 头（`ETag`/`If-None-Match`/`If-Match`/`Location`/`Content-Type`）、OpenAPI 3.1.0 文档结构与真实响应 Draft 2020-12 Schema 实例校验、RFC 9457 错误体、W3C `traceparent` 审计落库、应用 RFC 6902 补丁后客户端重建的 **Semantic Tree** 与内核快照字节等价、以及跨 HTTP 与 Terminal 渲染面的人机审批闭环；不断言内部私有结构或 Tokio 任务调度细节。
- **两类离线测试 Seam（100% 无外网、无真实显示器、无 TTY）**：
  1. **Seam 1 — 内存 `tower::ServiceExt::oneshot` Router Seam（`crates/protocol/tests/http_gateway_contract.rs`）**：直接构造挂载了测试 **KernelApp** 的 `axum::Router`，零端口绑定、高速确定性覆盖全部端点、认证与 Default-Deny 权限矩阵、`traceparent` 合法与非法降级、`HttpObservabilityHook` 回调断言、ETag/If-None-Match/If-Match 协商、NDJSON 导出与离线重放，以及完整 **三层回归（第 1、2 层）**。
  2. **Seam 2 — 环回随机端口 `127.0.0.1:0` 真实 TCP/SSE 流 Seam（`crates/protocol/tests/http_gateway_sse_e2e.rs` 与 `crates/ui/tests/todo_http_gateway_e2e.rs`）**：在随机空闲环回端口启动真实 `HttpServerHandle`，验证 WHATWG SSE 分块流实时推送、客户端逐条应用 `event: patch` 重建 **Semantic Tree**、断线重连携带 `Last-Event-ID` 补发缺失补丁、推进写入超出 `action_log_capacity` 触发 `event: resync`、`event: approval_update` 与 `: keep-alive` 心跳帧、优雅关停，以及 `TodoKernelApp` 上「HTTP 远端 Agent 提交高风险删除（`202 Accepted`）→ 离线 Terminal `CellBuffer` 显示审批面板并批准 → HTTP SSE 收到 RFC 6902 补丁且两端 **Revision** 一致」的端到端闭环。
- **三层回归基线（严格对齐 `ADR-0014`）**：
  1. **契约结构与实例回归**：使用 `jsonschema 0.66`（Draft 2020-12，禁用远程 `$ref`）对 `GET /openapi.json` 输出执行离线 OpenAPI 3.1.0 结构与 `components.schemas` meta-schema 双重校验，并提取文档中的各响应 Schema 对全部端点的真实 HTTP JSON 响应体执行实例校验；
  2. **RFC 9457 与状态码精确映射回归**：系统覆盖畸形 JSON（`400`）、认证失败（`401`）、越权与非人类审批（`403`）、未知动作/节点/审批单（`404`）、方法不允许（`405`）、`expected_revision` / `EditLease` / 过时审批冲突（`409`）、`If-Match` 不匹配（`412`）、非 JSON 媒体类型（`415`）、Draft 2020-12 Schema 入参校验失败（`422`）以及审批挂起返回 `202 Accepted`（非 Problem Details）；
  3. **SSE 补丁一致性与断线恢复回归**：对收到的 `event: patch` 调用 `ironside_kernel::apply_rfc6902_patch` 逐步应用至初始 **Semantic Tree**，断言每一步与内核快照完全相等，并验证窗口内 `Last-Event-ID` 补发与超窗 `event: resync` 恢复一致性。

## Out of Scope

- 原生 TLS/HTTPS 终止、ACME 证书管理、mTLS 或完整 OAuth2/OIDC IdP 集成（建议由外围反向代理如 Caddy/Envoy/Nginx 终止 TLS，本阶段仅提供可插拔 `HttpActorAuthenticator` 接口与 Bearer Token 默认实现）
- 速率限制（Rate Limiting）、分布式会话共享、多实例水平扩展或持久化数据库后端（`EventStore`/`SnapshotStore` 磁盘引擎归属独立阶段）
- WebSocket 双向通道、gRPC 或 GraphQL 协议适配
- OpenTelemetry SDK 具体 exporter 与指标后端接入（本阶段仅预留零重依赖 `HttpObservabilityHook` 接口，具体接入归属阶段 2E）
- 浏览器前端管理控制台 UI 页面（`apps/web/` 官网与文档站内容更新另行同步，不在阶段 2A 协议实现范围内）
- OpenAPI 代码生成脚手架发布（如独立 TypeScript/Python SDK 仓库）

## 待用户确认的决策点

以下 6 项设计细节已在本文给出推荐方案，请维护者在进入实施（切换为 `ready-for-agent`）前确认：

1. **OpenAPI 版本基线锁定**：推荐阶段 2A 锁定 **OpenAPI 3.1.0**（与现有 `schemars 1.2` / `jsonschema 0.66` Draft 2020-12 100% 单一真源兼容且可离线校验），预留后续向 3.2.1（SSE `itemSchema`）平滑升级的空间。是否确认？
2. **非 Action 端点的统一 `CapabilityPolicy` 保留能力名**：推荐将语义观测、SSE 订阅、租约管理、审批只读与日志导出分别映射为 `semantic.observe`、`semantic.subscribe`、`lease.manage`、`approval.read`、`action_log.export`，统一走内核 Default-Deny `CapabilityPolicy`（`Human`/`System` 默认放行，外部 `Agent`/`Plugin` 默认拒绝需显式授权）。是否确认该命名约定？
3. **认证默认策略与公开元端点范围**：推荐默认采用 `StaticTokenAuthenticator`（`Authorization: Bearer`），禁止默认信任客户端自报 `Actor` 头；`GET /healthz` 与 `GET /openapi.json` 默认公开（可配置收紧）。是否确认？
4. **乐观并发冲突状态码区分**：推荐 Body 携带 `expected_revision` 冲突返回 `409 Conflict`，HTTP `If-Match` 头冲突严格按 RFC 9110 §13.1.1 返回 `412 Precondition Failed`（两者共享 `type: urn:ironside:problem:revision-conflict`）。是否确认区分 `409` / `412`，还是希望两者统一返回 `409`？
5. **`DELETE /v1/leases/{*key}` 无本人租约时的返回码**：推荐本人未持有该租约时返回 `404 Not Found`（避免向非持有者泄露或误删他人租约），释放成功返回 `204 No Content`。是否确认？
6. **`ironside-kernel` 最小只读转发扩展**：确认允许在 `crates/kernel/src/handle.rs` 补充 2 个零重依赖只读转发方法（`approvals()` 与 `evaluate_capability(...)`），在保持 Sans-I/O 与零网络依赖边界不变的前提下支撑全状态审批查询与单一权限真源？
