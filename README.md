<p style="margin: 0 auto; text-align: center;">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/brand/ironside-logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/brand/ironside-logo-light.svg">
    <img alt="Ironside" src="docs/assets/brand/ironside-logo-light.svg" height="44">
  </picture>
</p>

# Ironside — Agent-First, Rust-First Cross-Platform Framework

**English** | [简体中文](README.zh-CN.md)

Ironside is a **Rust-first, zero-Web-runtime, cross-platform application and hybrid rendering framework** built for both humans and AI Agents across headless, terminal, desktop, and mobile environments—with zero HTML, CSS, DOM, or WebView dependencies in its official core and renderers.

## Core Features

- **Agent-First Headless Kernel**: Model-agnostic, Sans-I/O deterministic `Agent Kernel` (`ironside-kernel`) supporting `KernelApp`, typed `Action` pipelines, optimistic concurrency (`Revision`), `EditLease`, Default-Deny `Capability`, native `Approval`, and replayable `Action Log`.
- **Unified Semantic Tree**: Single semantic source of truth (`Semantic Tree` with stable `SemanticKey` paths and 8 standard semantic node families) serving AI Agent observation, headless automation, terminal fallback, and accessibility projection.
- **Standards-Based Protocol Adapters**: Dedicated `ironside-protocol` crate providing JSON Schema Draft 2020-12 contract validation, JSON-RPC 2.0 / MCP (`2025-03-26`) stdio adapter, and standardized headless CLI (`--json` + POSIX exit codes).
- **Rust First & No Web Runtime**: Components, reactive state, Taffy layout, hit testing, and event dispatch are built natively in Rust without HTML, CSS, DOM, or embedded WebView.
- **Renderer Independent**: The component/widget model, `Semantic Tree` default surface mapping, and `RenderScene` are decoupled from concrete rendering backends.
- **GPU First with Native Islands**: Defaults to custom GPU rendering (`wgpu` + `cosmic-text`) with opt-in Native View Islands for platform controls.
- **Terminal as a First-Class Citizen**: Dedicated `TerminalRenderer` backend (`crossterm` + `CellBuffer`) with external wakeup sync.
- **Clean Layered Modularity**: Flat 13-crate Cargo workspace with strict 5-layer unidirectional dependencies.
- **Plugin System**: Formal runtime plugin API, manifest model, and unified Default-Deny `Capability` governance.

## Target Platforms

| Platform             | Status       | Renderer                        |
| -------------------- | ------------ | ------------------------------- |
| Headless / CLI / MCP | Experimental | Agent Kernel + Protocol Adapter |
| Windows              | Experimental | GPU / Native                    |
| macOS                | Experimental | GPU / Native                    |
| Linux                | Experimental | GPU / Native                    |
| Android              | Experimental | GPU / Native                    |
| iOS                  | Experimental | GPU / Native                    |
| HarmonyOS            | Experimental | GPU / ArkUI                     |
| Terminal             | Experimental | Terminal Cell                   |

## Project Structure

A flat 13-crate Cargo workspace organized by functional domain with strict 5-layer unidirectional dependencies (see [.agents/rules/ironside-architecture.md](.agents/rules/ironside-architecture.md)):

