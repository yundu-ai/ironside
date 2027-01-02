# 02: `ironside-protocol` Streamable HTTP `/mcp` 与无头 CLI `clig.dev` 补齐

**What to build:** 为 **Protocol Adapter** 补齐远程无状态 Streamable HTTP 传输与 `clig.dev` 无头 CLI 约定：远程或多客户端接入方可通过无状态 `POST /mcp` 发送 MCP `2026-07-28` 请求并利用 `MCP-Protocol-Version`、`Mcp-Method`、`Mcp-Name` 头部进行版本协商与网关路由，发现与列表类响应携带可缓存头；同时无头 CLI 新增 `doctor` 自检命令，全面尊重 `NO_COLOR` / `CLICOLOR` 与 TTY 检测，并在错误输出中给出可执行的修复建议。

**Blocked by:** 01 (`01-protocol-mcp-2026-07-28-core`)

**Status:** resolved

- [x] 在 HTTP 网关路由中提供无状态 `POST /mcp` 端点，返回标准 JSON-RPC 2.0 响应
- [x] 校验请求头 `MCP-Protocol-Version`（与 `_meta` 版本声明一致或由请求头补齐），不支持版本返回 `-32022` 及支持版本列表
- [x] 识别并校验可选路由头 `Mcp-Method` 与 `Mcp-Name`，使其与 JSON-RPC 载荷一致
- [x] 对 `server/discover`、`tools/list`、`resources/list` 响应附加可缓存的 `Cache-Control` 头部
- [x] 无头 CLI 新增 `doctor` 子命令，支持人类可读与 `--json`（受 Draft 2020-12 信封契约约束），无外部依赖下返回退出码 `0`
- [x] 无头 CLI 遵守 `NO_COLOR` / `CLICOLOR` 与 TTY 规则，`stdout` 仅输出数据、`stderr` 输出诊断，并在参数/契约/权限错误时给出清晰修复建议
- [x] 通过 HTTP 路由接缝与 `execute_cli` 接缝的契约测试，且满足单文件 ≤ 500 行与 `fmt`/`clippy` 门禁
