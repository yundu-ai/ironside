# ironside-ui

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 框架的应用门面、桌面 GPU 宿主、移动端生命周期控制器、C-FFI 桥接层以及跨端示例集合。

`ironside-ui` 位于 Ironside 工作区架构的**第 5 层**，统一装配并重新导出下层能力（`ironside-reactivity`、`ironside-core`、`ironside-kernel`、`ironside-engine`、以 `widget` 导出的 `ironside-widget`、`ironside-platform`、`ironside-render-gpu`、`ironside-render-software`、`ironside-render-terminal`、`ironside-plugins`、以 `protocol` 导出的 `ironside-protocol`、`ironside-updater`，以及 `debug` feature 下的 `ironside-debug` / `ironside-devtools`），为应用开发者与跨端示例提供单一入口。

> **工作区状态**：当前作为工作区应用门面与示例包通过 `publish = false` 保持内部使用。

## 模块概览

| 模块                | Feature                                 | 职责                                                                                                                                                                      |
| ------------------- | --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `application`       | 始终启用                                | `Application`、`ApplicationStep`、`is_headless_environment` 与 `run_window` 应用入口                                                                                      |
| `desktop_host`      | 始终启用（`WinitHost` 由 `desktop-winit` 控制） | `WinitHost`、`DesktopWakeEvent`、`WindowRegistry`、零窗口依赖的 `DesktopApp` 按需重绘协调器（串联 `Runtime`、`LayoutTree(CosmicTextMeasurer)` 与 `SceneBuilder`）及 `PreviewIpcBridge`（`debug`） |
| `inspector_overlay` | 始终启用                                | 应用内嵌 `InspectorOverlay`、`InspectorSnapshot`、`InspectedNode`、`FrameStats` 与 `request_inspector_overlay`                                                            |
| `app_controller`    | `app-controller`                        | `AppController`、`AppLifecycleState`、`SafeAreaInsets`、`MultiViewportPreviewRunner` 与 `TouchPhase`，面向 Android、iOS 与 HarmonyOS 原生宿主壳暴露受控生命周期边界       |
| `mobile_bridge`     | `mobile-bridge`                         | 面向 iOS / C-FFI 的不透明句柄 `IronsideAppHandle`（`ironside_app_*`），以及 Android（`MotionEvent`）与 HarmonyOS（`TouchType`）输入映射函数                               |
| `todo_app`          | `todo-app`                              | 平台无关的参考实现 `TodoApp`、`TodoKernelApp`、`todo_default_kernel_config` 与 `todo_view_overrides`，同时复用于无头 CLI/MCP、终端、桌面 GPU 与移动端宿主                 |
| `flagship`          | `flagship`                              | 跨端旗舰参考应用（`Daypulse`），演示自适应布局、语义动作与多端状态同步                                                                                                    |
| `gallery`           | `gallery`                               | 交互式控件与语义组件画廊，集中展示 `ironside-widget` 标准控件在不同主题与视口下的表现                                                                                     |
| `hot_reload`        | `hot-reload`                            | 开发期状态与视图热重载协调钩子                                                                                                                                            |
| `plugin_bridge`     | `plugins`                               | `KernelPluginBridge`，将 `ironside-plugins` 插件宿主实例接入 `AgentKernel` 权限策略与扩展点                                                                               |
| `updater`           | `desktop-updater`                       | 桌面自动更新集成层，桥接并重导出 `ironside-updater`（开启 `desktop-updater-https` 启用 `rustls` HTTPS 传输）                                                              |

## 运行示例

```bash
# 最小组件挂载示例
cargo run -p ironside-ui --example hello-world --locked

# Agent-First 无头 CLI 观测（JSON Schema Draft 2020-12 输出）
cargo run -p ironside-ui --example todo-agent --locked -- --json observe

# 基于 TodoKernelApp 的 MCP（JSON-RPC 2.0 stdio，2026-07-28，兼容 2025-03-26）服务端
cargo run -p ironside-ui --example todo-agent --locked -- --mcp-stdio

# 将 Agent-First Todo 附着到终端或桌面 GPU 渲染面
cargo run -p ironside-ui --example todo-agent --locked -- --terminal
cargo run -p ironside-ui --example todo-agent --locked -- --gpu

# 交互式终端与桌面 GPU Todo List 示例
cargo run -p ironside-ui --example todo-list --locked
cargo run -p ironside-ui --example todo-list-gpu --locked

# macOS 混合渲染示例（wgpu + AppKit NSTextField Native View Island）
cargo run -p ironside-ui --example native-island-macos --locked

# 完整实用级多端应用（多窗口 GPU 桌面 + 终端 TUI + 无头 CLI + MCP 协作 + 审批闭环）
# 1. Workspace Pilot：真实代码库扫描、语言体量占比、>500行规范巡检、全文检索与 Agent 审批工作台
cargo run -p ironside-ui --example workspace-pilot --locked -- --root .
cargo run -p ironside-ui --example workspace-pilot --locked -- --json observe
cargo run -p ironside-ui --example workspace-pilot --locked -- --mcp-stdio

# 2. Task Runner：多并发真实子进程流水线编排器、实时流式日志、独立日志/悬浮进度子窗与配方导入导出
cargo run -p ironside-ui --example task-runner --locked -- --dir .
cargo run -p ironside-ui --example task-runner --locked -- --run-batch --concurrency 3
cargo run -p ironside-ui --example task-runner --locked -- --terminal

# 3. Log Studio：真实日志与 Ironside Action Log NDJSON 解析、Live Tail 跟踪、JSON 字段树与事故复盘报告
cargo run -p ironside-ui --example log-studio --locked
cargo run -p ironside-ui --example log-studio --locked -- --stats
cargo run -p ironside-ui --example log-studio --locked -- --json observe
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
