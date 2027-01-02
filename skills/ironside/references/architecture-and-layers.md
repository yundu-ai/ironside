# Ironside 22-Crate Five-Layer Architecture & Red Lines

`crates/` is a Cargo workspace with 22 crates: general crates live at the top level, all render backends are grouped under `crates/render/{gpu,pdf,embedded,software,terminal}`, and optional heavy extras live under `crates/extras/{updater}` (root `Cargo.toml` lists the top-level members explicitly plus `"crates/render/*"` and `"crates/extras/*"`, `exclude = ["crates-publish/*"]`, ADR-0045), enforcing strict top-down five-layer unidirectional dependencies.

## 1. Five-Layer Unidirectional Dependency Table

| Layer | Directory | Crate | Responsibilities & Dependency Boundaries |
| --- | --- | --- | --- |
| **Layer 1** | `crates/reactivity` | `ironside-reactivity` | Standalone reactive kernel (`Signal`, `ReadSignal`, `WriteSignal`, `Memo`, `Effect`, `Scope`, `batch`, `untrack`); **zero external/internal dependencies by default** (optional `debug` feature depends only on `ironside-debug`). |
| **Layer 1** | `crates/debug` | `ironside-debug` | Zero-dependency `Debug Event` primitives, `Debug Sink` trait, thread-local ring buffer, and zero-residue release stripping macros. |
| **Layer 2** | `crates/core` | `ironside-core` | Shared pure-data & protocol layer (`types`, `geometry`, `hardware`, `style`, `component`, `widget`, `scene`, `render`, `text`, `a11y`, `semantic`, `agent`); `schemars` isolated behind optional `schema` feature. Never depends on `taffy`, `wgpu`, `winit`, `crossterm`, or async runtimes. |
| **Layer 3** | `crates/kernel` | `ironside-kernel` | Sans-I/O headless deterministic `Agent Kernel`, `KernelApp`, `Semantic Tree` observation/patches, `Action` pipeline, `Revision` concurrency, `EditLease`, `Capability`, `Approval`, and `Action Log`. Zero graphics/window/terminal/network dependencies. |
| **Layer 3** | `crates/engine` | `ironside-engine` | Unidirectionally depends on `core`, `reactivity`, `kernel`, `debug` (optional), and `taffy`; owns `runtime/`, `layout/` (Taffy mapping, half-open `Hit Test`, shared `SceneBuilder`, `dirty_diff`), and `memory_renderer.rs`. |
| **Layer 4** | `crates/platform` | `ironside-platform` | `Platform Host`: window events, `Surface`, `Native View Island`, desktop services, and visual preferences (`winit-host` is optional so mobile/embedded builds carry zero `winit` dependency; zero TLS/updater deps). |
| **Layer 4** | `crates/extras/updater` | `ironside-updater` | Optional signed Ed25519 + `rustls` HTTPS desktop auto-updater (`AppUpdater`), isolated from core platform slices. |
| **Layer 4** | `crates/render/gpu` | `ironside-render-gpu` | `GPU Renderer` (`wgpu` + `cosmic-text`, decoupled render thread, `PipelineCache`, `ExternalTextureHandle`). |
| **Layer 4** | `crates/render/software` | `ironside-render-software` | Pure-Rust CPU `Software Renderer` (`tiny-skia` + `cosmic-text`) with dirty-rect incremental redraws (ADR-0029). |
| **Layer 4** | `crates/render/pdf` | `ironside-render-pdf` | Optional pure-Rust searchable vector PDF 1.4 renderer & native print bridge consuming paginated `RenderScene` (depends only on `ironside-core`, ADR-0039). |
| **Layer 4** | `crates/render/embedded` | `ironside-render-embedded` | Pure-Rust `#![no_std]` `Embedded Renderer` & `BinaryV1` COBS+CRC-32 Hardware Preview Bridge protocol (MIPI DBI-2 RGB565Be/Le, Gray8, SSD1306 Mono1VerticalPage, O(1) RLE, `EmbeddedDisplaySink`, optional `scene` rasterizer; zero default deps, ADR-0044). |
| **Layer 4** | `crates/render/terminal` | `ironside-render-terminal` | `Terminal Renderer` (`crossterm` + `unicode-width`, `CellBuffer`). |
| **Layer 4** | `crates/widget` | `ironside-widget` | Standard UI controls (`controls/`) and `Semantic Tree` default projection (`semantic_surface/`); exempt under ADR-0015 to depend on its compile-time proc-macro companion `ironside-widget-macros`. |
| **Layer 4** | `crates/widget-macros` | `ironside-widget-macros` | Declarative UI proc-macros (`proc-macro = true`); compile-time only (`proc-macro2`/`quote`/`syn`), zero Ironside runtime deps. |
| **Layer 4** | `crates/plugins` | `ironside-plugins` | `Plugin` host API, `Plugin Manifest` parser, and runtime reusing `ironside-core` `Capability` contracts. |
| **Layer 4** | `crates/protocol` | `ironside-protocol` | External **Protocol Adapter**: JSON Schema Draft 2020-12 (`schema`, 22 core schemas), JSON-RPC 2.0 & MCP `2026-07-28` (`mcp`), headless CLI (`cli`), HTTP/OpenAPI/SSE/Streamable HTTP `/mcp` (`http`), and OpenTelemetry (`otel`). |
| **Layer 5** | `crates/ironside` | `ironside` | Publishable lightweight single-crate public entry point (`prelude`, `rsx!`, `run_window`, `AppBuilder`, `DesktopSession`, `HeadlessSession`, default desktop AccessKit). |
| **Layer 5** | `crates/ui` | `ironside-ui` | Unpublishable application facade assembling all layers (`DesktopHost`, `AppController`, `Daypulse`, `ironside-gallery`, cross-platform `examples/`). |
| **Layer 5** | `crates/devtools` | `ironside-devtools` | Publishable debugging infrastructure: `Debug Sink`, `.ironside-trace` / Perfetto export, `TreeDoctor` / `WcagAuditor`, Remote `Live Preview` & `HardwarePreviewRelay` (POSIX/Win32 serial, TCP, simulated MCU bridge), read-only MCP `Inspector`, `TimeTravelReplayer`, and `DiscoveryRegistry`. |
| **Layer 5** | `crates/testing` | `ironside-testing` | Production-isolated (`publish = false`) headless `TestHarness`, cross-backend visual goldens, property fuzzing, and performance budget suites (ADR-0037). |
| **Layer 5** | `crates/cli` | `ironside-cli` | Publishable pure-Rust unified CLI (`is`, incl. `is hardware` & `is dev --target esp32`) and MCP `2026-07-28` developer server (`is mcp`, 14 `ironside_*` tools). |
| **Layer 5** | `crates/xtask` | `ironside-xtask` | Zero-external-dependency release (`verify-release`), `cargo gate:*`, packaging, `bindgen`, `budget`, and 8-in-1 `audit` orchestrator (`cargo release`). |

