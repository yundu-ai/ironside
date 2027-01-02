[English](SKILL.md) | **简体中文**

# `is`（Ironside CLI）AI Agent 操作指南

`is` 是 Ironside 的人类与 AI Agent 优先 CLI。AI Agent 调用时**始终传入全局标志 `--json`**，以获得符合 JSON Schema Draft 2020-12 契约的机器可读 `stdout` 信封（所有诊断与错误提示均严格输出至 `stderr`）。

确定性退出码契约：`0` 成功、`1` 内部或传输错误、`2` 用法或 Schema 契约错误、`3` 权限拒绝（`Capability`）、`4` 乐观并发或租约冲突（`Revision`/`EditLease`）、`5` 等待人工审批（`Approval` 挂起）。

## 1. 验证安装与 Shell 别名冲突检查

```bash
command -v is
type -a is
```

- 若 `type -a is` 显示个人别名，请使用 `command is --version` 或绝对路径调用。
- 尚未安装时，在仓库根目录执行 `cargo install --path crates/cli --locked`。

## 2. 首条诊断命令（离线可用、无鉴权）

```bash
is --json doctor
is --json doctor --target esp32
```

可通过 `--discovery-dir <path>` 或 `IRONSIDE_DISCOVERY_DIR` 覆盖默认发现目录；硬件配置按 `CLI 参数 > IRONSIDE_HW_* 环境变量 > ~/.ironside/hardware.toml` 生效。

## 3. 发现与解析运行中的 Debug Mode 应用或硬件开发板

```bash
is --json apps list --prune
is --json apps resolve <pid-or-name>

# 硬件开发板与内置虚拟屏（sim-st7789 / sim-ssd1306）
is --json hardware list [--transport all|serial|tcp|sim] [--limit <n>]
is --json hardware resolve <id-or-port>
```

## 4. 安全只读路径（优先使用）

```bash
# 离线 JSON Schema Draft 2020-12 契约工具（22 个核心 Schema，含 DisplayTarget / HardwareInputEvent）
is --json schema list
is --json schema export <SchemaName> [--out <file>]
is --json schema validate <SchemaName> <file-or-stdin->

# 离线 Trace 与只读 Action Log 回放
is --json trace summary <file.ironside-trace>
is --json trace export <file.ironside-trace> --out <perfetto.json>
is --json trace replay <action-log.ndjson> [--revision <n>]

# 在线观测 Semantic Tree、列出授权 Action 与只读硬件握手测延迟
is --json observe [--pid <pid> | --endpoint <path>] [--key <semantic-key>] [--offset <n>] [--limit <n>] [--full]
is --json actions [--pid <pid> | --endpoint <path>]
is --json hardware inspect <device-id> [--baud <u32>]
```

## 5. 受控写路径（务必先 `--dry-run`）

```bash
is --json invoke <action> --params '<json>' [--target <semantic-key>] [--expected-revision <n>] --dry-run
is --json invoke <action> --params '<json>' [--target <semantic-key>] [--expected-revision <n>]

# 工程脚手架、7 面板 Web DevTools / QR 热更新循环、运行与打包
is --json new <dir> --template <minimal|desktop-agent|six-platform>
is dev --devtools [--devtools-port 7799] [--qr]
is run --target <desktop|ios|android|harmonyos|esp32>
is package --target <desktop|ios|android|harmonyos|esp32>

# 免烧录硬件实时预览与受控桥接写操作（详见 `ironside-hardware` 技能）
is --json dev --target esp32 --device <device-id> [--transport serial|tcp|sim] [--baud 921600] [--once]
is --json hardware init-bridge <dir> [--board esp32s3|esp32c3] [--display st7789-rgb565|ssd1306-mono1] --dry-run
is --json hardware flash-bridge <dir> --device <device-id> --dry-run
is --json hardware send-input <device-id> --kind <button|encoder|touch|gpio|sensor> --params '<json>' --dry-run
```

若返回退出码 `5`（`Approval` 挂起），不要盲目重试，向用户汇报审批单 ID 等待裁决。

## 6. 开发者 MCP `2026-07-28` 服务端（14 个 `ironside_*` 工具）

```bash
is mcp
is mcp --transport http --bind 127.0.0.1:7788
```

## 7. 原始逃生舱（`rpc` 与 `hardware frame`）

```bash
is --json rpc <method> [--params '<json>'] [--pid <pid> | --endpoint <path>]
is --json hardware frame <device-id> --op <ping|hello|info|raw> [--payload '<json>']
```

## 8. 禁做红线

- **未经用户明确确认，严禁执行破坏性 `invoke`、具有写入副作用的 `rpc` 或去掉 `--dry-run` 的真机 `hardware flash-bridge`**。
- 状态修改、桥接初始化、烧录或硬件输入注入前**必须先执行 `--dry-run`**，Action 调用须携带 `--expected-revision`。
- 程序解析必须使用 `--json`；`is mcp`（`stdio`）模式严禁向 `stdout` 写入额外输出。

## 9. 可直接复制运行的命令示例

```bash
# 示例 1：离线 ESP32 体检并导出 DisplayTarget Schema
is --json doctor --target esp32 && is --json schema export DisplayTarget --out /tmp/display-target.schema.json

# 示例 2：发现虚拟屏、单轮免烧录推帧并注入旋转编码器输入
is --json hardware list --transport sim
is --json dev --target esp32 --device sim-st7789 --once
is --json hardware send-input sim-st7789 --kind encoder --params '{"id":0,"delta":2}'

# 示例 3：安全预演 Action 与只读时间旅行回放
is --json invoke todo.add --params '{"title":"Review PR #42"}' --expected-revision 3 --dry-run
is --json trace replay ./session.action-log.ndjson --revision 3
```
