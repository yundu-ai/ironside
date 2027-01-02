# 01: `http` 特性隔离骨架、身份认证、W3C `traceparent`、RFC 9457 与观测钩子

**What to build:** 在第 4 层 `crates/protocol`（`ironside-protocol`）建立默认关闭的可选 `http` Cargo feature 及 `src/http/` 子模块骨架，补齐 `KernelHandle` 两个零重依赖只读转发方法（`approvals` 与 `evaluate_capability`），落地可插拔 `HttpActorAuthenticator` + 统一 Default-Deny `CapabilityPolicy` 鉴权守卫、W3C `traceparent`/`tracestate` 严格解析与安全降级中间件、预留给阶段 2E 的零重依赖 `HttpObservabilityHook` 接口、RFC 9457 `ProblemDetails` 统一错误映射，以及首个可运行端点 `GET /healthz` 和内存 `tower::ServiceExt::oneshot` Router 测试 Seam。

**Blocked by:** None

**Status:** done

- [x] 在根目录 `Cargo.toml` 与 `crates/protocol/Cargo.toml` 引入纯 Rust、无原生 TLS/C 依赖的 HTTP 依赖集（`axum 0.8`、最小特性 `tokio`、`tower`、`http`、`tokio-stream`、`futures-core`），在 `ironside-protocol` 定义默认关闭的可选 feature `http = ["schema", "ironside-kernel/async-handle", ...]`；确认 `ironside-core`、`ironside-kernel` 保持零网络/零异步运行时绑定，第 4 层各 crate 保持零横向依赖
- [x] 在 `crates/kernel/src/handle.rs` 补充 2 个零重依赖纯只读转发方法：`KernelHandle::approvals(&self) -> KernelFuture<Vec<ApprovalRecord>>` 与 `KernelHandle::evaluate_capability(&self, actor: Actor, action: String, risk: ActionRisk, target: Option<SemanticKey>) -> KernelFuture<CapabilityEffect>`（保持 `handle.rs` 严格 ≤ 500 行）
- [x] 按模块化规划在 `crates/protocol/src/http/` 拆分实现基础模块（每文件严格 ≤ 500 行）：
  - `config.rs`：`HttpGatewayConfig`（body 上限、SSE 缓冲/心跳/retry 配置、公开元端点开关、观测钩子注入、环回绑定安全约束）
  - `auth.rs`：`HttpActorAuthenticator` Trait、默认 `StaticTokenAuthenticator`（恒定时间 Bearer 令牌比对，空表默认全拒 `401` + `WWW-Authenticate: Bearer`）、可选显式开启的 `LoopbackHeaderAuthenticator` 及 Default-Deny `CapabilityPolicy` 守卫辅助函数
  - `trace.rs`：W3C `traceparent`（55 字符版本/全零校验与小写规范化）与 `tracestate` 解析中间件——合法值进入请求上下文并回传响应头 `traceparent`，非法值安全降级（丢弃、不阻断业务、不写入脏数据、不回传非法头并触发钩子告警）
  - `hooks.rs`：零重依赖 `HttpObservabilityHook` Trait（`on_request_start` / `on_request_complete` / `on_sse_lifecycle` / `on_invalid_traceparent`）与默认 `NoopObservabilityHook`
  - `problem.rs`：派生 `schemars::JsonSchema` 的 RFC 9457 `ProblemDetails`（`application/problem+json`）及 `ActionError` / `SchemaValidationError` / Axum Extractor 拒绝到稳定 `type` URN、`code` 与 HTTP 状态码（`400`/`401`/`403`/`404`/`405`/`409`/`412`/`413`/`415`/`422`/`500`）的完整映射
  - `dto.rs`：`HealthResponse` 等基础 DTO 及 RFC 9110 `ETag`（`"rev-<n>"`）/`If-None-Match`/`If-Match` 解析与格式化辅助函数
  - `mod.rs` 与 `handlers/mod.rs`：暴露 `build_router(KernelHandle, HttpGatewayConfig)`、`GET /healthz` 及 RFC 9457 `404`/`405` fallback
- [x] 编写单元测试（`crates/protocol/src/http/tests.rs`）与内存 `oneshot` 集成测试骨架（`crates/protocol/tests/http_gateway_contract.rs`）：验证 `GET /healthz`、缺失/错误 Bearer Token 返回 `401` RFC 9457、未授权 `Actor` 被 Default-Deny 守卫拦截返回 `403`、合法 `traceparent` 回传与非法 `traceparent` 安全降级、未知路径 `404` / 非法方法 `405` 均为规范 `application/problem+json`，以及 `HttpObservabilityHook` 回调正确触发
- [x] 质量门禁全部通过（含默认特性与 `--features http`）：
  - `cargo fmt --all -- --check`
  - `cargo check -p ironside-kernel --no-default-features` 与 `cargo check -p ironside-protocol --no-default-features`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo clippy -p ironside-protocol --all-targets --features http --locked -- -D warnings`
  - `cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings` 及 `-p ironside-protocol --all-targets --features http --locked --target x86_64-unknown-linux-gnu -- -D warnings`
  - `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` 及 `-p ironside-protocol --all-targets --features http --locked --target x86_64-pc-windows-msvc -- -D warnings`
  - `cargo test --workspace --locked` 与 `cargo test -p ironside-protocol --features http --locked`
  - `cargo build -p ironside-ui --examples --locked`
  - 扫描确认所有生产源文件严格 ≤ 500 行

## Comments
