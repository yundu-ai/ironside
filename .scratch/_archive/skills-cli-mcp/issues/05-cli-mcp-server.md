# 05: `is mcp` 统一开发者 MCP `2026-07-28` 服务端（`stdio` + Streamable HTTP）

**What to build:** 在 `is` 二进制中交付统一的开发者侧 MCP `2026-07-28` 服务端（`is mcp`），默认提供 `stdio` 传输（协议帧独占 `stdout`，日志严格走 `stderr`），并支持 `--transport http --bind <addr>` 无状态 Streamable HTTP 模式；向 AI 编程助手暴露命名一致（`ironside_*`）、支持 `json`/`markdown` 格式、分页与 `annotations` 的离线与在线附着工具集，并配套只读评估集验证代理可用性。

**Blocked by:** 04 (`04-cli-live-attach-and-rpc`)

**Status:** resolved

- [x] `is mcp` 默认以 `stdio` 启动，完整支持 MCP `2026-07-28` 无状态调用、`server/discover`、`-32022` 版本拒绝与 `2025-03-26` 向后兼容，且 `stdout` 零杂散日志
- [x] `is mcp --transport http --bind <addr>` 启动无状态 Streamable HTTP 端点，支持 `MCP-Protocol-Version`、`Mcp-Method`、`Mcp-Name` 与可缓存列表响应
- [x] 离线工具全部可用且标记 `readOnlyHint: true`：`ironside_doctor`、`ironside_list_schemas`、`ironside_get_schema`、`ironside_validate_schema`、`ironside_list_semantic_families`、`ironside_summarize_trace`
- [x] 在线附着工具全部可用并自动代理至发现的本地 Debug Mode 应用：`ironside_list_apps`、`ironside_observe_tree`、`ironside_list_actions`、`ironside_invoke_action`（标记 `destructiveHint: true`）、`ironside_replay_action_log`
- [x] 列表类与数据查询类工具统一支持 `response_format`（`json`/`markdown`）与分页元数据（`limit`/`offset`/`has_more`），所有工具返回均附带 `structuredContent`
- [x] 进程级端到端测试覆盖 `stdio` 与 Streamable HTTP 两种传输模式，并配套 10 个独立、可验证的只读 MCP 评估问答对（XML 格式）
