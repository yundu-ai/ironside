# 07: MCP `2026-07-28` Streamable HTTP 会话持久化与非阻塞 Stdio 通知

**What to build:** 修复 `ironside-protocol` 中 MCP `2026-07-28` 传输层的两处核心失真：让 Streamable HTTP `/mcp` 使用带生命周期与容量上限的持久会话/共享适配器（不再每请求新建 `McpServerAdapter` 丢弃订阅并重复编译 Schema），补齐 `GET /mcp` SSE 推送流与 `DELETE /mcp` 会话回收；改造 Stdio 传输使 **Agent Kernel** 产生的资源变更通知在客户端静默等待时也能即时主动刷出，不被同步读行阻塞。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] HTTP 网关持有多请求复用的持久/会话化 MCP 适配器池（带会话 ID 头 `Mcp-Session-Id`、空闲 TTL 与上限保护），复用已编译的 JSON Schema 缓存与资源订阅集
- [x] 补齐 `GET /mcp`（输出标准 `text/event-stream` SSE 推送流发送资源更新通知）与 `DELETE /mcp`（显式注销会话并释放订阅）
- [x] `POST /mcp` 在无会话头时保持无状态直通能力（兼容 `server/discover` 等无状态调用），同时复用共享 Schema 缓存不再每请求重编
- [x] 改造 MCP Stdio 传输循环，使订阅者静默等待期间 **Agent Kernel** 触发的 `notifications/resources/updated` 能够异步/轮询及时刷出至 `stdout`
- [x] 通过真实本地 Axum `/mcp` 端到端测试与管道 Stdio 推送测试验证持久订阅、SSE 推送、会话回收与非阻塞通知，满足单文件 ≤ 500 行与 `clippy` 门禁
