# ironside-ui

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 框架的应用门面、桌面 GPU 宿主、移动端生命周期控制器、C-FFI 桥接层以及跨端示例集合。

`ironside-ui` 位于 Ironside 工作区架构的**第 5 层**，统一装配并重新导出下层能力（`ironside-reactivity`、`ironside-core`、`ironside-kernel`、`ironside-engine`、`ironside-platform`、`ironside-render-gpu`、`ironside-render-terminal`、`ironside-plugins` 以及以 `protocol` 导出的 `ironside-protocol`），为应用开发者与跨端示例提供单一入口。

> **工作区状态**：当前作为工作区应用门面与示例包通过 `publish = false` 保持内部使用。

## 模块概览

| 模块             | 职责                                                                                                                                                      |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `desktop_host`   | `WinitHost`、`DesktopWakeEvent` 与零窗口依赖的 `DesktopApp` 按需重绘协调器（串联 `Runtime`、`LayoutTree(CosmicTextMeasurer)` 与 `SceneBuilder`）          |
| `app_controller` | `AppController`、`AppLifecycleState` 与 `TouchPhase`，面向 Android、iOS 与 HarmonyOS 原生宿主壳暴露受控生命周期边界                                       |
| `mobile_bridge`  | 面向 iOS / C-FFI 的不透明句柄 `IronsideAppHandle`（`ironside_app_*`），以及 Android（`MotionEvent`）与 HarmonyOS（`TouchType`）输入映射函数               |
| `todo_app`       | 平台无关的参考实现 `TodoApp`、`TodoKernelApp`、`todo_default_kernel_config` 与 `todo_view_overrides`，同时复用于无头 CLI/MCP、终端、桌面 GPU 与移动端宿主 |

## 运行示例

```bash
# 最小组件挂载示例
cargo run -p ironside-ui --example hello-world --locked

# Agent-First 无头 CLI 观测（JSON Schema Draft 2020-12 输出）
cargo run -p ironside-ui --example todo-agent --locked -- --json observe

# 基于 TodoKernelApp 的 MCP（JSON-RPC 2.0 stdio，2025-03-26）服务端
cargo run -p ironside-ui --example todo-agent --locked -- --mcp-stdio

# 将 Agent-First Todo 附着到终端或桌面 GPU 渲染面
cargo run -p ironside-ui --example todo-agent --locked -- --terminal
cargo run -p ironside-ui --example todo-agent --locked -- --gpu

# 交互式终端与桌面 GPU Todo List 示例
cargo run -p ironside-ui --example todo-list --locked
cargo run -p ironside-ui --example todo-list-gpu --locked

# macOS 混合渲染示例（wgpu + AppKit NSTextField Native View Island）
cargo run -p ironside-ui --example native-island-macos --locked
```

## 使用示例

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

## 测试与构建示例

```bash
# 运行端到端集成测试（Agent Kernel、Terminal、GPU、Native Island、Mobile AppController）
cargo test -p ironside-ui --locked

# 构建全部示例
cargo build -p ironside-ui --examples --locked
```

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
