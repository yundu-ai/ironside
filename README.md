<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/brand/ironside-logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/brand/ironside-logo-light.svg">
    <img alt="Ironside" src="docs/assets/brand/ironside-logo-light.svg" height="44">
  </picture>
</p>

# Ironside — Rust-First Cross-Platform UI Framework

**English** | [简体中文](README.zh-CN.md)

Ironside is a **Rust-first, zero-Web-runtime, cross-platform hybrid rendering UI framework** targeting desktop, mobile, and terminal environments—without any dependency on HTML, CSS, DOM, or WebView.

## Core Features

- **Rust First**: Components, reactive state, layout, and event dispatch are built natively in Rust.
- **No Web Runtime**: Zero HTML, CSS, DOM, or embedded WebView overhead.
- **Renderer Independent**: The component/widget model and `RenderScene` are decoupled from concrete rendering backends.
- **GPU First with Native Islands**: Defaults to custom GPU rendering (`wgpu` + `cosmic-text`) with opt-in Native View Islands for platform controls.
- **Terminal as a First-Class Citizen**: Dedicated `TerminalRenderer` backend (`crossterm` + `CellBuffer`), not a fallback hack.
- **Clean Layered Modularity**: Flat 9-crate Cargo workspace with strict 5-layer unidirectional dependencies.
- **Plugin System**: Formal runtime plugin API, manifest model, and host lifecycle.

## Target Platforms

| Platform | Status | Renderer |
|----------|--------|----------|
| Windows | Experimental | GPU / Native |
| macOS | Experimental | GPU / Native |
| Linux | Experimental | GPU / Native |
| Android | Experimental | GPU / Native |
| iOS | Experimental | GPU / Native |
| HarmonyOS | Experimental | GPU / ArkUI |
| Terminal | Experimental | Terminal Cell |

## Project Structure

A flat 9-crate Cargo workspace organized by functional domain with strict 5-layer unidirectional dependencies (see [.agents/rules/ironside-architecture.md](.agents/rules/ironside-architecture.md)):

```text
crates/
├── reactivity/       # ironside-reactivity: zero-dependency reactive kernel (Signal / Observer)
├── core/             # ironside-core: pure data & protocol kernel (types / geometry / style / component / widget / scene / render / text / a11y)
├── engine/           # ironside-engine: runtime reconciliation, Taffy layout, Hit Test, SceneBuilder, memory_renderer
├── platform/         # ironside-platform: platform host (winit, Window, Surface, Native View Island)
├── render-gpu/       # ironside-render-gpu: wgpu + cosmic-text GPU rendering backend
├── render-terminal/  # ironside-render-terminal: standalone crossterm Terminal Cell rendering backend
├── plugins/          # ironside-plugins: plugin API, manifest model, and host runtime
├── ui/               # ironside-ui: application-facing facade (DesktopHost, AppController, examples)
└── xtask/            # ironside-xtask: internal release & quality-gate CLI (cargo release)

platform-shells/      # Thin native host shells for Android, iOS, and HarmonyOS (AppController bridge)
```

## Quick Start

```bash
# Minimal hello-world example
cargo run -p ironside-ui --example hello-world

# Interactive Terminal Todo List (TerminalRenderer)
cargo run -p ironside-ui --example todo-list

# Desktop GPU Todo List (wgpu + cosmic-text)
cargo run -p ironside-ui --example todo-list-gpu

# macOS hybrid rendering demo (GPU + AppKit Native View Island)
cargo run -p ironside-ui --example native-island-macos
```

## Development

Full CI quality gates (runnable locally as-is):

```bash
# Format check
cargo fmt --all -- --check

# Workspace Clippy check (warnings denied)
cargo clippy --workspace --all-targets --locked -- -D warnings

# Run the entire test suite
cargo test --workspace --locked

# Build all facade examples
cargo build -p ironside-ui --examples --locked

# Verify crates.io packaging
cargo publish --workspace --dry-run --locked
```

## Release

Releases are orchestrated via the built-in CLI (`cargo release`, powered by `crates/xtask`) together with GitHub Actions (`.github/workflows/release.yml`). Six core crates are published automatically in topological order (`ironside-reactivity`, `ironside-core`, `ironside-engine`, `ironside-platform`, `ironside-render-gpu`, `ironside-render-terminal`), while internal/facade crates opt out via `publish = false`.

```bash
# 1. Local dry run (bumps versions, syncs Cargo.lock, runs all gates & publish dry-run, then restores)
cargo release 0.3.2 --dry-run

# 2. Full automated release (bump -> gates -> commit -> tag v0.3.2 -> push to trigger GitHub Actions)
cargo release 0.3.2 --push
```

See [docs/RELEASE.md](docs/RELEASE.md) for one-time token/environment setup, publish scope, and troubleshooting.

## Documentation

- [README.zh-CN.md](README.zh-CN.md): Simplified Chinese README
- [.agents/rules/ironside-architecture.md](.agents/rules/ironside-architecture.md): Workspace architecture, dependency layers, and coding standards
- [GLOSSARY.md](GLOSSARY.md): Canonical domain glossary (Chinese) / [docs/glossary.md](docs/glossary.md) (English quick reference)
- [docs/RELEASE.md](docs/RELEASE.md): Release workflow and `cargo release` CLI guide
- [docs/adr/](docs/adr/): Architecture Decision Records (ADR-001 – ADR-0012)

## License

Apache License 2.0