## 2. Architecture & Module Organization Red Lines

1. **Strict Unidirectional Layering**: Only higher layers may depend on lower layers (Layer 5 -> Layer 4 -> Layer 3 -> Layer 2 -> Layer 1).
2. **Zero Lateral Dependencies in Layer 4**: `platform`, `updater`, `render-gpu`, `render-software`, `render-pdf`, `render-embedded`, `render-terminal`, `widget`, `plugins`, and `protocol` must never depend on one another (only exemption: `ironside-widget` -> `ironside-widget-macros`), enforced automatically by `crates/xtask/src/release/layering.rs`.
3. **Publishable Crates Never Depend on `ironside-ui`**: All Layer 1–4 crates plus publishable Layer 5 crates (`ironside`, `ironside-devtools`, `ironside-cli`) must never depend on `ironside-ui` (`publish = false`).
4. **Hard 500-Line Limit & Cohesive Directory Naming (`crates/**/src/**/*.rs`)**:
   - Every handwritten production source file must be `<= 500` lines.
   - **No `A/A.rs` module inception**: never name a file after its parent directory or use `#[allow(clippy::module_inception)]` (keep core code in `mod.rs` or use role names like `component/traits.rs`, `scene/types.rs`, `style/properties.rs`, `widget/model.rs`, `runtime/state.rs`, `kernel/src/pipeline/`).
   - **No repeated parent-directory prefixes/suffixes**: files describe their role within the directory namespace (e.g., `pickers/{color,date}.rs` instead of `color_picker.rs`, `mobile_bridge/{input,kernel,lifecycle}.rs` instead of `*_ffi.rs`, `controls/layout/panels.rs` instead of `layout_controls.rs`).
   - **Group by domain subdirectory**: collapse same-prefix siblings into dedicated subdirectories (e.g., `app_controller/mobile/{mod,input,physics}.rs`, `semantic/media/{mod,provider}.rs`, `controls/{app_chrome,charts,code_editor,data,feedback,forms,layout,navigation,overlay,pickers,rich_content,table,text_input}/`) and re-export publicly from parent `mod.rs`.
   - **Co-located unit tests, no `#[path = "..."]`**: place tests for a subdirectory module inside `<module>/tests.rs` (`#[cfg(test)] mod tests;`), never outside the subdirectory; use `<file>_tests.rs` only for standalone single-file modules.
