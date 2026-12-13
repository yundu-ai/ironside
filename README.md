# Ironside - Rust-first 跨平台 UI 框架

Ironside 是一个 **Rust-first、无 Web 技术依赖、跨平台混合渲染 UI Framework**。

## 核心特性

- **Rust First**：核心组件、状态、布局、事件以 Rust 实现
- **No Web Runtime**：不依赖 HTML、CSS、DOM 或 WebView
- **Renderer Independent**：组件模型与具体 Renderer 解耦
- **GPU First**：默认采用 GPU 自绘，可选原生控件
- **Terminal Is First-class**：独立的 Terminal Renderer 后端
- **Modular**：模块化设计，基础 Crate 可独立使用
- **Plugin System**：正式的运行期插件系统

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

```
crates/
├── foundation/       # 基础类型、几何、独立响应式系统
├── component/        # 组件定义与 Widget Tree 模型
├── runtime/          # UI Runtime、事件与调度
├── layout/           # 布局算法
├── styling/          # 样式与主题
├── text/             # 文本排版与编辑
├── render/           # RenderScene 与 Renderer 协议及后端实现
├── platform/         # 平台 Host、Window、Surface
├── accessibility/    # 无障碍语义树
├── plugin/           # 插件协议、清单与运行时
└── facade/           # 应用开发者统一入口（ironside-ui 与示例）
```

## 快速开始

```bash
cargo run -p ironside-ui --example hello-world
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

# 校验可发布 crate 的打包结果
cargo publish --workspace --dry-run --locked
```

## 发布

发布通过 GitHub Actions（`.github/workflows/release.yml`）执行，当前首批对外发布 POC-1 的 5 个核心 crate（`ironside-types`、`ironside-reactivity`、`ironside-component`、`ironside-widget`、`ironside-runtime`），其余骨架 crate 均已标记 `publish = false`。

1. 在 GitHub 仓库的 `Settings -> Environments` 创建受保护环境 `release`（建议开启人工审批），并配置 `CARGO_REGISTRY_TOKEN` Secret（或后续切换为 crates.io Trusted Publishing OIDC）。
2. 更新根 `Cargo.toml` 中 `[workspace.package].version` 与 `[workspace.dependencies]` 中内部 crate 的版本号，运行 `cargo test --workspace` 更新 `Cargo.lock` 并提交。
3. 推送与版本号一致的 Tag（例如 `git tag -a v0.2.0 -m "v0.2.0" && git push origin v0.2.0`），流水线将自动复跑全量门禁、按拓扑序发布到 crates.io 并创建 GitHub Release。

## 许可证

Apache License 2.0
