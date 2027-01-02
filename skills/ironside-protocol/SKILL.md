---
name: ironside-protocol
description: Use when integrating with or debugging Ironside's external protocol layer (`ironside-protocol`, `ironside-devtools`, `ironside-render-embedded` wire frames, and `is mcp`). Covers stateless MCP `2026-07-28`, `server/discover`, Streamable HTTP `/mcp`, all 14 `ironside_*` developer tools (incl. hardware discovery/inspect/input), offline validation of 22 JSON Schema Draft 2020-12 contracts, `PreviewEncoding::BinaryV1` (COBS + IEEE Std 802.3-2022 CRC-32 + RLE + `FrameAck`), `.ironside-trace` / Perfetto export, read-only `Revision` time-travel replay, and local discovery.
license: Apache-2.0
compatibility: Applies to `ironside-protocol`, `ironside-devtools`, and `ironside-cli` 0.7.0+; supports MCP `2026-07-28` with `2025-03-26` fallback and offline JSON Schema Draft 2020-12 validation.
metadata:
  author: yundu-ai
  version: "0.8.1"
  spec: "https://agentskills.io/specification"
---

**English** | [简体中文](SKILL.zh-CN.md)

# Ironside Protocol & Debugging Guide

Ironside exposes deterministic, auditable read-only and governed interaction contracts via `ironside-protocol` (Layer 4 external **Protocol Adapter**) and `ironside-devtools` (Layer 5 publishable debugging infrastructure).

## Core Capabilities

1. **Stateless MCP `2026-07-28` Core**:
   - Supports stateless `server/discover` and direct `tools/*` / `resources/*` calls without a mandatory `initialize` handshake.
   - Reads per-request version from `params._meta["io.modelcontextprotocol/protocolVersion"]` (or HTTP `MCP-Protocol-Version`), returning JSON-RPC `-32022` (`ERR_UNSUPPORTED_PROTOCOL_VERSION`) with `supportedVersions` on mismatch.
   - Annotates responses with `resultType: "complete"` and `_meta["io.modelcontextprotocol/serverInfo"]`.
   - Supports `stdio`, Unix socket, and stateless Streamable HTTP `/mcp` (`MCP-Protocol-Version`, `Mcp-Method`, `Mcp-Name`, cacheable list/discover headers), while preserving legacy `initialize` compatibility for `2025-03-26` clients.
   - `is mcp` exposes 14 `ironside_*` developer tools (6 offline read-only + 5 live-attach/replay + 3 embedded hardware tools).
2. **Offline JSON Schema Draft 2020-12 Validation**:
   - Exports 22 deterministic core schemas without remote `$ref` fetching (including `DisplayTarget`, `HardwareInputEvent`, `HardwareDeviceDescriptor`, `HardwareBridgeStatus`), backed by meta-schema verification and thread-local compiled validator caching.
   - Automatically validates `Action` inputs/outputs, `HardwareInputEvent` injections, and `CustomNodeData` payloads at protocol boundaries.
3. **Live Preview & Hardware `BinaryV1` Framing (ADR-0042 / ADR-0044)**:
   - Supports JSON (`PreviewEncoding::Json`) for mobile `RenderScene` streaming and `BinaryV1` (COBS + IEEE Std 802.3-2022 / ISO/IEC 13239 CRC-32 + O(1) pixel RLE + `FrameAck` backpressure, with reserved `SceneBinaryV1` negotiation) for embedded MCU **Hardware Preview Bridge** boards over POSIX/Win32 serial, TCP, and simulation.
4. **Traces, Read-Only Time-Travel & Local Discovery**:
   - `.ironside-trace` NDJSON records per-layer `Debug Event`s and exports Chrome / Perfetto Trace Event JSON.
   - `TimeTravelReplayer` replays an `Action Log` prefix into a fresh headless `AgentKernel` copy so live apps, `EditLease`, and pending `Approval`s are never mutated.
   - `DiscoveryRegistry` publishes per-PID JSON entries pointing to local Unix sockets or Windows named pipes.

## Typical Integration & Triage Flow

1. **Protocol & Version Check**: Send `server/discover` (or `initialize` for legacy clients) to inspect `supportedVersions` and `capabilities`. On `-32022`, inspect `_meta["io.modelcontextprotocol/protocolVersion"]` or `MCP-Protocol-Version` (see `references/mcp-2026-07-28.md`).
2. **Contract & State Inspection**: Validate payloads against core Draft 2020-12 schemas offline, then inspect `.ironside-trace` summaries, Perfetto exports, or read-only `Revision` replay (see `references/schemas-and-debug.md`).
3. **Quick CLI Verification**: Use `is --json doctor`, `is --json rpc`, and `is mcp` (see `ironside-cli`).

## Progressive Disclosure References

- [MCP `2026-07-28` Specification & `is mcp` Tool Catalog](references/mcp-2026-07-28.md): Stateless core, `server/discover`, `-32022` negotiation, Streamable HTTP `/mcp` headers, backward compatibility, and all 14 `ironside_*` tools.
- [JSON Schema Draft 2020-12, BinaryV1 Preview, Traces, Time-Travel & Local Discovery](references/schemas-and-debug.md): All 22 core schemas, `BinaryV1` COBS+CRC-32 hardware wire framing, `.ironside-trace` / Perfetto export, `TimeTravelReplayer`, and `DiscoveryRegistry`.
