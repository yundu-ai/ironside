# ironside-ui

**English** | [简体中文](README.zh-CN.md)

Unified application facade, desktop GPU host, mobile lifecycle controller, C-FFI bridge, and cross-platform examples for the [Ironside](https://github.com/yundu-ai/ironside) framework.

`ironside-ui` sits at **Layer 5** of the Ironside workspace architecture. It assembles and re-exports the lower layers (`ironside-reactivity`, `ironside-core`, `ironside-kernel`, `ironside-engine`, `ironside-platform`, `ironside-render-gpu`, `ironside-render-terminal`, `ironside-plugins`, and `ironside-protocol` as `protocol`) into a single ergonomic entry point for application developers and workspace examples.

> **Workspace status**: Currently marked `publish = false` as the workspace application facade and cross-platform examples package.

## Modules

| Module           | Responsibilities                                                                                                                                                                         |
| ---------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `desktop_host`   | `WinitHost`, `DesktopWakeEvent`, and zero-window `DesktopApp` on-demand redraw coordinator (`Runtime` + `LayoutTree(CosmicTextMeasurer)` + `SceneBuilder`)                               |
| `app_controller` | `AppController`, `AppLifecycleState`, and `TouchPhase` exposing a controlled lifecycle boundary for Android, iOS, and HarmonyOS host shells                                              |
| `mobile_bridge`  | Opaque C-FFI `IronsideAppHandle` (`ironside_app_*`) plus touch and key mapping helpers for iOS, Android (`MotionEvent`), and HarmonyOS (`TouchType`)                                     |
| `todo_app`       | Platform-agnostic reference `TodoApp`, `TodoKernelApp`, `todo_default_kernel_config`, and `todo_view_overrides` shared across headless CLI/MCP, terminal, desktop GPU, and mobile shells |

## Examples

```bash
# Minimal component mounting example
cargo run -p ironside-ui --example hello-world --locked

# Agent-First headless CLI (JSON Schema Draft 2020-12 output)
cargo run -p ironside-ui --example todo-agent --locked -- --json observe

# MCP (JSON-RPC 2.0 stdio, 2025-03-26) server backed by TodoKernelApp
cargo run -p ironside-ui --example todo-agent --locked -- --mcp-stdio

# Agent-First Todo attached to Terminal or Desktop GPU surfaces
cargo run -p ironside-ui --example todo-agent --locked -- --terminal
cargo run -p ironside-ui --example todo-agent --locked -- --gpu

# Interactive Terminal and Desktop GPU Todo List examples
cargo run -p ironside-ui --example todo-list --locked
cargo run -p ironside-ui --example todo-list-gpu --locked

# macOS hybrid rendering demo (wgpu + AppKit NSTextField Native View Island)
cargo run -p ironside-ui --example native-island-macos --locked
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
