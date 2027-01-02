# 01: `ironside-protocol` MCP `2026-07-28` 无状态核心与 `server/discover`

**What to build:** 将运行期 **Protocol Adapter** 的 MCP 服务端升级为默认 `2026-07-28` 无状态核心：现代 MCP 客户端无需先执行 `initialize` 握手即可直接发起带 `_meta` 协议版本声明的 `tools/list`、`tools/call`、`resources/list` 与 `resources/read` 请求，并可通过 `server/discover` 一次获取服务端支持版本、能力集、元信息与缓存策略；遇到不支持的协议版本时返回标准错误码 `-32022` 及支持列表；全部暴露工具附带 `annotations`、`outputSchema` 与 `structuredContent`；同时保留 `initialize` 路径以向后兼容既有 `2025-03-26` 客户端。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 主协议版本升级为 `2026-07-28`，支持版本列表同时包含 `2026-07-28` 与 `2025-03-26`
- [x] 未调用 `initialize` 的无状态客户端可直接调用 `tools/list`、`tools/call`、`resources/list`、`resources/templates/list`、`resources/read` 与 `ping`
- [x] 请求在 `params._meta` 中携带 `io.modelcontextprotocol/protocolVersion` 时按请求校验版本；传入不支持版本返回 JSON-RPC 错误码 `-32022` 及 `data.supportedVersions`
- [x] 新增 `server/discover` RPC，返回包含 `resultType`、`supportedVersions`、`capabilities`、`_meta` 服务端信息、`instructions`、`ttlMs` 与 `cacheScope` 的完整结果
- [x] 保留 `initialize` 方法，存量 `2025-03-26` 客户端握手与调用行为全部保持兼容
- [x] 所有工具声明包含 `annotations`（`readOnlyHint`、`destructiveHint`、`idempotentHint`、`openWorldHint`）与 `outputSchema`，工具调用响应同时提供文本内容与 `structuredContent`
- [x] 通过 `McpServerAdapter` 与流式传输接缝的集成测试覆盖上述所有场景，且满足单文件 ≤ 500 行与工作区 `fmt`/`clippy` 门禁
