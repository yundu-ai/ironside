<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/brand/ironside-logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/brand/ironside-logo-light.svg">
    <img alt="Ironside" src="docs/assets/brand/ironside-logo-light.svg" height="44">
  </picture>
</p>

# Ironside - Rust-first 跨平台 UI 框架

[English](README.md) | **简体中文**

Ironside 是一个 **Rust-first、无 Web 技术依赖、跨平台混合渲染 UI Framework**，面向桌面、移动端与终端，不依赖 HTML、CSS、DOM 或 WebView。

## 核心特性

- **Rust First**：核心组件、响应式状态、布局、事件均以 Rust 原生实现
- **No Web Runtime**：不依赖 HTML、CSS、DOM 或 WebView
- **Renderer Independent**：组件模型与 `RenderScene` 同具体 Renderer 解耦
- **GPU First + Native Island**：默认采用 GPU 自绘（`wgpu` + `cosmic-text`），按需通过 Native View Island 混合原生控件
- **Terminal Is First-class**：独立的 Terminal Cell Renderer 后端（`crossterm` + `CellBuffer`），而非降级兼容层
- **清晰分层模块化**：9 包扁平 Cargo Workspace，严格五层单向依赖
- **Plugin System**：正式的运行期插件协议、清单模型与生命周期宿主

## 目标平台

| 平台 | 状态 | Renderer |
|------|------|----------|
| Windows | Experimental | GPU / Native |
| macOS | Experimental | GPU / Native |
| Linux | Experimental | GPU / Native |
| Android | Experimental | GPU / Native |
| iOS | Experimental | GPU / Native |
| HarmonyOS | Experimental | GPU / ArkUI |
| Terminal | Experimental | Terminal Cell |

## 项目结构

按功能域组织的 9 包扁平 Cargo Workspace（五层单向依赖，详见 [.agents/rules/ironside-architecture.md](.agents/rules/ironside-architecture.md)）：

```text
crates/
├── reactivity/       # ironside-reactivity：独立零依赖响应式内核（Signal / Observer）
├── core/             # ironside-core：纯数据与协议内核（types / geometry / style / component / widget / scene / render / text / a11y）
├── engine/           # ironside-engine：核心引擎（runtime 调度重建、Taffy layout、Hit Test、SceneBuilder、memory_renderer）
├── platform/         # ironside-platform：平台宿主（winit、Window、Surface、Native View Island）
├── render-gpu/       # ironside-render-gpu：wgpu + cosmic-text GPU 自绘渲染后端
├── render-terminal/  # ironside-render-terminal：crossterm 独立终端 Cell 渲染后端
├── plugins/          # ironside-plugins：插件协议、清单模型与运行时宿主
├── ui/               # ironside-ui：应用开发者统一门面（DesktopHost / AppController / 示例）
└── xtask/            # ironside-xtask：内部维护与一键发版 CLI（cargo release）

platform-shells/      # Android / iOS / HarmonyOS 原生薄壳模板（对接 AppController）
```

## 快速开始

```bash
# 最小基础示例
cargo run -p ironside-ui --example hello-world

# 终端 Todo List（Terminal Renderer）
cargo run -p ironside-ui --example todo-list

# 桌面 GPU Todo List（wgpu + cosmic-text）
cargo run -p ironside-ui --example todo-list-gpu

# macOS 混合渲染示例（GPU + AppKit Native View Island）
cargo run -p ironside-ui --example native-island-macos
```

## 开发

CI 使用的完整质量门禁命令（本地可直接原样运行）：

```bash
# 格式检查
cargo fmt --all -- --check

# 全量 Clippy 检查（警告视为错误）
cargo clippy --workspace --all-targets --locked -- -D warnings

# 运行全部测试
cargo test --workspace --locked

# 校验全部示例编译
cargo build -p ironside-ui --examples --locked

# 校验可发布 crate 的打包结果
cargo publish --workspace --dry-run --locked
```

## 发布

发布通过本地一键 CLI（`cargo release`，由 `crates/xtask` 提供）与 GitHub Actions（`.github/workflows/release.yml`）协同执行。当前自动发布 **6 个核心 crate**（`ironside-reactivity`、`ironside-core`、`ironside-engine`、`ironside-platform`、`ironside-render-gpu`、`ironside-render-terminal`），内部工具与门面/占位 crate 均通过 `publish = false` 自动跳过。

```bash
# 1. 本地演练（自动改版本、同步 Cargo.lock、跑完全量门禁与打包干跑，结束后自动还原）
cargo release 0.3.2 --dry-run

# 2. 一键正式发布（改版本 → 全量门禁 → commit → 打 v0.3.2 Tag → 推送触发 GitHub Actions）
cargo release 0.3.2 --push
```

完整的首次 Token / Environment 配置、可发布 crate 清单与常见问题见 [docs/RELEASE.md](docs/RELEASE.md)。

## 文档导航

- [README.md](README.md)：英文版 README（默认）
- [.agents/rules/ironside-architecture.md](.agents/rules/ironside-architecture.md)：9 包扁平架构、依赖分层与编码规范
- [GLOSSARY.md](GLOSSARY.md)：核心领域术语表（权威定义）/ [docs/glossary.md](docs/glossary.md)（英文速查）
- [docs/RELEASE.md](docs/RELEASE.md)：发版流程与一键 CLI 使用指南
- [docs/adr/](docs/adr/)：架构决策记录（ADR-001 ~ ADR-0012）

## 许可证

Apache License 2.0
