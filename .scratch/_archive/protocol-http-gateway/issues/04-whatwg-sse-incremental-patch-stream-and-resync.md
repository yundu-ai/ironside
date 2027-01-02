# 04: WHATWG SSE 增量补丁流、`Last-Event-ID` 断线追赶与超窗 `resync`

**What to build:** 在 `crates/protocol/src/http/handlers/sse.rs` 与 `mod.rs` 实现符合 **WHATWG Server-Sent Events** 规范的 `GET /v1/events` 增量同步流与 `HttpServerHandle`（环回绑定、优雅关停封装）：通过单订阅 `tokio::sync::broadcast` 桥接内核变更、按「先订阅再 `catch_up_since` + 版本去重」保证零丢帧/零乱序推送标准 RFC 6902 `event: patch`、支持 `Last-Event-ID` 与 `?last_revision` 断线追赶、超窗或慢消费者降级发射 `event: resync`（带最新 `SemanticSummary`）、审批变更发射不污染 `Last-Event-ID` 的 `event: approval_update`、支持 `retry:` 字段与 `: keep-alive` 心跳，并基于**环回随机端口 `127.0.0.1:0` 真实 TCP/SSE Seam**完成端到端一致性回归。

**Blocked by:** `03: EditLease、Approval 治理端点与 NDJSON Action Log 导出`

**Status:** done

- [x] 在 `crates/protocol/src/http/mod.rs` 与 `handlers/sse.rs` 实现单订阅广播桥接与服务器生命周期封装（每文件严格 ≤ 500 行）：
  - 网关初始化时仅向 `KernelHandle::subscribe(...)` 注册**唯一一个**非阻塞回调，向有界 `tokio::sync::broadcast::Sender<KernelChangeEvent>` 扇出事件，确保绝不阻塞内核单写者线程；RAII 持有 `KernelSubscription` 直至网关释放
  - 提供 `HttpServerHandle`（支持 `serve_on_listener`、绑定随机端口 `127.0.0.1:0` 暴露 `local_addr()`、同步后台线程封装 `spawn_background` 与 `shutdown()` 优雅关停），确保挂起的 SSE 长连接在关停时能即时收尾而非死等
- [x] 在 `crates/protocol/src/http/handlers/sse.rs` 实现 `GET /v1/events`：
  - 接入 `semantic.subscribe`（`ActionRisk::Read`）Default-Deny 守卫；未授权直接返回 `403` RFC 9457（升级为 SSE 流之前拒绝）
  - 解析起始游标：`Last-Event-ID` 请求头优先于 `?last_revision=<u64>`（非法数值在建连前返回 `400 Bad Request` RFC 9457）
  - 严格执行无竞态流程：先 `tx.subscribe()`，再调用 `kernel.catch_up_since(last_rev).await`；窗口内逐条发射 `event: patch`（`id: <patch.to>`，`data: <RevisionPatch JSON>`），超窗或游标超前发射 `event: resync`（`id: <current_revision>`，`data: SseResyncEvent { reason, current_revision, summary }`），最新态发射 `event: connected`（`id: <revision>`，附 `retry: <ms>`）
  - 实时流阶段：对 `patch` 严格按 `patch.to > last_sent_rev` 去重并校验 `patch.from == last_sent_rev`（检测到间隙或 `RecvError::Lagged` 自动回退 `catch_up_since` 补发或发射 `event: resync`）；对 `patch == None` 的审批队列变动发射 `event: approval_update`（**不携带 `id:` 行**，保证客户端 `Last-Event-ID` 游标始终锚定最后应用成功的 `RevisionPatch`）；按配置间隔输出 `: keep-alive` 注释心跳；通过 `HttpObservabilityHook::on_sse_lifecycle` 汇报连接/重同步/滞后/断开事件
  - 响应头严格包含 `Content-Type: text/event-stream; charset=utf-8`、`Cache-Control: no-cache, no-transform`、`X-Accel-Buffering: no`
- [x] 新建 `crates/protocol/tests/http_gateway_sse_e2e.rs`（**Seam 2：环回随机端口 `127.0.0.1:0` 真实 TCP/SSE Seam**，零外网依赖）：
  - 连接真实 SSE 流，连续通过 HTTP 提交多个修改型 **Action**，逐条解析 `event: patch` 载荷并调用 `ironside_kernel::apply_rfc6902_patch` 应用到本地基线 **Semantic Tree**，断言每一步重建出的树与内核快照完全一致且每个 `RevisionPatch` 通过 Draft 2020-12 Schema 校验
  - 验证高风险动作挂起审批时收到 `event: approval_update`（不含 `id:` 行），不污染客户端记录的 `Last-Event-ID`
  - 断开 SSE 连接后继续提交若干 **Action**（保持在 `action_log_capacity` 窗口内），携带上次记录的 `Last-Event-ID` 重连（同时测试 `?last_revision` 回退路径），验证缺失的 RFC 6902 补丁按序完整补发且重建树与内核一致
  - 使用小容量 `action_log_capacity`（如 2）制造窗口溢出，携带旧 `Last-Event-ID` 重连，验证服务端发射 `event: resync`（携带最新 `current_revision` 与合法 `SemanticSummary`）且后续实时 `event: patch` 继续无缝衔接
  - 使用短心跳间隔（如 50ms）验证收到 `: keep-alive` 注释帧，以及调用 `HttpServerHandle::shutdown()` 后连接迅速优雅关闭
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
