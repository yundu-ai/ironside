# 02: 语义树观测与带 Schema 校验的 Action 调度端点

**What to build:** 在 `crates/protocol/src/http/handlers/{semantic,actions}.rs` 实现 HTTP 网关核心读写主干：覆盖 **Semantic Tree** 摘要（`GET /v1/semantic/summary`）、完整快照（`GET /v1/semantic/tree`）、按 **SemanticKey** / 角色 / 分页的局部子树查询（`GET /v1/semantic/nodes` 与 `GET /v1/semantic/nodes/{*key}`，含 RFC 9110 `ETag` 与 `If-None-Match` 304 协商），以及获授权 **Action** 目录（`GET /v1/actions`）和类型化 **Action** 提交（`POST /v1/actions/{action}`，含 JSON Schema Draft 2020-12 入参/出参校验、`expected_revision` 409 与 `If-Match` 412 乐观并发协商、高风险审批挂起返回 `202 Accepted` + `Location`、W3C `traceparent` 透传写入 **Action Log**）。

**Blocked by:** `01: http 特性隔离骨架、身份认证、W3C traceparent、RFC 9457 与观测钩子`

**Status:** done

- [x] 在 `crates/protocol/src/http/handlers/semantic.rs` 实现语义树观测端点（每文件严格 ≤ 500 行）：
  - `GET /v1/semantic/summary`：接入 `semantic.observe`（`ActionRisk::Read`）Default-Deny 守卫，支持 `?collapse_threshold=<usize>`，返回 `SemanticSummary` + `ETag: "rev-<n>"` + `X-Ironside-Revision`，命中 `If-None-Match` 返回 `304 Not Modified`
  - `GET /v1/semantic/tree`：接入 `semantic.observe`（`ActionRisk::Read`）守卫，返回 `SemanticTree` + `ETag` + `If-None-Match` 304 支持
  - `GET /v1/semantic/nodes` 与 `GET /v1/semantic/nodes/{*key}`：对路径通配 `{*key}` 执行百分号解码与 `SemanticKey::new(...)` 校验（非法键返回 `400 Bad Request` RFC 9457），支持 `?role=<snake_case>`（可重复）与 `?offset=<usize>&limit=<usize>`，携带 `target = Some(key)` 评估 `semantic.observe` 权限（支持 `target_prefix` 精细隔离），节点不存在映射为 `404 Not Found` RFC 9457
- [x] 在 `crates/protocol/src/http/handlers/actions.rs` 实现 Action 目录与调度端点：
  - `GET /v1/actions`：调用 `kernel.actions(Some(actor)).await`，自动过滤仅返回当前 `Actor` 获授权的 `ActionDescriptor` 列表（补齐 Draft 2020-12 `$schema` 声明）
  - `POST /v1/actions/{action}`：解析 `InvokeActionBody { params, target?, expected_revision? }`（强制 `application/json`，非 JSON 返回 `415`、畸形 JSON 返回 `400`），协同校验 `If-Match` 请求头与 Body `expected_revision`（两者矛盾返回 `400`；`If-Match` 不匹配映射为 `412 Precondition Failed`；Body `expected_revision` 冲突映射为 `409 Conflict`）
  - 提交前复用 `crate::schema::validate_action_input_params` 执行 Draft 2020-12 校验（失败返回 `422 Unprocessable Content` RFC 9457，含 `errors` 详情数组）；将解析后的合法 `TraceContext` 写入 `ActionRequest::with_trace(...)` 后调用 `kernel.dispatch(request).await`
  - 区分响应语义：`DispatchOutcome::Applied` 如有 `output_schema` 先校验出参再返回 `200 OK` + 新 `ETag`；`DispatchOutcome::PendingApproval(record)` 返回 **`202 Accepted`** + `Location: /v1/approvals/{id}` + 标准 `DispatchOutcome` JSON（严禁返回 Problem Details）；`ActionError` 全量精确映射为 RFC 9457 `application/problem+json`
- [x] 在 `crates/protocol/tests/http_gateway_contract.rs`（内存 `oneshot` Seam）补全端到端回归测试：
  - 验证摘要、`If-None-Match` 304、含 `/` 与 `:` 的 `SemanticKey` 子树查询、角色过滤与分页、`target_prefix` 权限边界
  - 验证 `GET /v1/actions` 仅暴露获授权动作；验证 `POST /v1/actions/{action}` 的 `200 OK`、`202 Accepted`（含 `Location`）、Schema 入参失败 `422`、越权 `403`、未知动作 `404`、`expected_revision` 冲突 `409`、`If-Match` 冲突 `412`、非 JSON `415`
  - 验证合法 W3C `traceparent` 真实落盘至 `handle.action_log().await` 且响应头回传，非法 `traceparent` 降级不污染 `Action Log`
- [x] 质量门禁全部通过（含默认特性与 `--features http`）：
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo clippy -p ironside-protocol --all-targets --features http --locked -- -D warnings`
  - `cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings` 及 `-p ironside-protocol --all-targets --features http --locked --target x86_64-unknown-linux-gnu -- -D warnings`
  - `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` 及 `-p ironside-protocol --all-targets --features http --locked --target x86_64-pc-windows-msvc -- -D warnings`
  - `cargo test --workspace --locked` 与 `cargo test -p ironside-protocol --features http --locked`
  - `cargo build -p ironside-ui --examples --locked`
  - 扫描确认所有生产源文件严格 ≤ 500 行

## Comments
