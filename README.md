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
├── foundation/       # 基础类型、几何、响应式
├── component/        # 组件定义、Widget Tree
├── runtime/          # UI Runtime、事件、调度
├── layout/           # 布局算法
├── styling/          # 样式、主题
├── render/           # Renderer 协议与实现
├── platform/         # 平台 Host、Window、Surface
└── plugin/           # 插件系统
```

## 快速开始

TODO: 添加示例代码

## 开发

```bash
# 检查整个 workspace
cargo check --workspace

# 运行所有测试
cargo test --workspace

# 格式化代码
cargo fmt --all
```

## 许可证

Apache License 2.0
