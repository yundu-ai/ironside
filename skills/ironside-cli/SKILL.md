---
name: ironside-cli
description: Use when running the unified Ironside CLI (`is` / `ironside-cli`) to diagnose local or embedded ESP32 toolchains, list/export/validate the 22 JSON Schema Draft 2020-12 contracts, inspect `.ironside-trace` or Action Logs, discover and attach to live Debug Mode apps, run zero-reflash hardware live preview (`is hardware`, `is dev --target esp32`), invoke typed Actions, call raw JSON-RPC/BinaryV1 escape hatches, or start the MCP `2026-07-28` developer server (14 `ironside_*` tools).
license: Apache-2.0
compatibility: Requires the `is` binary on PATH (`cargo install --path crates/cli --locked`). Offline & simulated hardware commands require no network or auth; live commands attach to local Debug Mode IPC or hardware serial/TCP endpoints.
metadata:
  author: yundu-ai
  version: "0.8.1"
  spec: "https://agentskills.io/specification"
---

**English** | [简体中文](SKILL.zh-CN.md)

# `is` (Ironside CLI) Companion Skill

`is` is Ironside's human- and AI-Agent-first CLI. When invoking from an AI Agent, **always pass `--json`** to receive a machine-readable JSON Schema Draft 2020-12 envelope on `stdout` (diagnostics and actionable hints always go to `stderr`).

Deterministic exit codes: `0` OK, `1` internal/transport error, `2` usage or JSON Schema contract error, `3` permission denied (`Capability`), `4` optimistic concurrency or lease conflict (`Revision`/`EditLease`), `5` queued for `Approval`.

## 1. Verify Installation and Check Shell Aliases

Before running any command, confirm `is` is on `PATH` and not shadowed by a personal shell alias:

```bash
command -v is
type -a is
```

- If `type -a is` reports an alias, invoke `command is --version` or the absolute binary path.
- If not installed yet, install from the Ironside repo root with `cargo install --path crates/cli --locked`.

## 2. Run `doctor` First (Offline-Safe, No Auth)

Always start with `doctor` to inspect versions, MCP `2026-07-28` support, core schema count (22), local discovery directory, or ESP32/embedded hardware readiness:

```bash
is --json doctor
is --json doctor --target esp32
```

Override the discovery directory via `--discovery-dir <path>` or `IRONSIDE_DISCOVERY_DIR`. Hardware settings follow `CLI flags > IRONSIDE_HW_* env > ~/.ironside/hardware.toml`.

## 3. Discover and Resolve Live Apps or Embedded Hardware Targets

Before attaching to a running app or hardware bridge, list active targets and resolve a stable ID/endpoint:

```bash
# Local Debug Mode applications
is --json apps list --prune
is --json apps resolve <pid-or-name>

# Embedded MCU hardware boards & built-in virtual displays (`sim-st7789`, `sim-ssd1306`)
is --json hardware list [--transport all|serial|tcp|sim] [--limit <n>]
is --json hardware resolve <id-or-port>
```

## 4. Safe Read-Only Commands (Prefer First)

None of the commands below mutate state, advance `Revision`, or touch MCU Flash:

```bash
# Offline JSON Schema Draft 2020-12 utilities (22 core schemas incl. DisplayTarget / HardwareInputEvent)
is --json schema list
is --json schema export <SchemaName> [--out <file>]
is --json schema validate <SchemaName> <file-or-stdin->

# Offline trace & read-only Action Log replay
is --json trace summary <file.ironside-trace>
is --json trace export <file.ironside-trace> --out <perfetto.json>
is --json trace replay <action-log.ndjson> [--revision <n>]

# Live observation, authorized action discovery & read-only hardware bridge probe
is --json observe [--pid <pid> | --endpoint <path>] [--key <semantic-key>] [--offset <n>] [--limit <n>] [--full]
is --json actions [--pid <pid> | --endpoint <path>]
is --json hardware inspect <device-id> [--baud <u32>]
```

## 5. Controlled Write Paths (`--dry-run` First)

Before invoking a mutating `Action`, inspect its schema via `is --json actions` and current `Revision` via `is --json observe`:

```bash
# 1) Dry-run parameter schema check (zero state mutation)
is --json invoke <action> --params '<json>' [--target <semantic-key>] [--expected-revision <n>] --dry-run

# 2) Execute with optimistic concurrency guard
is --json invoke <action> --params '<json>' [--target <semantic-key>] [--expected-revision <n>]

# 3) Project scaffolding, live DevTools/QR dev loop, run & packaging
is --json new <dir> --template <minimal|desktop-agent|six-platform>
is dev --devtools [--devtools-port 7799] [--qr]
is run --target <desktop|ios|android|harmonyos|esp32>
is package --target <desktop|ios|android|harmonyos|esp32>

# 4) Zero-reflash hardware live preview & controlled bridge commands (see `ironside-hardware`)
is --json dev --target esp32 --device <device-id> [--transport serial|tcp|sim] [--baud 921600] [--once]
is --json hardware init-bridge <dir> [--board esp32s3|esp32c3] [--display st7789-rgb565|ssd1306-mono1] --dry-run
is --json hardware flash-bridge <dir> --device <device-id> --dry-run
is --json hardware send-input <device-id> --kind <button|encoder|touch|gpio|sensor> --params '<json>' --dry-run
```

If exit code `5` (`Approval` pending) is returned, stop and report the pending approval ID to the user instead of retrying blindly.

## 6. Developer MCP `2026-07-28` Server

Expose Ironside's 14 `ironside_*` tools (6 offline + 5 live-attach/replay + 3 hardware) to MCP clients:

```bash
# Default stdio transport (JSON-RPC frames only on stdout; logs on stderr)
is mcp

# Stateless Streamable HTTP endpoint (/mcp)
is mcp --transport http --bind 127.0.0.1:7788
```

## 7. Raw Escape Hatches (`rpc` and `hardware frame`)

Send raw JSON-RPC 2.0 / MCP calls or low-level `BinaryV1` hardware frames while keeping the unified `--json` envelope:

```bash
is --json rpc <method> [--params '<json>'] [--pid <pid> | --endpoint <path>]
is --json hardware frame <device-id> --op <ping|hello|info|raw> [--payload '<json>']
```

## 8. Safety Rules (Do Not Violate)

- **Never run destructive `invoke` calls** (e.g. `ActionRisk::Destructive`), **state-mutating `rpc` calls**, or **physical `hardware flash-bridge` without `--dry-run`** without explicit user confirmation.
- Always run `--dry-run` before mutating `invoke`, `init-bridge`, `flash-bridge`, or `send-input` calls and pass `--expected-revision` for Actions.
- Always use `--json` for machine parsing; never scrape human-formatted output.
- Never redirect extra text onto `stdout` while running `is mcp` in `stdio` mode.

## 9. Copy-Pasteable Examples

### Example 1: Offline doctor + export `DisplayTarget` / `SemanticTree` schemas

```bash
is --json doctor --target esp32 && is --json schema export DisplayTarget --out /tmp/display-target.schema.json
```

### Example 2: Discover hardware targets, run single-cycle zero-reflash preview, and inject encoder input

```bash
is --json hardware list --transport sim
is --json dev --target esp32 --device sim-st7789 --once
is --json hardware send-input sim-st7789 --kind encoder --params '{"id":0,"delta":2}'
```

### Example 3: Prune stale apps, dry-run an action, and replay an Action Log read-only

```bash
is --json apps list --prune
is --json invoke todo.add --params '{"title":"Review PR #42"}' --expected-revision 3 --dry-run
is --json trace replay ./session.action-log.ndjson --revision 3
```
