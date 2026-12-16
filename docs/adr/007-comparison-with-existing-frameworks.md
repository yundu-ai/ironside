# ADR-007: 与现有 Rust UI 框架对比分析

## 状态

已批准 - 2026-09-22

## 对比框架

| 框架   | 首发 | 主要特点                       | 代码行数 | Stars |
| ------ | ---- | ------------------------------ | -------- | ----- |
| Dioxus | 2021 | React-like, Web/Desktop/Mobile | ~200K    | 12K+  |
| slint  | 2020 | Declarative, Embedded focus    | ~150K    | 5K+   |
| egui   | 2019 | Immediate mode, Procedural     | ~80K     | 7K+   |

## 核心设计对比

### 1. 渲染架构

| 特性            | Ironside               | Dioxus          | slint           | egui           |
| --------------- | ---------------------- | --------------- | --------------- | -------------- |
| **渲染模式**    | Retained + Scene Graph | Retained + VDOM | Declarative     | Immediate      |
| **GPU 后端**    | wgpu (自绘)            | wgpu/webgpu     | OpenGL/Software | Immediate mode |
| **Native 控件** | 可选 (View Island)     | 不支持          | 不支持          | 不支持         |
| **终端支持**    | ✅ 一等公民            | ❌              | ❌              | ✅ (alacritty) |
| **跨平台渲染**  | 统一 Scene             | 多后端分支      | 多后端分支      | 自绘           |

### 2. 响应式系统

| 特性            | Ironside     | Dioxus       | slint      | egui      |
| --------------- | ------------ | ------------ | ---------- | --------- |
| **响应式类型**  | Signal-based | Signal-based | Properties | Callbacks |
| **异步支持**    | 内置         | 部分         | 有限       | 无        |
| **独立性**      | 完全独立     | 依赖框架     | 内置       | 内置      |
| **Send + Sync** | 可选         | 强制         | 强制       | N/A       |

### 3. 组件模型

| 特性         | Ironside   | Dioxus        | slint      | egui          |
| ------------ | ---------- | ------------- | ---------- | ------------- |
| **组件定义** | Rust trait | Rust function | .slint DSL | Rust function |
| **Props**    | Struct     | Struct        | Properties | Arguments     |
| **Message**  | Typed      | Typed         | Events     | Callbacks     |
| **状态管理** | 外部       | 内置          | 内置       | 外部          |

### 4. 布局系统

| 特性           | Ironside | Dioxus           | slint  | egui      |
| -------------- | -------- | ---------------- | ------ | --------- |
| **布局引擎**   | Taffy    | Flexbox (native) | Custom | Immediate |
| **约束求解**   | 显式     | 隐式             | 显式   | 无        |
| **自定义布局** | ✅ Trait | ❌               | ❌     | ✅        |

### 5. 插件系统

| 特性          | Ironside         | Dioxus | slint | egui |
| ------------- | ---------------- | ------ | ----- | ---- |
| **插件支持**  | ✅ 官方          | ❌     | ❌    | ❌   |
| **WASM 支持** | ✅ POC           | ❌     | ❌    | ❌   |
| **权限模型**  | Capability-based | N/A    | N/A   | N/A  |

## Ironside 的差异化优势

### 1. 多后端统一 Scene

```
Ironside: Component → Widget Tree → Layout → RenderScene → [GPU/Native/Terminal]
Dioxus: Component → VDOM → Platform-specific renderer
```

**优势：**

- 同一份 UI 定义可输出到不同后端
- 新增后端只需实现 Renderer trait
- 渲染逻辑与平台解耦

### 2. 终端作为一等公民

- 不是降级方案，而是独立目标平台
- 与 GPU/Native 并列的 Renderer 后端
- 统一的组件模型和布局系统

### 3. 独立的响应式基础设施

```rust
// ironside-reactivity 不依赖 ironside-ui
let signal = signal(0);
let read = signal.read();
let write = signal.write();
```

**优势：**

- 可在非 UI 场景使用（CLI、服务端）
- 更灵活的集成方式
- 更小的依赖树

### 4. 插件系统

- 官方支持的扩展机制
- Capability-based 安全模型
- 多种加载方式（Static/WASM/Native）

## 何时选择 Ironside

| 场景                   | 推荐框架     | 理由                         |
| ---------------------- | ------------ | ---------------------------- |
| Web + Desktop + Mobile | Dioxus       | 生态更成熟                   |
| 嵌入式/轻量级          | slint        | 体积小，启动快               |
| 快速原型/Dashboard     | egui         | 简单直接                     |
| **跨平台混合渲染**     | **Ironside** | **统一 Scene + 多后端**      |
| **TUI 应用**           | **Ironside** | **Terminal 一等公民**        |
| **需要插件扩展**       | **Ironside** | **官方插件系统**             |
| **响应式系统独立**     | **Ironside** | **ironside-reactivity 独立** |

## 何时不选择 Ironside

| 场景                   | 原因                 |
| ---------------------- | -------------------- |
| 需要 Web 技术栈        | Ironside 拒绝 Web    |
| 快速入门新手           | 生态较小，学习曲线陡 |
| 仅需简单 GUI           | Dioxus/egui 更直接   |
| 依赖大量第三方 UI 组件 | 生态还在建设中       |

## 实施优先级建议

### Phase 1 (MVP - 3个月)

1. ✅ Widget Tree + Runtime 基础架构
2. ✅ Layout Engine (Taffy)
3. ✅ Memory Renderer (验证架构)
4. Terminal Renderer (Cell-based)
5. ✅ Signal 响应式系统

### Phase 2 (桌面可用 - 6个月)

1. GPU Renderer (wgpu)
2. Windows/macOS/Linux 平台支持
3. 基础 Widget 库 (Button, Text, Container)
4. 主题系统

### Phase 3 (生产可用 - 12个月)

1. Native View Island (原生控件)
2. 插件系统 (Static + WASM)
3. 移动端 (Android/iOS)
4. 文本渲染 (ironside-text)

## 参考

- Dioxus: https://dioxuslabs.com
- slint: https://slint.rs
- egui: https://egui.rs
