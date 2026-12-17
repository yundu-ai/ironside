<p style="text-align: center;">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/brand/ironside-logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/brand/ironside-logo-light.svg">
    <img alt="Ironside" src="docs/assets/brand/ironside-logo-light.svg" height="44">
  </picture>
</p>

# Ironside - 面向人类与 AI Agent 的 Rust-first 跨平台框架

[English](README.md) | **简体中文**

Ironside 是一个**面向人类与 AI Agent 双主体的 Rust-first 跨平台应用与混合渲染框架**，覆盖无头自动化、终端、桌面与移动端，官方核心与渲染器不依赖 HTML、CSS、DOM 或 WebView。

## 核心特性

- **Agent-First 无头内核**：模型无关、Sans-I/O 确定性 `Agent Kernel`（`ironside-kernel`），原生提供 `KernelApp`、类型化 `Action` 管线、乐观并发（`Revision`）、`EditLease`、默认拒绝 `Capability`、挂起审批 `Approval` 与可回放 `Action Log`
- **统一语义树（Semantic Tree）**：单一语义真相源（稳定 `SemanticKey` 路径 + 8 大标准语义族），统一服务 AI Agent 观测、无头自动化、终端降级与无障碍树投影
- **权威规范协议适配**：独立的 `ironside-protocol` 层承载 JSON Schema Draft 2020-12 契约校验、JSON-RPC 2.0 / MCP（`2025-03-26`）stdio 适配器以及标准化无头 CLI（`--json` + POSIX 退出码）
- **Rust First & No Web Runtime**：核心组件、响应式状态、Taffy 布局与事件分发均以 Rust 原生实现，零 HTML、CSS、DOM 或 WebView 依赖
- **Renderer Independent**：组件模型、语义默认渲染映射面与 `RenderScene` 同具体 Renderer 解耦
- **GPU First + Native Island**：默认采用 GPU 自绘（`wgpu` + `cosmic-text`），按需通过 Native View Island 混合原生控件
- **Terminal Is First-class**：独立的 Terminal Cell Renderer 后端（`crossterm` + `CellBuffer`），支持外部异步唤醒同步
- **清晰分层模块化**：13 包扁平 Cargo Workspace，严格五层单向依赖
- **Plugin System**：正式的运行期插件协议、清单模型与统一的默认拒绝 `Capability` 治理

## 目标平台

| 平台                 | 状态         | Renderer                        |
| -------------------- | ------------ | ------------------------------- |
| Headless / CLI / MCP | Experimental | Agent Kernel + Protocol Adapter |
| Windows              | Experimental | GPU / Native                    |
| macOS                | Experimental | GPU / Native                    |
| Linux                | Experimental | GPU / Native                    |
| Android              | Experimental | GPU / Native                    |
| iOS                  | Experimental | GPU / Native                    |
| HarmonyOS            | Experimental | GPU / ArkUI                     |
| Terminal             | Experimental | Terminal Cell                   |

## 项目结构

按功能域组织的 13 包扁平 Cargo Workspace（五层单向依赖，详见 [.agents/rules/ironside-architecture.md](.agents/rules/ironside-architecture.md)）：

```text
crates/
├── reactivity/       # 第 1 层 · ironside-reactivity：独立零依赖响应式内核（Signal / Observer）
├── core/             # 第 2 层 · ironside-core：纯数据与协议内核（types / geometry / style / component / widget / scene / render / text / a11y / semantic / agent）
├── kernel/           # 第 3 层 · ironside-kernel：Sans-I/O 无头 Agent Kernel、Semantic Tree、Action/Revision/EditLease/Capability/Approval/Action Log
├── engine/           # 第 3 层 · ironside-engine：核心引擎（runtime、Taffy layout、Hit Test、SceneBuilder、memory_renderer）
├── platform/         # 第 4 层 · ironside-platform：平台宿主（winit、Window、Surface、Native View Island）
├── render-gpu/       # 第 4 层 · ironside-render-gpu：wgpu + cosmic-text GPU 自绘渲染后端
├── render-terminal/  # 第 4 层 · ironside-render-terminal：crossterm 独立终端 Cell 渲染后端
├── widget/           # 第 4 层 · ironside-widget：标准 UI 控件库与 Semantic Tree 默认渲染映射（semantic_surface）
├── widget-macros/    # 第 4 层 · ironside-widget-macros：声明式界面过程宏（仅编译期依赖）
├── plugins/          # 第 4 层 · ironside-plugins：插件协议、清单模型与统一 Capability 运行时
├── protocol/         # 第 4 层 · ironside-protocol：JSON Schema Draft 2020-12 校验、JSON-RPC 2.0 / MCP 适配与无头 CLI
├── ui/               # 第 5 层 · ironside-ui：应用开发者统一门面（DesktopHost / AppController / TodoKernelApp / 示例）
└── xtask/            # 第 5 层 · ironside-xtask：内部维护与一键发版 CLI（cargo release）

platform-shells/      # Android / iOS / HarmonyOS 原生薄壳模板（对接 AppController）
```

