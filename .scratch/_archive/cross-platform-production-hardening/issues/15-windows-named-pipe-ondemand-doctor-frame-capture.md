# 15: Windows Named Pipe 调试附着、按需 `TreeDoctor` 与受控帧截图 MCP 工具

**What to build:** 补齐 **Debug Mode** 与 **Inspector** 的跨平台对等性与性能卫生：在 `ironside-devtools` 与 `ironside-protocol` 实现真实的 Windows Named Pipe 本地附着服务端与客户端（兑现发现文件广播的 `\\.\pipe\ironside-<pid>`），并支持多请求/可复用连接会话；将每帧 `TreeDoctor` 与快照发布改为仅在 F12 叠层可见或存在活跃附着 **Inspector** 时按需执行；在只读 **Inspector** MCP 工具集中新增受控帧像素截图工具，供 AI Agent 结合语义树执行视觉验证。

**Blocked by:** 03 (`03-gpu-srgb-msaa-rounded-clip-path-fill`), 07 (`07-mcp-streamable-http-sessions-and-stdio-push`)

**Status:** resolved

- [x] 在 `ironside-protocol` 与 `ironside-devtools` 实现真实的 Windows Named Pipe 本地服务端与客户端，与 macOS/Linux Unix Socket 共用统一协议调度，并通过 `x86_64-pc-windows-msvc` 交叉 `clippy` 校验
- [x] 本地调试附着会话升级为支持长连接多请求复用（不再每条请求断开重连），兼容现有单次请求客户端
- [x] 桌面宿主在开启 `debug` feature 但 F12 叠层关闭且无活跃 **Inspector** 附着时，跳过每帧同步全树 `TreeDoctor` 与整树克隆快照，避免污染正常帧耗时
- [x] 在只读 **Inspector** MCP `2026-07-28` 工具集中新增受控帧截图工具（返回 Base64 PNG/RGBA 元数据与 `annotations.readOnlyHint = true`），不写入 **Action Log**、不推进 **Revision**
- [x] 通过 `debug_mode_e2e` 与 `devtools_e2e` 集成测试覆盖按需诊断、多请求附着与帧截图工具，满足单文件 ≤ 500 行与默认构建零残留校验
