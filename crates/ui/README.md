# ironside-ui

**English** | [简体中文](README.zh-CN.md)

Unified application facade, desktop GPU host, mobile lifecycle controller, C-FFI bridge, and cross-platform examples for the [Ironside](https://github.com/yundu-ai/ironside) framework.

`ironside-ui` sits at **Layer 5** of the Ironside workspace architecture. It assembles and re-exports the lower layers (`ironside-reactivity`, `ironside-core`, `ironside-kernel`, `ironside-engine`, `ironside-widget` as `widget`, `ironside-platform`, `ironside-render-gpu`, `ironside-render-software`, `ironside-render-terminal`, `ironside-plugins`, `ironside-protocol` as `protocol`, `ironside-updater`, plus `ironside-debug` / `ironside-devtools` under `debug`) into a single ergonomic entry point for application developers and workspace examples.

> **Workspace status**: Currently marked `publish = false` as the workspace application facade and cross-platform examples package.

## Modules

| Module              | Feature             | Responsibilities                                                                                                                                                                         |
| ------------------- | ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `application`       | Always              | `Application`, `ApplicationStep`, `is_headless_environment`, and `run_window` ergonomic entry points                                                                                     |
| `desktop_host`      | Always (`WinitHost` via `desktop-winit`) | `WinitHost`, `DesktopWakeEvent`, `WindowRegistry`, `DesktopApp` on-demand redraw coordinator (`Runtime` + `LayoutTree(CosmicTextMeasurer)` + `SceneBuilder`), and `PreviewIpcBridge` (`debug`) |
| `inspector_overlay` | Always              | In-app `InspectorOverlay`, `InspectorSnapshot`, `InspectedNode`, `FrameStats`, and `request_inspector_overlay`                                                                           |
| `app_controller`    | `app-controller`    | `AppController`, `AppLifecycleState`, `SafeAreaInsets`, `MultiViewportPreviewRunner`, and `TouchPhase` exposing a controlled lifecycle boundary for Android, iOS, and HarmonyOS host shells |
| `mobile_bridge`     | `mobile-bridge`     | Opaque C-FFI `IronsideAppHandle` (`ironside_app_*`) plus touch and key mapping helpers for iOS, Android (`MotionEvent`), and HarmonyOS (`TouchType`)                                     |
| `todo_app`          | `todo-app`          | Platform-agnostic reference `TodoApp`, `TodoKernelApp`, `todo_default_kernel_config`, and `todo_view_overrides` shared across headless CLI/MCP, terminal, desktop GPU, and mobile shells |
| `flagship`          | `flagship`          | Cross-platform flagship reference application (`Daypulse`) showcasing adaptive layouts, semantic actions, and multi-surface sync                                                           |
| `gallery`           | `gallery`           | Interactive widget & semantic control gallery showcasing standard `ironside-widget` controls across themes and viewports                                                                 |
| `hot_reload`        | `hot-reload`        | Development-time state/view hot-reload coordination hooks                                                                                                                                |
| `plugin_bridge`     | `plugins`           | `KernelPluginBridge` connecting `ironside-plugins` host instances to `AgentKernel` capabilities and extension points                                                                     |
| `updater`           | `desktop-updater`   | Desktop auto-updater integration re-exporting and wiring `ironside-updater` (`desktop-updater-https` enables `rustls` HTTPS transport)                                                   |

## Examples

```bash
# Minimal component mounting example
cargo run -p ironside-ui --example hello-world --locked

# Agent-First headless CLI (JSON Schema Draft 2020-12 output)
cargo run -p ironside-ui --example todo-agent --locked -- --json observe

# MCP (JSON-RPC 2.0 stdio, 2026-07-28, backward-compatible with 2025-03-26) server backed by TodoKernelApp
cargo run -p ironside-ui --example todo-agent --locked -- --mcp-stdio

# Agent-First Todo attached to Terminal or Desktop GPU surfaces
cargo run -p ironside-ui --example todo-agent --locked -- --terminal
cargo run -p ironside-ui --example todo-agent --locked -- --gpu

# Interactive Terminal and Desktop GPU Todo List examples
cargo run -p ironside-ui --example todo-list --locked
cargo run -p ironside-ui --example todo-list-gpu --locked

# macOS hybrid rendering demo (wgpu + AppKit NSTextField Native View Island)
cargo run -p ironside-ui --example native-island-macos --locked

# Full-featured multi-surface applications (GPU multi-window + Terminal TUI + CLI + MCP)
# 1. Workspace Pilot: real codebase scanner, >500-line auditor, full-text search, Agent approval console
cargo run -p ironside-ui --example workspace-pilot --locked -- --root .
cargo run -p ironside-ui --example workspace-pilot --locked -- --json observe
cargo run -p ironside-ui --example workspace-pilot --locked -- --mcp-stdio

# 2. Task Runner: concurrent local subprocess pipeline orchestrator, streaming logs, HUD & recipe JSON
cargo run -p ironside-ui --example task-runner --locked -- --dir .
cargo run -p ironside-ui --example task-runner --locked -- --run-batch --concurrency 3
cargo run -p ironside-ui --example task-runner --locked -- --terminal

# 3. Log Studio: real log & Ironside Action Log NDJSON analyzer, Live Tail, JSON tree & postmortem export
cargo run -p ironside-ui --example log-studio --locked
cargo run -p ironside-ui --example log-studio --locked -- --stats
cargo run -p ironside-ui --example log-studio --locked -- --json observe
```

## Usage

```rust
use ironside_ui::*;

struct HelloWorld {
    count: Signal<usize>,
}

impl Component for HelloWorld {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text(format!("Count: {}", self.count.get())),
            WidgetNode::text("Hello, Ironside!"),
        ])
    }
}

let _app = Application::new().with_component(HelloWorld { count: signal(0) });
```

## Testing & Building Examples

```bash
# Run end-to-end integration tests (Agent Kernel, Terminal, GPU, Native Island, Mobile AppController)
cargo test -p ironside-ui --locked

# Build all examples
cargo build -p ironside-ui --examples --locked
```

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
