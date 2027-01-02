# Glossary - Ironside Framework

> Note: The canonical domain glossary lives in [GLOSSARY.md](../GLOSSARY.md) at the repository root. This document serves as an English quick reference for Agent-First terms, architecture layers, and core concepts.

## Agent Kernel & Semantic Interaction

| Term                 | Definition                                                                                                                                                                                                                                                                           |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Agent Kernel**     | Model-agnostic, headless, deterministic state and interaction core (`ironside-kernel`) that owns the **Semantic Tree**, executes **Action** pipelines, enforces **Capability** policies and **Approval** workflows, and coordinates attached **Renderer** and external clients.      |
| **Semantic Tree**    | Renderer- and geometry-independent unified semantic source of truth describing nodes, roles (8 standard semantic families), state, and executable **Action**s for AI Agents, headless automation, terminal fallback, and accessibility projection.                                   |
| **SemanticKey**      | Declarative, stable semantic path identifier on a **Semantic Tree** node used for deterministic addressing across rebuilds and sessions, decoupled from ephemeral runtime node IDs.                                                                                                  |
| **MediaTrack**       | Time-aligned track metadata (captions, chapters, audio descriptions) attached to audio/video semantic nodes so AI Agents, headless environments, and **Terminal Renderer** can inspect media content without decoding frames.                                                        |
| **VectorGraphic**    | Structured vector-primitive and semantic metadata node that renders across backends while letting AI Agents and accessibility projections inspect icons and charts directly.                                                                                                         |
| **Protocol Adapter** | Standards-compliant boundary layer around **Agent Kernel** (`ironside-protocol`) that validates external requests (JSON Schema Draft 2020-12, JSON-RPC 2.0 / MCP, headless CLI) and maps them to internal **Action**s and **Semantic Tree** observations.                            |
| **Actor**            | Identity initiating an observation or **Action** against **Agent Kernel** (`Human`, `Agent`, `System`, or `Plugin`) for attribution, concurrency control, authorization, and auditing.                                                                                               |
| **Action**           | Typed, schema-validated semantic operation carrying **Actor** attribution; the single formal entry point that mutates **Agent Kernel** state for both human UI interactions and AI Agent calls.                                                                                      |
| **Revision**         | Monotonically increasing state sequence number incremented on every committed **Action**, used for optimistic concurrency (`expected_revision`), conflict detection, and incremental patch synchronization.                                                                          |
| **EditLease**        | Soft, TTL-bounded editing lease claimed by an attached rendering surface for a semantic node a human is actively editing, protecting in-progress input from silent concurrent **Action** overwrites or deletion.                                                                     |
| **Capability**       | Default-Deny permission unit shared by **Agent Kernel** and **Plugin** runtimes to bound which semantic subtrees and **Action**s an **Actor** or extension may observe or invoke.                                                                                                    |
| **Approval**         | Pending confirmation record and state machine created natively by **Agent Kernel** when a high-risk **Action** triggers a confirmation **Capability** policy, resolved by an attached human surface or headless policy.                                                              |
| **KernelApp**        | UI-independent, semantic-first application definition encapsulating domain state, schema-contracted **Action** handlers, and **Semantic Tree** projection; runs headless directly or attaches to renderers with default surface mapping and per-`SemanticKey` custom view overrides. |
| **Action Log**       | Deterministic, **Revision**-ordered audit and replay log recording **Actor**, **Action**, arguments, outcomes, and **Approval** decisions; supports offline NDJSON replay and disconnect catch-up.                                                                                   |

## Core UI & Rendering Concepts

| Term              | Definition                                                                                                                                  |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| **Component**     | A composable UI unit defined by developers; specifies properties, state, and behavior.                                                      |
| **Widget**        | A component instance in the Widget Tree managed by the Runtime.                                                                             |
| **Widget Tree**   | The hierarchical runtime structure of instantiated **Widget** nodes.                                                                        |
| **Layout Tree**   | Nodes and constraints derived from the Widget Tree for Taffy layout computation.                                                            |
| **Layout Engine** | Calculates **Computed Geometry** (position + size) from constraints and layout rules.                                                       |
| **RenderScene**   | A renderer-agnostic description of visual content: geometry, clipping, transforms, colors, images, and text draw calls.                     |
| **SceneBuilder**  | Translates a Widget Tree and Computed Geometry into a unified **RenderScene** consumed across all 5 rendering backends (GPU, Software, Terminal, Embedded, and PDF). |
| **Renderer**      | A backend that converts **RenderScene** (or native view nodes) into output: GPU, Software, Terminal, Embedded, PDF, or Native View Island. |
| **Platform Host** | Provides host OS capabilities: window, surface, event loop, input devices, DPI, Native View Island, and mobile `AppController` integration. |

## Architecture Layers (22-Crate Workspace)

