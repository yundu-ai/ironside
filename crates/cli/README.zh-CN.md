# ironside-cli（`is`）

[English](README.md) | **简体中文**

面向人类与 AI Agent 双主体的 [Ironside](https://github.com/yundu-ai/ironside) 统一纯 Rust CLI（二进制名 `is`）与 MCP `2026-07-28` 开发者服务端（ADR-0020）。

## 安装

```bash
cargo install --path crates/cli --locked
command -v is
```

> 提示：若个人 Shell 配置中存在同名 `is` 别名，可通过 `type -a is` 排查。

## 命令面（遵循 `clig.dev`）

- `is new <name> [--template minimal|desktop-agent|six-platform] [--dir <path>] [--json]` — 初始化纯原生 Ironside 项目脚手架
- `is doctor [--target <platform>] [--json]` — 离线自检工具链、协议版本、核心 Schema、本地发现目录及可选目标平台工具链诊断
- `is run [--target <platform>] [--device <id>] [--release] [--dry-run] [--json]` — 一键构建、签名、安装并运行原生 Ironside 应用
- `is dev [--target <platform>] [--device <id>] [--devtools | --debug] [--devtools-port <port>] [--qr] [--usb] [--host <ip>] [--port <port>] [--watch <dir>] [--state-file <path>] [--once] [--json]` — 启动原生开发循环，支持资源/Token/i18n 热重载、基于 Action-Log 的保状态增量重启、本地 7 面板 Web DevTools（`--devtools`）、局域网 `RenderScene` 预览中继与终端二维码（`--qr`）及嵌入式硬件预览（`--transport`/`--baud`/`--display`）
- `is hardware <subcommand> [--json]` — 发现、检查、初始化、烧录与交互调试嵌入式 MCU 硬件预览目标（ADR-0044）
- `is package [--target <platform>] [--dry-run] [--json]` — 通过 `ironside-xtask` 打包可分发原生产物并执行零 Web DOM 与零 Debug 残留审计
- `is apps list [--prune] [--json]` / `is apps resolve <query> [--json]` — 发现与解析运行中的 Debug Mode 应用
- `is observe [--pid <id> | --endpoint <path>] [--key <k>] [--offset N] [--limit N] [--full] [--json]` — 观测语义树
- `is actions [--pid <id> | --endpoint <path>] [--json]` — 列出已授权动作与 Draft 2020-12 参数契约
- `is invoke <action> [--params <json>] [--target <key>] [--expected-revision <n>] [--dry-run] [--json]` — 调用类型化动作
- `is schema list|export|validate [--json]` — 离线列出、导出与校验全部核心 JSON Schema Draft 2020-12 契约
- `is trace summary|export|replay [--json]` — `.ironside-trace` 汇总、Perfetto 导出与只读 Action Log 回放
- `is rpc <method> [--params <json>] [--pid <id> | --endpoint <path>] [--json]` — 原始 JSON-RPC 2.0 / MCP 逃生舱
- `is mcp [--transport stdio|http] [--bind 127.0.0.1:7788]` — 启动无状态 MCP `2026-07-28` 开发者服务端
- `is completions <bash|zsh|fish|powershell>` — 生成 Shell 自动补全脚本

## JSON 输出策略与退出码

传入 `--json` 时，`stdout` 仅输出单个符合 JSON Schema Draft 2020-12 的 `CliJsonEnvelope`（含 `ok`、`exit_code`、`command`、`data`/`error`），所有诊断日志与提示一律输出至 `stderr`。

| 退出码 | 含义 |
| --- | --- |
| `0` | 执行成功 |
| `1` | 内部错误或传输错误 |
| `2` | 参数用法错误或 JSON Schema 契约校验失败 |
| `3` | 被 `CapabilityPolicy` 拒绝 |
| `4` | 乐观并发版本号（`Revision`）或 `EditLease` 冲突 |
| `5` | 动作已进入挂起 `Approval` 审批队列 |

## 许可证

Apache License 2.0
