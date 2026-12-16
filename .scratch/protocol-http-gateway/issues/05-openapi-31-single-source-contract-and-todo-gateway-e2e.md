# 05: OpenAPI 3.1.0 单一真源导出、三层契约总验收与 `todo-agent` 标杆挂载

**What to build:** 在 `crates/protocol/src/http/openapi.rs` 基于现有 `schemars` 1.2（Draft 2020-12）单一真源装配并暴露 `GET /openapi.json`（OpenAPI 3.1.0），在离线测试中完成全部三层回归总验收（OpenAPI 3.1.0 文档结构校验 + 全端点真实响应体 Draft 2020-12 实例校验 + RFC 9457 & SSE 一致性），并在 `crates/ui` 增加可选 `http` feature，为标杆 `crates/ui/examples/todo-agent.rs` 挂载 `--http <addr>` 模式（支持单独无头运行以及与 `--terminal` / `--gpu` 同进程共享同一个 `KernelHandle`），完成跨端协同端到端集成测试。

**Blocked by:** `04: WHATWG SSE 增量补丁流、Last-Event-ID 断线追赶与超窗 resync`

**Status:** done

- [x] 在 `crates/protocol/src/http/openapi.rs` 实现 OpenAPI 3.1.0 单一真源文档构建器与 `GET /openapi.json`（严格 ≤ 500 行）：
  - 声明 `"openapi": "3.1.0"` 与 `"jsonSchemaDialect": "https://json-schema.org/draft/2020-12/schema"`，动态注入 `KernelAppMetadata`（`title`、`version`）与 Bearer `securitySchemes`
  - 直接通过 `schemars` 1.2 `SchemaGenerator` 导出全部 `ironside-core` 契约类型（`SemanticTree`, `SemanticSummary`, `SemanticSubtree`, `ActionDescriptor`, `DispatchOutcome`, `ActionOutcome`, `ApprovalRecord`, `EditLease`, `RevisionPatch`, `CatchUpResponse`, `ActionError`, `ActionLogEntry` 等）与 HTTP DTO（`ProblemDetails`, `HealthResponse`, `InvokeActionBody`, `AcquireLeaseBody`, `ApprovalDecisionBody`, `ApprovalResolutionDto`, `SseResyncEvent`, `SseApprovalUpdateEvent` 等），统一收集并改写内部 `$defs` 引用至 `#/components/schemas/<Name>`，确保零平行 Schema 漂移
  - 完整声明所有 `/healthz`、`/openapi.json`、`/v1/semantic/*`、`/v1/actions*`、`/v1/leases*`、`/v1/approvals*`、`/v1/action-log`（`application/x-ndjson`）与 `/v1/events`（`text/event-stream` 及事件载荷 Schema 引用）路径、参数、条件头（`If-None-Match`/`If-Match`/`Last-Event-ID`/`traceparent`）、`200`/`202`/`204`/`304` 正常响应与 `4xx`/`5xx` RFC 9457 `ProblemDetails` 响应
- [x] 在 `crates/protocol/tests/http_gateway_contract.rs` 补全 **第 1 层离线 OpenAPI 3.1.0 结构与实例回归**：
  - 使用内嵌离线 OpenAPI 3.1.0 JSON Schema 夹具 + `jsonschema 0.66`（Draft 2020-12，禁用远程 `$ref`）校验 `GET /openapi.json` 完整文档合法性，并校验 `components.schemas` 中每一项均通过 Draft 2020-12 meta-schema 验证且无悬空 `$ref`
  - 从 `GET /openapi.json` 中按路径/状态码动态提取对应响应 Schema，对每个 HTTP 端点的真实响应 JSON（含 `200`、`202` 与全部 `4xx` RFC 9457 `ProblemDetails`）执行实例校验，确保代码实现与 OpenAPI 规范零漂移
- [x] 在 `crates/ui/Cargo.toml` 新增默认关闭的可选 feature `http = ["ironside-protocol/http"]`（`crates/ui` 不直接引入 `tokio` 或 `axum`），并更新 `crates/ui/examples/todo-agent.rs`（严格 ≤ 500 行）：
  - 新增 `--http <addr>`（可选 `--http-token <token>` 或 `IRONSIDE_HTTP_TOKEN`），支持三种运行组合：① 单独 `--http <addr>` 无头模式；② `--terminal --http <addr>` 同进程共享同一 `KernelHandle`；③ `--gpu --http <addr>` 同进程共享同一 `KernelHandle`
  - 保留原有 `--mcp-stdio`、`--terminal`、`--gpu` 与无头 CLI 参数 100% 向后兼容；未启用 `--features http` 而传入 `--http` 时打印明确错误至 `stderr` 并以非零退出码退出
  - 实施安全默认：非环回监听地址未配置令牌时拒绝启动；环回演示模式下为默认 Agent/Human 令牌显式配置清晰区分的 `CapabilityPolicy` 规则（遵守 Default-Deny）并将凭据打印至 `stderr`
- [x] 新建 `crates/ui/tests/todo_http_gateway_e2e.rs`（`#[cfg(feature = "http")]`，离线环回端到端集成测试）：
  - 将同一 `TodoKernelApp` 的 `KernelHandle` 同时附着于离线 `TerminalApp`（`CellBuffer` Seam）与环回随机端口 `127.0.0.1:0` 的 `HttpServerHandle`
  - 演练完整跨端人机协同闭环：HTTP 远端 Agent 通过 Bearer 令牌拉取 `/openapi.json` 与 `/v1/semantic/summary` → 建立 `/v1/events` SSE 订阅 → 人类在终端聚焦输入框自动持有 `EditLease` 拦截 HTTP 冲突写入（`409 Conflict`）→ 终端释放焦点后 HTTP Agent 提交 `todo.add`（`200 OK` + 携带 `traceparent`）→ HTTP Agent 发起高风险 `todo.delete` 收到 **`202 Accepted`** + `Location` → 终端 `CellBuffer` 实时被唤醒并呈现「待人工审批」面板 → 人类在终端批准执行 → HTTP SSE 实时收到 RFC 6902 `event: patch`、重建树与终端画面和内核 `Revision` 完全一致 → `GET /v1/action-log` 导出 NDJSON 验证 `traceparent` 与离线 `replay_action_log_ndjson` 等价性
- [x] 全量发布级质量门禁全部通过（默认特性 + `--features http`）：
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo clippy -p ironside-protocol --all-targets --features http --locked -- -D warnings`
  - `cargo clippy -p ironside-ui --all-targets --features http --locked -- -D warnings`
  - `cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings`（及 `ironside-protocol`/`ironside-ui` `--features http` 变体）
  - `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`（及 `ironside-protocol`/`ironside-ui` `--features http` 变体）
  - `cargo test --workspace --locked`、`cargo test -p ironside-protocol --features http --locked`、`cargo test -p ironside-ui --features http --locked`
  - `cargo build -p ironside-ui --examples --locked` 与 `cargo build -p ironside-ui --features http --examples --locked`
  - 扫描确认所有生产源文件严格 ≤ 500 行，且 `.scratch/protocol-http-gateway/` 之外无多余未请求文件改动

## Comments
