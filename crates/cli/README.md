# ironside-cli (`is`)

[English](README.md) | [简体中文](README.zh-CN.md)

Unified human- and AI-Agent-first CLI (`is`) and MCP `2026-07-28` developer server for [Ironside](https://github.com/yundu-ai/ironside) (ADR-0020).

## Install

```bash
cargo install --path crates/cli --locked
command -v is
```

> Note: Check `type -a is` if your shell defines a personal alias named `is`.

## Command Surface (`clig.dev`)

- `is new <name> [--template minimal|desktop-agent|six-platform] [--dir <path>] [--json]` — Scaffold a new pure-native Ironside project
- `is doctor [--target <platform>] [--json]` — Offline environment, protocol version, schema count, local discovery, and optional target-platform toolchain diagnostics
- `is run [--target <platform>] [--device <id>] [--release] [--dry-run] [--json]` — Build, sign, install, and run a native Ironside app in one command
- `is dev [--target <platform>] [--device <id>] [--devtools | --debug] [--devtools-port <port>] [--qr] [--usb] [--host <ip>] [--port <port>] [--watch <dir>] [--state-file <path>] [--once] [--json]` — Start the native dev loop with asset/token/i18n hot reload, Action-Log state-preserving incremental restart, optional localhost 7-panel Web DevTools (`--devtools`), LAN `RenderScene` preview relay + QR (`--qr`), and embedded hardware preview (`--transport`/`--baud`/`--display`)
- `is hardware <subcommand> [--json]` — Discover, inspect, initialize, flash, and interact with embedded MCU hardware preview targets (ADR-0044)
- `is package [--target <platform>] [--dry-run] [--json]` — Package a distributable native bundle via `ironside-xtask` with zero Web DOM & Debug audit
- `is apps list [--prune] [--json]` / `is apps resolve <query> [--json]` — Discover and resolve live Debug Mode apps
- `is observe [--pid <id> | --endpoint <path>] [--key <k>] [--offset N] [--limit N] [--full] [--json]` — Observe the Semantic Tree
- `is actions [--pid <id> | --endpoint <path>] [--json]` — List authorized Actions and Draft 2020-12 schemas
- `is invoke <action> [--params <json>] [--target <key>] [--expected-revision <n>] [--dry-run] [--json]` — Invoke typed Actions
- `is schema list|export|validate [--json]` — Offline JSON Schema Draft 2020-12 utilities
- `is trace summary|export|replay [--json]` — `.ironside-trace` summaries, Perfetto export, and read-only Action Log replay
- `is rpc <method> [--params <json>] [--pid <id> | --endpoint <path>] [--json]` — Raw JSON-RPC 2.0 escape hatch
- `is mcp [--transport stdio|http] [--bind 127.0.0.1:7788]` — Start the stateless MCP `2026-07-28` developer server
- `is completions <bash|zsh|fish|powershell>` — Generate shell completions

## JSON Policy & Exit Codes

Under `--json`, `stdout` emits a single JSON Schema Draft 2020-12 `CliJsonEnvelope` (`ok`, `exit_code`, `command`, `data`/`error`) while diagnostics and hints go to `stderr`.

| Exit Code | Meaning |
| --- | --- |
| `0` | Success |
| `1` | Internal or transport error |
| `2` | Usage or JSON Schema contract error |
| `3` | Permission denied (`CapabilityPolicy`) |
| `4` | Optimistic concurrency (`Revision` / `EditLease`) conflict |
| `5` | Action queued for `Approval` |

## License

Apache License 2.0
