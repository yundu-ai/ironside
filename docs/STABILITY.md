# Ironside 1.0 SemVer Stability Tiers & Deprecation Policy (ADR-0038 §4, ADR-0052)

This document defines the public API stability tiers, Semantic Versioning guarantees, and
deprecation windows for every publishable crate in the Ironside workspace. It is single-source
verified against Cargo workspace metadata (22-member workspace: 19 publishable crates and 3
`publish = false` crates).

## Publishable Workspace Crates (19 Crates across Tiers 1–3)

### Tier 1 — 1.0 Stabilization Priority (Strict SemVer)

Crates defining Ironside's foundational reactive, protocol, and Sans-I/O Agent Kernel contracts:

| Crate | Layer | Stability Commitment |
| :--- | :---: | :--- |
| `ironside-reactivity` | Layer 1 | First wave to `1.0`; zero-dependency core signals/memos/scopes; breaking changes only on major bumps |
| `ironside-debug` | Layer 1 | Zero-dependency debug event/sink primitives; wire-compatible across minor releases |
| `ironside-core` | Layer 2 | Pure data types, `SemanticTree`, `RenderScene`, `Style`, `AccessibilityPreferences`, `OsCapabilityHost`, `TextLayoutEngine`, `ViewportClass` |
| `ironside-kernel` | Layer 3 | Deterministic Sans-I/O `AgentKernel`, `KernelApp`, `Revision`/`EditLease`/`Capability`/`Approval`/`ActionLog` |
| `ironside-protocol` | Layer 4 | JSON Schema Draft 2020-12 contracts, JSON-RPC 2.0 IPC, MCP `2026-07-28`, and CLI protocol envelopes |

### Tier 2 — 0.x Convergence & Freeze

Crates converging toward `1.0` after API ergonomics and multi-platform runtime feedback settle:

| Crate | Layer | Stability Commitment |
| :--- | :---: | :--- |
| `ironside-engine` | Layer 3 | `Runtime`, `LayoutTree`, `SceneBuilder`, `MotionEngine`, `GestureArena`, `ImeCollector` |
| `ironside-widget` | Layer 4 | Standard & enterprise controls, fluent `StyledNode`, `AdaptiveScaffold`, `DockWorkspace`, `StreamingMarkdownView`, `KernelSurface` |
| `ironside-widget-macros` | Layer 4 | Compile-time `rsx!` & `ui!` proc-macros (spanned diagnostics & shorthand parity with `ironside-widget`) |
| `ironside-render-terminal` | Layer 4 | Deterministic `CellBuffer`, `TerminalRenderer`, `TerminalTextLayoutEngine`, and `TerminalHost` |
| `ironside-render-embedded` | Layer 4 | `#![no_std]` `Embedded Renderer`, MIPI DBI-2/SSD1306 pixel encoders, O(1) RLE, COBS+CRC-32 `BinaryV1` wire codec, `EmbeddedDisplaySink`, and standalone `scene` rasterizer (ADR-0044) |
| `ironside` | Layer 5 | Lightweight single-crate public entry point (`ironside::prelude::*`, `rsx!`, `run_window`, `AppBuilder`, `DesktopSession`, `HeadlessSession`, default desktop AccessKit, Platform Slice pruning; zero `publish = false` transitive deps) |
| `ironside-cli` | Layer 5 | Unified `is` developer CLI (`new`, `doctor`, `dev`, `hardware`, `run`, `package`, `apps`, `observe`, `actions`, `invoke`, `rpc`, `mcp`, `schema`, `trace`, `completions`) |

### Tier 3 — Evolving Platform, Renderer & Tooling Layer

Backends and developer tooling whose internals track OS SDKs, `wgpu`, and graphics drivers closely;
experimental symbols are explicitly documented and may evolve across `0.x` minor versions with
migration notes:

| Crate | Layer | Stability Commitment |
| :--- | :---: | :--- |
| `ironside-render-gpu` | Layer 4 | `wgpu` Metal/DX12/Vulkan renderer, dual-channel `R8`/`RGBA8` glyph atlas, `CosmicTextLayoutEngine`, `RenderThreadHost` |
| `ironside-render-software` | Layer 4 | Pure-Rust CPU `tiny-skia` `SoftwareRenderer` fallback with dual-channel glyph cache |
| `ironside-render-pdf` | Layer 4 | Optional pure-Rust searchable vector PDF 1.4 renderer and native OS print bridge |
| `ironside-platform` | Layer 4 | Native window host, `AccessKit`, zero-subprocess OS capabilities, desktop & mobile `Native View Island` |
| `ironside-updater` | Layer 4 | Optional cryptographically verified HTTPS (`rustls`) + Ed25519 desktop auto-updater (`crates/extras/updater`) |
| `ironside-plugins` | Layer 4 | Capability-governed plugin API, manifest parser, lazy `activation_events`, and optional Wasmtime sandbox (`wasm-sandbox`) |
| `ironside-devtools` | Layer 5 | Debug sinks, Perfetto/Chrome export, `TreeDoctor`, offline `WcagAuditor`, time-travel replay, `ironside-inspector`, local Web DevTools server |

## Unpublished Internal / Application Facade Crates (`publish = false`, 3 Crates)

- `ironside-ui` — workspace application facade, examples (`hello-world`, `ironside-gallery`, Daypulse), and mobile staticlib/cdylib bridge.
- `ironside-testing` — unpublished Layer-5 dev-only headless `TestHarness`, visual golden comparator, property fuzzers, and performance budget gates.
- `ironside-xtask` — zero-dependency workspace release, packaging, `bindgen`, `budget`, and `audit` orchestrator.

## Deprecation & Compatibility Policy

1. **Tier 1 (`1.0+`)**: Public breaking changes require a major version bump. Superseded items receive `#[deprecated(since = "...", note = "...")]` for at least one full minor release cycle before removal.
2. **Tier 2 (`0.x`)**: Additive changes land in patch/minor releases; breaking adjustments during `0.x` convergence carry deprecation attributes for at least one minor release whenever technically feasible and are recorded in release notes and ADRs.
3. **Tier 3 (`0.x`)**: Experimental OS/backend seams are explicitly marked in rustdoc; stable high-level entry points follow the same deprecation notice convention where practical.
4. **Pure-Native & Zero-Residue Guarantee**: Every release maintains strict 5-layer unidirectional dependencies, zero Layer-4 lateral dependencies, zero Web DOM/WebView in production trees, and zero Debug/Hot-Reload/Testing residue in default Release builds.