```text
crates/
├── reactivity/       # Layer 1 · ironside-reactivity: zero-dependency reactive kernel (Signal / Observer)
├── core/             # Layer 2 · ironside-core: pure data & protocol kernel (types / geometry / style / component / widget / scene / render / text / a11y / semantic / agent)
├── kernel/           # Layer 3 · ironside-kernel: Sans-I/O headless Agent Kernel, Semantic Tree, Action/Revision/EditLease/Capability/Approval/Action Log
├── engine/           # Layer 3 · ironside-engine: reactive runtime, Taffy layout, Hit Test, SceneBuilder, memory_renderer
├── platform/         # Layer 4 · ironside-platform: platform host (winit, Window, Surface, Native View Island)
├── render-gpu/       # Layer 4 · ironside-render-gpu: wgpu + cosmic-text GPU rendering backend
├── render-terminal/  # Layer 4 · ironside-render-terminal: standalone crossterm Terminal Cell rendering backend
├── widget/           # Layer 4 · ironside-widget: standard UI component library & Semantic Tree surface projection
├── widget-macros/    # Layer 4 · ironside-widget-macros: declarative UI procedural macros (compile-time only)
├── plugins/          # Layer 4 · ironside-plugins: plugin API, manifest model, and unified Capability runtime
├── protocol/         # Layer 4 · ironside-protocol: JSON Schema Draft 2020-12, JSON-RPC 2.0 / MCP adapter, and headless CLI
├── ui/               # Layer 5 · ironside-ui: application-facing facade (DesktopHost, AppController, TodoKernelApp, examples)
└── xtask/            # Layer 5 · ironside-xtask: internal release & quality-gate CLI (cargo release)

platform-shells/      # Thin native host shells for Android, iOS, and HarmonyOS (AppController bridge)
```

## Quick Start

```bash
# Minimal hello-world example
cargo run -p ironside-ui --example hello-world

# Agent-First headless CLI observation (JSON Schema Draft 2020-12 output)
cargo run -p ironside-ui --example todo-agent -- --json observe

# MCP (JSON-RPC 2.0 stdio) server over TodoKernelApp
cargo run -p ironside-ui --example todo-agent -- --mcp-stdio

# Agent-First Todo attached to Terminal / Desktop GPU surfaces
cargo run -p ironside-ui --example todo-agent -- --terminal
cargo run -p ironside-ui --example todo-agent -- --gpu

# Interactive Terminal & Desktop GPU Todo List examples
cargo run -p ironside-ui --example todo-list
cargo run -p ironside-ui --example todo-list-gpu

# macOS hybrid rendering demo (GPU + AppKit Native View Island)
cargo run -p ironside-ui --example native-island-macos
```

## Development

Full CI quality gates (runnable locally as-is):

```bash
# Format check
cargo fmt --all -- --check

# Workspace Clippy check (host + Linux/Windows cross-target checks, warnings denied)
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings

# Run the entire test suite
cargo test --workspace --locked

# Build all facade examples
cargo build -p ironside-ui --examples --locked

# Verify crates.io packaging
cargo publish --workspace --dry-run --locked
```

## Release

Releases are orchestrated via the built-in CLI (`cargo release`, powered by `crates/xtask`) together with GitHub Actions (`.github/workflows/release.yml`). Ten core crates are published automatically in topological order (`ironside-reactivity`, `ironside-core`, `ironside-kernel`, `ironside-engine`, `ironside-platform`, `ironside-render-gpu`, `ironside-render-terminal`, `ironside-widget-macros`, `ironside-widget`, `ironside-protocol`), while internal/facade crates (`ironside-plugins`, `ironside-ui`, `ironside-xtask`) opt out via `publish = false`.

```bash
# 1. Local dry run (bumps versions, syncs Cargo.lock, runs all gates & publish dry-run, then restores)
cargo release 0.4.1 --dry-run

# 2. Full automated release (bump -> gates -> commit -> tag v0.4.1 -> push to trigger GitHub Actions)
cargo release 0.4.1 --push
```

See [docs/RELEASE.md](docs/RELEASE.md) for one-time token/environment setup, publish scope, and troubleshooting.

## Documentation

- [README.zh-CN.md](README.zh-CN.md): Simplified Chinese README
- [.agents/rules/ironside-architecture.md](.agents/rules/ironside-architecture.md): 13-crate workspace architecture, dependency layers, and coding standards
- [GLOSSARY.md](GLOSSARY.md): Canonical domain glossary (Chinese) / [docs/glossary.md](docs/glossary.md) (English quick reference)
- [docs/RELEASE.md](docs/RELEASE.md): Release workflow and `cargo release` CLI guide
- [docs/adr/](docs/adr/): Architecture Decision Records (ADR-001 – ADR-0014)

## License

Apache License 2.0
