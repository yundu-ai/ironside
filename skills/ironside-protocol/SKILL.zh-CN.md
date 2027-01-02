[English](SKILL.md) | **简体中文**

# Ironside 协议与调试规范指南

Ironside 通过第 4 层的 `ironside-protocol`（外部规范 `Protocol Adapter`）与第 5 层的 `ironside-devtools`（可发布调试基础设施）向 AI Agent、IDE、CI 与 `Inspector` 暴露确定性、可审计的只读与受控交互协议。

## 核心能力概览

1. **MCP `2026-07-28` 无状态核心协议**：
   - 支持无状态 `server/discover` 与免握手直接调用 `tools/*` / `resources/*`。
   - 从 `params._meta["io.modelcontextprotocol/protocolVersion"]`（或 HTTP `MCP-Protocol-Version` 头）校验单请求版本；版本不匹配时返回标准 JSON-RPC 错误码 `-32022`（`ERR_UNSUPPORTED_PROTOCOL_VERSION`）及 `supportedVersions`。
   - 成功响应统一附带 `resultType: "complete"` 与 `_meta["io.modelcontextprotocol/serverInfo"]`。
   - 支持 `stdio`、Unix socket 与无状态 Streamable HTTP `/mcp`（校验 `MCP-Protocol-Version`、`Mcp-Method`、`Mcp-Name` 请求头，对发现与列表响应输出可缓存头），同时保留对 `2025-03-26` `initialize` 握手的向后兼容。
   - 开发者服务端 `is mcp` 统一暴露 14 个 `ironside_*` 工具（6 个离线只读 + 5 个在线附着/回放 + 3 个硬件开发板工具）。
2. **JSON Schema Draft 2020-12 契约校验**：
   - 22 个核心领域类型均导出离线确定性 Draft 2020-12 Schema（无远端 `$ref` 拉取，新增 `DisplayTarget`、`HardwareInputEvent`、`HardwareDeviceDescriptor`、`HardwareBridgeStatus`），支持元模式校验与线程局部编译缓存。
   - `Action` 的 `input_schema`/`output_schema`、`HardwareInputEvent` 注入与 `CustomNodeData` 负载在边界自动校验。
3. **Live Preview 与硬件 `BinaryV1` 二进制帧协议（ADR-0042 / ADR-0044）**：
   - 移动端采用 `PreviewEncoding::Json` 推送 `RenderScene`；硬件板端采用 `PreviewEncoding::BinaryV1`（COBS + IEEE Std 802.3-2022 / ISO/IEC 13239 CRC-32 + O(1) 像素 RLE + `FrameAck` 背压，并预留 `SceneBinaryV1` 能力位）贯通 POSIX/Win32 串口、Wi-Fi TCP 与虚拟硬件模拟器。
4. **Trace、时间旅行与本地发现**：
   - `.ironside-trace` NDJSON 记录各层 `Debug Event`，支持按层统计摘要及导出 Chrome / Perfetto Trace Event JSON。
   - `TimeTravelReplayer` 将 `Action Log` 前缀重放到全新无头 `AgentKernel` 副本，实现绝对只读的 `Revision` 时间旅行，绝不修改运行中应用、`EditLease` 或挂起的 `Approval`。
   - 本地 `DiscoveryRegistry` 通过 per-PID JSON 注册表自动通告 Unix Domain Socket 或 Windows 命名管道端点。

## 典型接入与排查顺序

1. **协议握手与版本排查**：先发 `server/discover`（或旧客户端发 `initialize`）确认 `supportedVersions` 与 `capabilities`；遇到 `-32022` 检查 `_meta["io.modelcontextprotocol/protocolVersion"]` 或 HTTP `MCP-Protocol-Version` 头（详见 [references/mcp-2026-07-28.md](references/mcp-2026-07-28.md)）。
2. **契约与状态排查**：先用离线 Schema 校验负载，再结合 `.ironside-trace` 摘要、Perfetto 导出或 `TimeTravelReplayer` 复现任意历史 `Revision`（详见 [references/schemas-and-debug.md](references/schemas-and-debug.md)）。
3. **命令行快速验证**：优先用 `is --json doctor`、`is --json rpc` 与 `is mcp` 端到端验证（详见 `ironside-cli` 技能）。

## 渐进披露参考资料

- [MCP `2026-07-28` 协议规范与 `is mcp` 14 个工具清单](references/mcp-2026-07-28.md)
- [JSON Schema Draft 2020-12（22 个核心 Schema）、BinaryV1 帧协议、Trace、时间旅行与本地发现](references/schemas-and-debug.md)
