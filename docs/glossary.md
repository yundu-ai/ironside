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
| **SceneBuilder**  | Translates a Widget Tree and Computed Geometry into a unified **RenderScene** consumed by GPU, Memory, and Terminal renderers.              |
| **Renderer**      | A backend that converts **RenderScene** or native nodes into output: GPU, Native, Memory, or Terminal.                                      |
| **Platform Host** | Provides host OS capabilities: window, surface, event loop, input devices, DPI, Native View Island, and mobile `AppController` integration. |

## Architecture Layers (11-Crate Workspace)

| Layer                                         | Crate(s)                                                                                                        | Responsibilities                                                                                                                                                                                     |
| --------------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **1. Reactivity**                             | `ironside-reactivity` (`crates/reactivity`)                                                                     | Zero-dependency signal-based state management (`Signal`, `Observer`, `Subscription`)                                                                                                                 |
| **2. Core**                                   | `ironside-core` (`crates/core`)                                                                                 | Pure types, geometry, style, component, widget, scene, render trait, text, a11y projection, unified `semantic` model, and `agent` protocols (optional `schema` feature)                              |
| **3. Dual Core Runtime**                      | `ironside-kernel` (`crates/kernel`), `ironside-engine` (`crates/engine`)                                        | Sans-I/O headless **Agent Kernel** (`ironside-kernel`) plus reactive UI runtime, Taffy layout, Hit Test, SceneBuilder, semantic default surface mapping, and memory renderer (`ironside-engine`)     |
| **4. Platform, Backends, Plugins & Protocol** | `ironside-platform`, `ironside-render-gpu`, `ironside-render-terminal`, `ironside-plugins`, `ironside-protocol` | Host OS / Native View Island, GPU backend, Terminal backend, plugin host runtime, and external standards protocol adapters (JSON Schema Draft 2020-12, MCP, headless CLI); zero lateral dependencies |
| **5. UI & Tools**                             | `ironside-ui` (`crates/ui`), `ironside-xtask` (`crates/xtask`)                                                  | Application-facing facade (`DesktopHost`, `AppController`, `TodoKernelApp`, examples) and workspace release CLI                                                                                      |

## Rendering Backends

| Backend               | Description                             | Default                 |
| --------------------- | --------------------------------------- | ----------------------- |
| **GPU Renderer**      | `wgpu` + `cosmic-text` custom drawing   | Desktop/Mobile default  |
| **Native Renderer**   | Real OS controls (`Native View Island`) | Selective, by component |
| **Terminal Renderer** | `crossterm` + `CellBuffer` TUI output   | Terminal/TUI default    |

## Plugin System

| Term                   | Definition                                                                                   |
| ---------------------- | -------------------------------------------------------------------------------------------- |
| **Extension Point**    | A named slot where plugins can contribute functionality                                      |
| **Contribution**       | A plugin's provided functionality (widget, command, theme, etc.)                             |
| **Capability**         | Default-Deny permission unit shared with **Agent Kernel** (UI, file, network, action scopes) |
| **Host Services**      | APIs provided by the host to plugins                                                         |
| **Extension Registry** | Central registry for tracking plugin contributions                                           |

## Platforms

| Platform             | Status       | Renderer Support                |
| -------------------- | ------------ | ------------------------------- |
| Headless / CLI / MCP | Experimental | Agent Kernel + Protocol Adapter |
| Windows              | Experimental | GPU, Native (Win32)             |
| macOS                | Experimental | GPU, Native (AppKit)            |
| Linux                | Experimental | GPU, Native (Wayland/X11)       |
| Android              | Experimental | GPU, Native (Android Views)     |
| iOS                  | Experimental | GPU, Native (UIKit)             |
| HarmonyOS            | Experimental | GPU, ArkUI (minimal)            |
| Terminal             | Experimental | Terminal Cell                   |

## Key Principles

- **Agent-First & Human-First**: Humans and AI Agents share one deterministic **Agent Kernel**, **Semantic Tree**, and typed **Action** contract
- **Rust First**: Core logic in Rust; platform glue minimal
- **No Web Runtime**: Official core and renderers carry zero HTML, CSS, DOM, or WebView dependencies
- **Renderer Independent**: Semantic model and component model decoupled from rendering backends
- **Standards-Compliant Boundaries**: External contracts follow JSON Schema Draft 2020-12, JSON-RPC 2.0 / MCP, WAI-ARIA / WHATWG semantics, RFC 6902, and POSIX / clig.dev CLI conventions
- **GPU First & Terminal First-class**: Custom GPU drawing by default with an independent Terminal Cell backend
- **Modular**: 11-crate 5-layer unidirectional workspace with strict ≤ 500-line production files