## 快速开始

```bash
# 最小基础示例
cargo run -p ironside-ui --example hello-world

# Agent-First 无头 CLI 观测（输出受 JSON Schema Draft 2020-12 约束的 JSON）
cargo run -p ironside-ui --example todo-agent -- --json observe

# 启动标准 MCP（JSON-RPC 2.0 stdio）服务端对接 TodoKernelApp
cargo run -p ironside-ui --example todo-agent -- --mcp-stdio

# 将同一 AgentKernel 附着到终端或桌面 GPU 协同渲染面
cargo run -p ironside-ui --example todo-agent -- --terminal
cargo run -p ironside-ui --example todo-agent -- --gpu

# 终端 / 桌面 GPU Todo List 示例
cargo run -p ironside-ui --example todo-list
cargo run -p ironside-ui --example todo-list-gpu

# macOS 混合渲染示例（GPU + AppKit Native View Island）
cargo run -p ironside-ui --example native-island-macos
```

## 开发

CI 使用的完整质量门禁命令（本地可直接原样运行）：

```bash
# 格式检查
cargo fmt --all -- --check

# 全量与跨平台目标 Clippy 检查（警告视为错误）
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings

# 运行全部测试
cargo test --workspace --locked

# 校验全部示例编译
cargo build -p ironside-ui --examples --locked

# 校验可发布 crate 的打包结果
cargo publish --workspace --dry-run --locked
```

## 发布

发布通过本地一键 CLI（`cargo release`，由 `crates/xtask` 提供）与 GitHub Actions（`.github/workflows/release.yml`）协同执行。当前自动发布 **10 个核心 crate**（`ironside-reactivity`、`ironside-core`、`ironside-kernel`、`ironside-engine`、`ironside-platform`、`ironside-render-gpu`、`ironside-render-terminal`、`ironside-widget-macros`、`ironside-widget`、`ironside-protocol`），内部工具与门面/占位 crate（`ironside-plugins`、`ironside-ui`、`ironside-xtask`）均通过 `publish = false` 自动跳过。

```bash
# 1. 本地演练（自动改版本、同步 Cargo.lock、跑完全量门禁与打包干跑，结束后自动还原）
cargo release 0.4.1 --dry-run

# 2. 一键正式发布（改版本 → 全量门禁 → commit → 打 v0.4.1 Tag → 推送触发 GitHub Actions）
cargo release 0.4.1 --push
```

完整的首次 Token / Environment 配置、可发布 crate 清单与常见问题见 [docs/RELEASE.md](docs/RELEASE.md)。

## 文档导航

- [README.md](README.md)：英文版 README（默认）
- [.agents/rules/ironside-architecture.md](.agents/rules/ironside-architecture.md)：13 包扁平架构、依赖分层与编码规范
- [GLOSSARY.md](GLOSSARY.md)：核心领域术语表（权威定义）/ [docs/glossary.md](docs/glossary.md)（英文速查）
- [docs/RELEASE.md](docs/RELEASE.md)：发版流程与一键 CLI 使用指南
- [docs/adr/](docs/adr/)：架构决策记录（ADR-001 ~ ADR-0014）

## 许可证

Apache License 2.0