| Layer                                         | Crate(s)                                                                                                                                                                                                 | Responsibilities                                                                                                                                                                                                    |
| --------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **1. Reactivity & Debug Primitives**          | `ironside-reactivity`, `ironside-debug`                                                                                                                                                                  | Zero-dependency reactive graph (`Signal`, `ReadSignal`, `WriteSignal`, `Memo`, `Effect`, `Scope`, `batch`) and zero-residue debug event/sink primitives                                                             |
| **2. Core Protocol**                          | `ironside-core`                                                                                                                                                                                          | Pure types, geometry, style, `system_ui`, `hardware`, component, widget, `RenderScene`, `Renderer` trait, text/rich_text, i18n, a11y, unified `semantic` model, `os_capabilities`, and `agent` protocols            |
| **3. Dual Core Runtime**                      | `ironside-kernel`, `ironside-engine`                                                                                                                                                                     | Sans-I/O headless **Agent Kernel** (`ironside-kernel`) plus reactive UI runtime, Taffy layout, `Position::Sticky`, Hit Test, `SceneBuilder`, `dirty_diff`, and `memory_renderer` (`ironside-engine`)                |
| **4. Platform, Backends, Widgets & Protocol** | `ironside-platform`, `ironside-render-{gpu,software,pdf,embedded,terminal}`, `ironside-widget`, `ironside-widget-macros`, `ironside-plugins`, `ironside-protocol`, `ironside-updater` (`crates/extras/`) | Host OS & Native View Island, 5 independent render backends, standard controls & `semantic_surface` projection (`ironside-widget`) + `rsx!`/`ui!` macros, plugins, MCP/Schema protocol adapter, and HTTPS updater   |
| **5. Public Entry, Showcase & Tooling**       | `ironside`, `ironside-ui`, `ironside-devtools`, `ironside-testing`, `ironside-cli` (`is`), `ironside-xtask`                                                                                              | Publishable single-crate public entry (`ironside`), workspace showcase facade (`ironside-ui`), Inspector/Web DevTools, headless `TestHarness`/goldens/benchmarks, unified `is` CLI & MCP server, and release CLI    |

## Rendering Backends (5 Backends)

| Backend               | Crate                      | Description                                                                   | Default / Use Case                |
| --------------------- | -------------------------- | ----------------------------------------------------------------------------- | --------------------------------- |
| **GPU Renderer**      | `ironside-render-gpu`      | `wgpu` (WGSL) + `cosmic-text` custom drawing, render thread & `PipelineCache` | Desktop / Mobile default          |
| **Software Renderer** | `ironside-render-software` | Pure-Rust CPU `tiny-skia` + `cosmic-text` with dirty-rect partial redraws     | Automatic GPU fallback / headless |
| **Terminal Renderer** | `ironside-render-terminal` | `crossterm` + `CellBuffer` TUI output                                         | Terminal / TUI default            |
| **Embedded Renderer** | `ironside-render-embedded` | `#![no_std]` pixel codecs, COBS+CRC-32 `BinaryV1` & tile rasterizer           | Embedded MCU (ESP32)              |
| **PDF Renderer**      | `ironside-render-pdf`      | Optional pure-Rust paginated searchable vector PDF 1.4 & native print bridge  | Document export / printing        |

> Selective OS controls are mounted via **Native View Island** / `.native()` bindings alongside GPU rendering.

## Plugin System

| Term                   | Definition                                                                                   |
| ---------------------- | -------------------------------------------------------------------------------------------- |
| **Extension Point**    | A named slot where plugins can contribute functionality                                      |
| **Contribution**       | A plugin's provided functionality (widget, command, theme, etc.)                             |
| **Capability**         | Default-Deny permission unit shared with **Agent Kernel** (UI, file, network, action scopes) |
| **Host Services**      | APIs provided by the host to plugins                                                         |
| **Extension Registry** | Central registry for tracking plugin contributions                                           |

## Platforms

> Canonical status and maintenance tiers live in [FEATURE_MATRIX.md](../FEATURE_MATRIX.md).

| Platform                                 | Status      | Tier         | Renderer Support                                |
| ---------------------------------------- | ----------- | ------------ | ----------------------------------------------- |
| Headless / CLI / MCP                     | Verified    | Tier 1       | Agent Kernel + Protocol Adapter                 |
| Windows                                  | Verified    | Tier 1       | GPU, CPU Software, Native (Win32)               |
| macOS                                    | Verified    | Tier 1       | GPU, CPU Software, Native (AppKit)              |
| Linux                                    | Verified    | Tier 1       | GPU, CPU Software, Native (Wayland/X11)         |
| Terminal                                 | Verified    | Tier 1       | Terminal Cell (`crossterm` + `CellBuffer`)      |
| Headless WebAssembly (`wasm32-wasip2`)   | Verified    | Tier 1       | Headless Kernel tests / Wasmtime plugin sandbox |
| iOS                                      | Partial     | Tier 1       | GPU (Metal), Native (UIKit)                     |
| Android                                  | Scaffold    | Tier 2       | GPU, Native (Android Views)                     |
| HarmonyOS                                | Verified    | Tier 2       | GPU, ArkUI (`NodeContent` / `OHNativeWindow`)   |
| Embedded MCU (ESP32-S3 / ESP32-C3)       | Partial     | Tier 3       | `#![no_std]` Embedded Renderer                  |
| Web Browser / DOM Production             | Unsupported | Out of Scope | Out of scope (`wasm-debug-host` dev debug only) |

## Key Principles

- **Agent-First & Human-First**: Humans and AI Agents share one deterministic **Agent Kernel**, **Semantic Tree**, and typed **Action** contract
- **Rust First**: Core logic in Rust; platform glue minimal
- **No Web Runtime**: Official core and renderers carry zero HTML, CSS, DOM, or WebView dependencies
- **Renderer Independent**: Semantic model and component model decoupled from rendering backends
- **Standards-Compliant Boundaries**: External contracts follow JSON Schema Draft 2020-12, JSON-RPC 2.0 / MCP `2026-07-28`, WAI-ARIA / WHATWG semantics, RFC 6902, and POSIX / clig.dev CLI conventions
- **GPU First & Multi-Backend**: Custom GPU drawing by default with independent Software, Terminal, Embedded, and PDF backends
- **Modular**: 22-crate 5-layer unidirectional workspace with strict ≤ 500-line production files
