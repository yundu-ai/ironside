# Ironside Ecosystem Governance & Architecture Plan

> **文档状态：** Draft（历史架构蓝图参考）\
> **现行结构说明（2026-12）：** 仓库实际 Cargo Workspace 已按 [ADR-0012](adr/0012-flat-workspace-consolidation.md) 收敛为 **9 个按功能域划分的扁平 Crate**（五层单向依赖）；最新现行目录与依赖规则以 [.agents/rules/ironside-architecture.md](../.agents/rules/ironside-architecture.md) 与 [README.md](../README.md) 为准。本文保留作为长期生态愿景与治理参考。\
> **版本：** 0.3.0\
> **项目代号：** Ironside\
> **许可证：** Apache License 2.0\
> **仓库策略：** Monorepo + Cargo Workspace + 独立 Crate 发布\
> **适用范围：** Ironside 官方核心项目及其社区扩展

---

## 1. 项目定位

Ironside 是一个 **Rust-first、无 Web 技术依赖、跨平台混合渲染 UI Framework、可插拔扩展平台与模块化 UI 基础设施生态**。它为桌面、移动设备和终端提供统一的组件模型、UI Runtime、布局系统、样式系统、事件系统和基础设施，并允许应用按需选择 GPU 自绘或平台原生控件。

Ironside 的跨平台不是“在每个平台嵌入一个 WebView”，也不是把 HTML/CSS/DOM 换一种 Rust 写法。Ironside 必须拥有自己的 UI 抽象、布局模型、渲染场景和运行时。Rust 是核心实现语言；平台专属代码只负责窗口、Surface、输入法、系统控件和操作系统能力的必要桥接。

Ironside 不应只是一个封闭的 UI 框架。其基础模块应具备独立使用价值，使其他 Rust 项目、UI 框架、应用和工具能够按需采用其中的能力。同时，Ironside 应提供正式、版本化且具备权限边界的插件系统，让应用和第三方开发者能够在不修改 Ironside 核心的情况下扩展功能。

### 1.1 官方目标环境

| 环境类别 | 目标平台       | 主要 Host / 系统接入                           | 默认呈现策略                          |
| -------- | -------------- | ---------------------------------------------- | ------------------------------------- |
| Desktop  | Windows        | Rust + Win32 / 必要平台绑定                    | GPU 自绘，可选原生控件                |
| Desktop  | macOS          | Rust + AppKit / Objective-C 桥接               | GPU 自绘，可选原生控件                |
| Desktop  | Linux          | Rust + Wayland / X11                           | GPU 自绘，可选 GTK 等原生控件         |
| Mobile   | Android        | Rust + NDK / JNI 或必要 Java/Kotlin 桥接       | GPU 自绘，可选 Android Views          |
| Mobile   | iOS            | Rust + UIKit / Objective-C 或 Swift 桥接       | GPU 自绘，可选 UIKit 控件             |
| Mobile   | HarmonyOS      | Rust + NAPI / FFI，最小必要 ArkTS / ArkUI 胶水 | GPU 自绘与 ArkUI 原生控件，按能力验证 |
| Terminal | Terminal / TUI | 终端输入输出与事件接口                         | Terminal Cell Renderer                |

Ironside 的核心组件、状态管理、布局模型、事件语义和业务逻辑以 Rust 实现。HarmonyOS 可以使用最小必要的 ArkTS / ArkUI 胶水连接系统能力，但不应将核心 UI 逻辑迁移到 ArkTS。

目标平台不等于已正式支持平台。每个平台必须按 Host、Renderer、输入法、无障碍、生命周期和真实设备验证情况分别标注 Experimental、Preview 或 Stable。

### 1.2 明确不支持的官方目标与技术红线

以下方向不属于 Ironside 官方项目的目标范围：

- Static Site Generation（静态站点生成）。
- Server-Side Rendering（SSR）。
- Web Hydration。
- 以浏览器 DOM 为目标的 Web UI Renderer。
- 将 Ironside 定位为 React、Vue 等 Web 框架的替代品。
- 将 WebView、Chromium、WebKit 或 WebView2 作为桌面/移动 UI 的承载运行时。

**Ironside UI 核心及官方平台 Renderer 禁止依赖 HTML、CSS、DOM 和 WebView。** 不得通过隐藏的 WebView、HTML 模板、CSS-in-Rust 转译或浏览器运行时实现官方 UI。

文档网站、项目官网等独立项目可以使用 Web 技术，但不得将其实现混入 Ironside UI Runtime、组件系统或官方应用运行时。插件沙箱可以评估 WebAssembly / WASI 作为通用字节码执行技术；这不等于引入浏览器或 Web UI Runtime。插件不得使用 DOM、浏览器 API、HTML 或 CSS 作为 Ironside UI 的实现基础。

底层独立 Crate 不应被人为限制为只能用于 Ironside 官方目标环境；第三方可以自行探索其他用途。但 Ironside 官方不承诺为上述 Web 输出场景提供实现、兼容性或维护支持。

### 1.3 核心设计原则

1. **Rust First**：核心组件、状态、布局、事件和业务逻辑使用 Rust；平台胶水保持最小化。
2. **No Web Runtime**：官方 UI 不依赖 HTML、CSS、DOM、WebView 或浏览器引擎。
3. **Renderer Independent**：组件模型、布局结果和运行时不绑定具体 Renderer。
4. **Platform Abstraction**：平台能力通过 Host / Platform Adapter 暴露，平台专属类型不得泄漏到通用 API。
5. **GPU First, Native Optional**：默认采用 GPU 自绘；在明确边界内允许真实平台原生控件。
6. **Terminal Is First-class**：Terminal 是独立目标后端，不是桌面 Renderer 的降级模拟。
7. **Modular by Design**：模块边界清晰，职责单一。
8. **Independent by Default**：基础 Crate 尽可能独立使用。
9. **Optional Integration**：框架集成通过可选依赖、Adapter 或 Feature 实现。
10. **Stable Public API**：公共 API 遵循语义化版本规范。
11. **Capability-driven**：通过能力协商和明确的回退策略处理平台差异，不假设所有平台能力完全一致。
12. **Plugin First-class**：插件拥有正式的 API、生命周期、版本兼容、能力声明、权限授予和故障隔离机制。
13. **Community Driven**：通过公开 RFC、Issue、PR 和讨论进行治理。

---

## 2. GitHub 仓库与组织策略

### 2.1 核心仓库采用 Monorepo

Ironside 官方核心项目采用一个 GitHub Monorepo，使用 Cargo Workspace
管理多个 Crate。

Monorepo 解决的是源代码协作、跨模块修改、统一 CI
和集成测试问题；它不意味着 Crate 之间必须互相依赖，也不意味着所有 Crate
必须作为一个整体发布。

建议组织结构：

```text
ironside-rs/
├── ironside/                 # 核心 Monorepo
├── ironside-website/         # 官网（可后续建立）
├── ironside-book/            # 使用手册与开发指南（可后续建立）
├── ironside-rfcs/            # 架构与 API 提案
└── awesome-ironside/         # 社区资源索引（可后续建立）
```

初期只需要建立 `ironside`
核心仓库。其他仓库应在确实有独立维护需求时再创建，避免过早增加治理成本。

### 2.2 核心 Monorepo 内部结构

建议采用按领域分组、按 Crate 划分发布单元的结构。以下是长期目标结构，不要求早期一次性创建所有 Crate：

```text
ironside/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── README.md
├── CONTRIBUTING.md
├── CODE_OF_CONDUCT.md
├── SECURITY.md
├── LICENSE
├── crates/
│   ├── foundation/
│   │   ├── ironside-types/             # 基础类型、ID、错误与通用值
│   │   ├── ironside-geometry/          # Point / Size / Rect / Transform
│   │   ├── ironside-core/              # 核心协议与基础抽象，不做大杂烩
│   │   ├── ironside-assets/            # 图片、图标等资源模型
│   │   └── ironside-reactivity/        # 独立响应式基础设施
│   ├── component/
│   │   ├── ironside-component/         # 组件定义、属性与组合协议
│   │   ├── ironside-widget/            # Widget Tree 与节点模型
│   │   └── ironside-lifecycle/         # 组件生命周期
│   ├── runtime/
│   │   ├── ironside-runtime/           # UI Runtime 协调
│   │   ├── ironside-scheduler/         # 更新与帧调度
│   │   ├── ironside-events/            # 统一事件模型与分发
│   │   └── ironside-focus/             # 焦点与导航
│   ├── layout/
│   │   ├── ironside-layout/            # 布局协议、约束与缓存
│   │   └── ironside-layout-*           # 可按独立算法边界拆分
│   ├── styling/
│   │   ├── ironside-style/             # Rust 样式类型与状态样式
│   │   ├── ironside-theme/             # Theme / Design Tokens
│   │   └── ironside-animation/         # 动画与过渡
│   ├── graphics/
│   │   ├── ironside-scene/             # Renderer-independent RenderScene
│   │   ├── ironside-paint/             # 绘制原语与绘制记录
│   │   ├── ironside-graphics/          # 图形资源与通用图形能力
│   │   └── ironside-gpu/               # GPU 资源与设备抽象（如确有边界）
│   ├── text/
│   │   ├── ironside-text/              # 排版、字体回退、文本测量
│   │   └── ironside-text-input/        # 编辑模型、选择、IME 协议
│   ├── render/
│   │   ├── ironside-render/            # Renderer 协议与能力描述
│   │   ├── ironside-render-gpu/        # GPU 自绘后端
│   │   ├── ironside-render-native/     # 原生控件后端 / Native View Island
│   │   └── ironside-render-terminal/   # Terminal Cell 后端
│   ├── platform/
│   │   ├── ironside-platform/          # 平台 Host、Window、Surface 等协议
│   │   ├── ironside-platform-windows/
│   │   ├── ironside-platform-macos/
│   │   ├── ironside-platform-linux/
│   │   ├── ironside-platform-android/
│   │   ├── ironside-platform-ios/
│   │   └── ironside-platform-harmony/
│   ├── accessibility/
│   │   ├── ironside-a11y/              # 无障碍语义模型
│   │   └── ironside-a11y-platform/     # 平台语义桥接
│   ├── plugin/
│   │   ├── ironside-plugin-api/        # 版本化、最小化的插件宿主协议
│   │   ├── ironside-plugin-sdk/        # 插件开发辅助 API / 宏（可选）
│   │   ├── ironside-plugin-runtime/    # 插件发现、解析、生命周期与注册表
│   │   ├── ironside-plugin-manifest/  # 插件清单、版本与依赖模型
│   │   ├── ironside-plugin-wasm/       # WASM 沙箱加载器（可选，POC 后决定）
│   │   └── ironside-plugin-native/     # 可信原生插件加载器（可选，POC 后决定）
│   ├── widgets/
│   │   ├── ironside-widgets/           # 常用组件组合入口
│   │   └── ironside-controls/          # Button / Input 等控件
│   └── ironside-ui/                    # 应用开发者的统一入口
├── platforms/                        # 必要的原生工程与桥接代码
│   ├── windows/ ├── macos/ ├── linux/
│   ├── android/ ├── ios/ └── harmony/
├── plugins/                          # 仓库内置 / 示例插件（不是核心 Crate）
├── examples/
├── integration-tests/
├── benchmarks/
├── docs/
├── tools/
└── rfcs/
```

目录只是组织方式，不代表每个目录都必须独立成为 Crate。只有当模块有明确 API、独立测试价值、独立依赖边界或独立发布需求时，才拆成 Crate。避免为了“看起来完整”而过度拆分。

### 2.3 何时拆分独立 Git 仓库

默认留在
Monorepo。只有出现以下情况之一，才考虑把某个模块迁移到独立仓库：

- 模块拥有独立的维护团队和发布节奏。
- 模块被大量非 Ironside 项目使用，需要独立治理。
- 模块的 CI、平台矩阵或发布流程与主仓库明显不同。
- 模块需要独立的安全响应或合规流程。
- 仓库规模或协作权限已经成为实际瓶颈。

迁移 Git 仓库不应改变 Crate 的名称、公共 API 或 crates.io
包名。仓库位置不是包身份。

---

## 3. Crate 设计与依赖规范

### 3.1 Crate 是生态边界

每个 Crate 都应具备：

- 明确的职责和边界。
- 独立的 `Cargo.toml`。
- 独立的文档和测试。
- 明确的公共 API。
- 自己的依赖清单。
- 可独立构建和发布的能力（若其定位为公开发布包）。

不要仅为了目录整齐而拆分
Crate。若两个模块总是一起变化、没有独立使用价值，且拆分会增加复杂度，可以先放在同一个
Crate 中。

### 3.2 推荐依赖分层

Ironside 的逻辑层次建议如下：

- **Foundation**：基础类型、几何、资源、响应式基础设施。
- **Component**：组件定义、Widget Tree、组合与生命周期。
- **Runtime**：组件更新、生命周期协调、事件分发、调度。
- **Layout**：独立布局算法和几何结果。
- **Style / Theme**：Rust 样式类型、主题和设计令牌。
- **Text**：字体、文本塑形、测量、编辑与输入法协议。
- **Scene / Graphics**：将布局与视觉状态整理成与后端无关的 RenderScene。
- **Renderer**：把 RenderScene 或原生视图节点呈现为 GPU、Native 或 Terminal 输出。
- **Platform Host**：窗口、Surface、输入设备、系统事件循环、剪贴板、IME、原生视图宿主和系统能力。
- **Accessibility**：从组件语义生成无障碍树，并桥接到操作系统。
- **UI Facade**：面向应用开发者的组合入口，不应成为底层 Crate 的依赖。

Renderer 与 Platform 必须分工，但也必须协作：Platform Host 提供 Window / Surface / 生命周期 / 输入等宿主能力；Renderer 使用 Host 提供的 Surface 或 Native View Host 完成呈现。通用 Renderer 协议不得依赖某个平台的具体实现。

### 3.2.1 核心运行数据流

```text
Application
    |
    v
Component / Widget Tree <---- Reactivity
    |
    +----> Event & Lifecycle Runtime
    |
    v
Layout Tree ----> Layout Engine ----> Computed Geometry
    |                                      |
    +--------------> Style / Theme --------+
                                           |
                                           v
                              Render Scene / Native Nodes
                                           |
                       +-------------------+-------------------+
                       |                   |                   |
                   GPU Renderer       Native Renderer     Terminal Renderer
                       |                   |                   |
                       +-------------------+-------------------+
                                           |
                                  Platform Host / Surface
```

插件系统作为横向扩展层，通过 Plugin API 与 Runtime / Component / Renderer / Platform Host 的受控扩展点交互：

```text
Plugin Package
      |
Manifest / Dependency Resolver / Permission Manager
      |
Plugin Loader / Sandbox
      |
Plugin Runtime ---- Plugin API / Extension Registry
      |                         |
      +---- Runtime Extension Points
      +---- Component / Widget Contributions
      +---- Theme / Asset / Command Contributions
      +---- Trusted Renderer / Platform Providers
```

该图是逻辑数据流，不意味着所有模块必须形成单向的 Cargo 依赖链。跨层协作应通过稳定协议、数据类型和注入的 Host 接口完成。插件系统不得成为 Widget Tree、Layout、Renderer 或 Platform Host 的隐式上帝对象。

### 3.3 依赖方向规则

必须遵守以下约束：

1. 底层 Crate 不得依赖上层 `ironside-ui`。
2. `ironside-reactivity` 不得依赖任何 Ironside UI、Runtime、Renderer 或 Platform Crate。
3. `ironside-layout` 只依赖基础类型、几何和必要的布局协议，不得依赖具体 GPU、原生控件或 Terminal 后端。
4. Component / Widget Tree 不得依赖具体 Renderer 实现。
5. RenderScene 不得包含 DOM、HTML、CSS 或平台专属控件对象。
6. 通用 Renderer 抽象不得依赖某个具体 Renderer 实现。
7. Renderer 不得直接持有平台专属 API 类型；平台资源通过 Host / Surface / Native View Host 等抽象注入。
8. Platform 实现可以依赖平台专属系统库，但不得将平台专属类型泄漏到跨平台公共 API，除非明确标注为平台扩展。
9. Terminal Renderer 不得被迫依赖 GPU、Window 或桌面图形后端。
10. Accessibility 语义模型应与具体平台无关；平台桥接位于独立 Adapter。
11. 禁止循环依赖。
12. 禁止为了方便而在底层 Crate 中引入完整 `ironside-ui` 依赖。
13. 可选能力必须通过 Feature 或 Adapter 暴露，不应强迫所有用户安装整个生态。
14. Platform Host 和 Renderer 的生命周期、线程亲和性及资源所有权必须有明确协议，不得依赖隐式全局状态。
15. 插件只能依赖版本化的 Plugin API / SDK，不得依赖 Ironside 私有实现或直接修改 Runtime 内部状态。
16. Plugin Runtime 通过协议与 Runtime、Component、Renderer、Platform Host 协作，不得造成核心 Crate 对具体插件实现的反向依赖。
17. 不可信运行期插件必须运行在受限执行环境中；原生动态插件属于可信代码，不得宣称具有 WASM 沙箱级隔离。
18. 插件权限默认拒绝，必须由宿主应用或用户显式授予，并在运行时检查。

### 3.3.1 关键边界

- **Widget Tree ≠ Render Tree**：组件语义与最终绘制表示分离。
- **Layout ≠ Paint**：布局只计算几何，不负责 GPU 绘制。
- **Renderer ≠ Platform**：Renderer 负责呈现，Platform 负责宿主系统能力。
- **Native Control ≠ GPU Primitive**：原生控件是平台视图，不是 GPU 场景中的普通图元。
- **Reactivity ≠ UI Runtime**：响应式基础设施可独立使用，UI Runtime 通过 Adapter 订阅更新。
- **Plugin ≠ Cargo Feature**：Cargo Feature 决定编译期能力；运行期插件是具有独立清单、生命周期、权限和版本约束的扩展包。
- **Plugin API ≠ Internal API**：插件只能使用明确承诺兼容性的扩展协议，不能直接绑定内部实现。

### 3.4 依赖关系示意

```text
ironside-types / ironside-geometry / ironside-reactivity
                 |                 |
                 v                 v
       ironside-component       Runtime Adapter
                 |                 |
                 +------> ironside-runtime
                              |
             +----------------+----------------+
             |                |                |
       ironside-layout    ironside-events    ironside-lifecycle
             |                |
             +--------+-------+
                      v
            ironside-scene / ironside-text
                      |
                ironside-render
             /          |          \
          GPU         Native      Terminal
           |             |           |
           +-------------+-----------+
                         |
                  Host / Surface APIs
                         |
              Platform-specific Hosts

     ironside-ui = application-facing composition facade
```

该图表达逻辑边界。实际 Cargo 依赖应通过 trait、协议 crate、数据传递或 Host 注入避免循环依赖。

---

## 4. Reactivity：共享基础与可选集成

### 4.1 定位

`ironside-reactivity` 是独立的 Rust 响应式基础设施，不是 `ironside-ui`
的内部私有模块。

它应允许以下使用方式：

- 独立 Rust 应用直接使用。
- CLI 或后台任务使用。
- 其他 GUI 框架通过 Adapter 使用。
- Ironside Runtime 选择性集成。
- 社区项目基于它构建更高层的状态管理工具。

### 4.2 独立性要求

`ironside-reactivity`：

- 不依赖 `ironside-ui`。
- 不依赖 Renderer 或 Platform。
- 不要求使用 Ironside Component Tree。
- 不要求使用 Ironside Runtime。
- 不要求使用某个特定 UI 框架。
- 应拥有独立测试、文档、示例和发布流程。

### 4.3 可选集成方式

建议通过独立 Adapter 或可选 Feature 连接 UI Runtime：

```text
Other Rust Applications
         |
         v
 ironside-reactivity
         ^
         |
  Ironside Adapter
         |
         v
   ironside-runtime
         |
         v
     ironside-ui
```

集成时应避免建立双重、互相竞争的响应式系统。Runtime
应明确订阅、更新、批处理和调度边界。

### 4.4 API 设计注意事项

可研究并评估以下能力：

- Signal / ReadSignal / WriteSignal
- Memo / Computed
- Effect
- Watch
- Batch
- Untrack
- Cleanup
- Scope
- Async Resource

以上是候选能力，不是已经承诺的稳定 API。

Rust 实现不应机械复制 JavaScript Proxy 模型。应重点设计：

- 所有权和生命周期。
- 依赖追踪与订阅关系。
- 单线程 UI 与多线程场景。
- `Send` / `Sync` 的边界。
- Effect 调度与清理。
- 批量更新和一致性。
- Panic、取消和资源释放行为。

不要为了追求统一而强制所有响应式值都实现
`Send + Sync`。应根据使用场景评估本地线程与线程安全 API 的取舍。

---

## 5. UI Runtime、Renderer 与 Platform 架构

### 5.1 Renderer 类型与默认策略

Ironside 官方规划三类呈现后端：

| Renderer          | 职责                                     | 主要场景       | 默认策略          |
| ----------------- | ---------------------------------------- | -------------- | ----------------- |
| GPU Renderer      | 使用 GPU 绘制 Ironside RenderScene       | 桌面与移动端   | 默认 Renderer     |
| Native Renderer   | 创建和管理真实操作系统原生控件           | 桌面与移动端   | 按组件或区域选择  |
| Terminal Renderer | 将组件语义和布局映射为终端 Cell / Buffer | Terminal / TUI | Terminal 环境默认 |

同一组件 API 可以选择不同 Renderer，但不应假设每个组件在每种 Renderer 中都能拥有完全一致的外观、行为或能力。应建立组件能力矩阵，标记完全支持、近似支持、降级和不支持。

Ironside 默认采用 GPU 自绘；Native 是显式可选能力，不是整个框架默认切换到原生控件。应用级、组件级和平台能力协商共同决定最终呈现方式。

### 5.2 Platform Host 职责

Platform Host 负责宿主环境能力，而不是 UI 的绘制策略，例如：

- Window / Surface 创建、销毁与生命周期。
- 系统事件循环和输入设备事件。
- DPI、屏幕尺寸、方向和显示器变化。
- GPU Surface / Present 相关宿主能力。
- 系统剪贴板、文件选择器、拖放和光标。
- 输入法与文本组合输入（IME）。
- 系统主题和外观信息。
- 系统级无障碍接口。
- 应用前后台、暂停、恢复和退出生命周期。
- Native View Host：原生控件的创建、挂载、布局和销毁。

Platform Host 不决定组件如何布局，也不定义通用样式或业务状态。

### 5.3 平台胶水代码

平台桥接允许使用目标平台必需的语言和工具：

- Android：必要的 Kotlin / Java、JNI / NDK 桥接。
- iOS：必要的 Swift / Objective-C、UIKit 桥接。
- HarmonyOS：必要的 ArkTS / ArkUI、NAPI / FFI 桥接。
- Windows、macOS、Linux：根据系统 API 使用必要的 FFI 或平台绑定。

桥接层应尽可能薄。组件模型、布局、业务逻辑和主要状态管理仍由 Rust 承担。平台桥接代码不得实现第二套业务组件体系。

### 5.4 Component System 与 Widget Tree

Ironside 应定义自己的 Component / Widget 模型，不以 DOM、HTML 节点或浏览器 Virtual DOM 为基础。

组件负责描述 UI 语义、属性、状态订阅和子组件组合；Widget Tree 是 Runtime 可管理的结构。组件不直接发出 GPU 命令，也不直接创建平台原生控件。

建议区分：

- **Component**：开发者编写的可组合单元，定义属性、状态和行为。
- **Widget Tree**：Runtime 管理的组件实例与语义节点结构。
- **Layout Tree**：布局计算所需的节点与约束信息。
- **Render Tree / RenderScene**：与具体后端无关的视觉场景描述。
- **Native View Tree**：仅用于 Native Renderer 的平台视图节点及其宿主关系。

Widget Tree、Layout Tree 和 RenderScene 可以通过稳定 ID 和增量更新协议关联，但不能强制一一对应。一个 Widget 可以产生多个绘制节点；多个简单 Widget 也可以合并为一个绘制批次。

### 5.5 Layout Engine

Ironside 拥有独立 Layout API 和布局结果模型。布局算法可以借鉴成熟规范的算法思想，但不得把 CSS 属性、DOM 盒模型或浏览器布局行为作为公共 API 的基础。

初始布局能力建议：

- P0：Flex、Stack、Absolute、基础约束、测量与几何缓存。
- P1：Grid、Flow、滚动容器、虚拟列表和自定义布局。
- P2：更复杂的 Constraint Layout、响应式断点与高级排版布局。

布局输入是 Ironside 自己的 LayoutStyle、Constraints、Intrinsic Measurement 等类型；输出是统一坐标系中的 Geometry。GPU Renderer 和 Native Renderer 应消费相同的布局结果。

Taffy 等第三方布局库可以作为算法研究或内部实现候选，但其类型不得泄漏到 Ironside 公共 API；采用前必须评估许可证、语义差异、缓存策略和长期维护成本。

### 5.6 Styling 与 Theme System

Ironside 使用 Rust 类型表达样式，不提供 CSS 解析器、CSS-in-Rust 转译或 DOM 样式级联。

样式系统至少覆盖：Color、Typography、Spacing、Insets、Border、Corner Radius、Shadow、Opacity、Transform、Visual State 和 Design Tokens。Theme 提供 Light、Dark、System、Custom 与 Platform Adaptive 等模式。

Platform Adaptive 允许根据平台调整主题令牌、控件尺寸和交互细节，但不得改变组件基础语义，也不得偷偷切换为 Web 技术。

### 5.7 RenderScene 与 Graphics Pipeline

RenderScene 是 Widget / Layout 与 Renderer 之间的稳定边界。它应描述绘制所需的几何、裁剪、变换、颜色、渐变、图像、文本绘制、层级和资源引用，不应包含具体 GPU API 对象或操作系统 View 对象。

GPU Renderer 将 RenderScene 转换为 GPU 命令；Native Renderer 将明确标记的 Native View 节点交给 Native View Host；Terminal Renderer 将可表达的语义转换为终端 Cell / Buffer。

RenderScene 应支持增量更新、资源生命周期、裁剪与层级、绘制批处理以及可测试的确定性序列化（适用时）。

### 5.8 GPU Renderer

GPU Renderer 是桌面和移动端默认呈现后端。它负责 Ironside 自绘内容，包括形状、路径、图像、文本、裁剪、变换、透明度、渐变和动画。

技术选型原则：

- WGPU 是优先评估的跨平台 GPU API 抽象候选。
- Vello 可作为 2D 场景绘制候选，但必须验证目标 GPU、计算着色器能力、文本集成和移动端表现。
- Lyon 可用于路径几何处理候选。
- 不得在公共 API 中暴露 WGPU、Vello 或其他后端专属类型。
- GPU 设备丢失、Surface 重建、窗口尺寸变化和后台生命周期必须有恢复协议。

不得在尚未完成平台验证前承诺所有目标设备都具有相同 GPU 能力或性能。

### 5.9 Native Renderer 与 Native View Island

Native Renderer 使用真实操作系统控件，不是用 GPU 绘制出“看起来像原生”的控件。它通过 Platform Adapter / Native View Host 创建和管理平台 View。

建议支持应用级、组件级的 RenderPreference：`Auto`、`Custom`、`Native`。`Auto` 根据组件需求、平台能力和应用策略选择；`Custom` 强制自绘；`Native` 请求原生控件，但若平台不支持，必须按明确策略报错或回退，不能静默伪装成原生控件。

**Native View Island** 是原生视图与 GPU 场景共存的边界。第一阶段应限定 Island 的布局、裁剪、变换、层级和滚动能力，不承诺任意 GPU Transform 下的原生视图完美合成。

必须明确处理：

- GPU Scene 与 Native View 的 Z-order / 遮挡。
- 坐标、DPI、缩放和尺寸同步。
- 裁剪、圆角、滚动与嵌套。
- 焦点、键盘、IME 和事件归属。
- 原生视图创建、复用、销毁和窗口生命周期。
- 无障碍语义的归属，避免重复暴露。
- 不支持能力的检测、降级或明确错误。

Native View Island 不能被当作普通 GPU Draw Node；它是平台视图层级中的特殊宿主节点。

### 5.10 Renderer Capability Negotiation

Renderer 必须暴露能力描述，不能仅依赖平台名称推断能力。能力至少按组件类型和功能粒度表达，例如 Native Text Input、Native Button、Clip、Transform、Accessibility、IME、Touch、GPU Compute 等。

能力协商顺序建议：应用策略 -> 组件 RenderPreference -> 当前 Platform Host 能力 -> Renderer 能力 -> 回退策略。回退行为必须可观测、可测试，并可通过诊断信息解释。

### 5.11 Text Engine 与 IME

文本系统应独立于 GPU Renderer 和 Native Renderer，负责字体发现、字体回退、Unicode 文本塑形、双向文字、测量、换行、选择、光标、编辑模型和文本缓存。

可评估 cosmic-text 等 Rust 文本技术，但公共 API 应保持 Ironside 自有类型。文本输入必须定义 IME Protocol，覆盖 composition start/update/commit/cancel、候选区域位置、光标矩形、选区、剪贴板和键盘编辑命令。不能仅依靠 KeyDown 事件实现中文等复杂输入法。

Native Text Input 可以把编辑交互委托给系统控件，但其值、选区、焦点和语义变化必须与 Ironside Runtime 有明确同步协议。

### 5.12 Event System 与 Focus

统一事件模型至少覆盖 Pointer、Keyboard、TextInput、Touch、Gesture、Scroll、Focus、Window、DragDrop 和 Accessibility Action。

事件系统应定义 Hit Testing、Capture / Target / Bubble、Pointer Capture、事件取消、焦点导航、键盘快捷键、手势识别和 Native View 事件桥接。Native View 自己处理的事件不得被 GPU Widget 重复消费；跨边界事件同步必须有明确规则。

### 5.13 Accessibility

Ironside 必须维护与视觉渲染分离的 Accessibility Semantic Tree。语义节点包含 Role、Label、Value、Description、State、Action、Bounds 和 Children 等信息，并通过平台 Adapter 映射到系统无障碍接口。

AccessKit 可作为桌面无障碍基础设施候选；移动端与 HarmonyOS 必须单独验证 VoiceOver、Android Accessibility 和 ArkUI 无障碍桥接能力。GPU 自绘控件不能因为没有系统原生 View 就缺失无障碍语义。

### 5.14 Frame Scheduler 与 Invalidation

Runtime 应区分状态更新、布局失效、测量失效、绘制失效、结构变化和无障碍失效。建议定义独立 Invalidation 类型，并避免每次事件都重建整个组件树或重绘整个窗口。

Frame Scheduler 负责协调事件处理、响应式更新、布局、动画、RenderScene 更新、GPU 提交和 Present。应考虑 VSync、刷新率、后台暂停恢复、Frame Pacing、Dirty Subtree / Region 和资源回收。

### 5.15 Terminal Renderer

Terminal Renderer 是独立后端，不依赖 GPU Renderer、桌面 Window 或 Web 技术。它将组件语义与布局结果映射到字符 Cell / Buffer，并处理终端尺寸、颜色能力、Unicode 宽字符、键盘、鼠标、焦点、滚动和终端 Resize。

Ratatui 等项目可以作为 Buffer 与终端输出实现的研究对象，但 Ironside 的组件 API 和 Runtime 不应被迫依赖其类型。GPU 专属效果在 Terminal 上应按能力矩阵降级或不支持。

### 5.16 Platform Host 与各平台实现边界

各平台实现负责提供统一 Host 能力，但允许内部使用不同系统 API：

- Windows：窗口消息、DPI、输入、GPU Surface、剪贴板、无障碍与原生控件宿主。
- macOS：AppKit Window / View、Metal Surface、IME、剪贴板、VoiceOver 与原生控件宿主。
- Linux：Wayland / X11、GPU Surface、输入、剪贴板、GTK 等原生控件桥接和 AT-SPI。
- Android：Activity / Surface 生命周期、NDK / JNI、IME、触摸、系统 View 和 Accessibility。
- iOS：UIKit View / Window、Metal、IME、触摸、剪贴板、VoiceOver 和原生控件。
- HarmonyOS：ArkUI Host、Surface、生命周期、输入法、原生控件和无障碍桥接；所有能力按 SDK 与设备验证，不预设与其他平台完全等价。

Winit 可以作为部分桌面平台的窗口候选，但不能代替 Ironside Platform 抽象，也不能自动解决移动端和 HarmonyOS 的全部宿主问题。各平台可采用不同 Host Backend，只要遵守统一协议。

### 5.17 第三方技术选型原则

以下均为候选或研究对象，不在未完成 POC 前视为不可替换的架构承诺：

| 领域        | 候选                     | 使用边界                          |
| ----------- | ------------------------ | --------------------------------- |
| GPU API     | WGPU                     | 内部后端，不泄漏公共 API          |
| 2D 场景绘制 | Vello                    | 需验证设备能力和移动端表现        |
| 路径几何    | Lyon                     | 可替换的图形基础设施              |
| 文本排版    | cosmic-text              | 需验证 IME、字体和编辑集成        |
| 窗口        | Winit / 平台原生 Host    | 按平台选择，不作为唯一 Host       |
| 无障碍      | AccessKit + 移动平台桥接 | 分平台验证完整能力                |
| 布局算法    | Taffy 或自研             | 公共 API 必须是 Ironside 自有模型 |
| Terminal    | Ratatui 技术研究         | 不让其类型成为核心组件协议        |

任何第三方依赖在采用前都必须评估维护状态、许可证、平台覆盖、性能、线程模型、API 稳定性和替换成本。

---

## 6. Plugin System：可插拔扩展平台

### 6.1 设计目标与基本原则

Ironside 应提供正式的插件系统，使应用开发者、第三方团队和社区能够独立开发、分发、安装、启用、禁用、更新和卸载扩展，而不需要修改 Ironside 核心仓库。插件系统是 Ironside 生态的一等能力，但不得成为所有应用的强制依赖。

插件系统必须满足：

1. **公开契约**：插件只通过版本化的 Plugin API 与宿主交互，不依赖 Runtime 私有结构。
2. **扩展点受控**：只有宿主明确开放的 Extension Point 才能被插件注册；插件不能任意替换核心算法或修改内部状态。
3. **权限最小化**：能力默认拒绝，插件声明请求，宿主按应用策略和用户授权授予。
4. **加载方式可选择**：同时支持编译期静态扩展与运行期插件；两者语义和安全等级必须明确区分。
5. **跨平台诚实**：插件声明目标平台与所需能力，运行时按实际能力决定加载、降级或拒绝，不得假设一个插件天然适用于所有平台。
6. **故障可控**：插件初始化、回调、资源和卸载失败必须可诊断；插件不得阻塞 UI 主线程或破坏宿主进程的基本稳定性。
7. **可选使用**：基础 UI 应用不启用 Plugin Runtime 时仍可正常构建和运行。
8. **无 Web 依赖**：插件 UI 通过 Ironside Widget / RenderScene / Native Host API 实现，不得以 HTML、CSS、DOM 或 WebView 作为 UI 扩展载体。

插件系统不是 Cargo Workspace 的替代品。Crate 用于 Rust 编译依赖与代码复用；Cargo Feature 用于编译期能力选择；Plugin 用于应用运行期的可发现、可管理、可授权扩展。

### 6.2 插件类型与扩展范围

建议先定义统一插件模型，再逐步开放不同类型的扩展点：

| 插件类别                  | 可提供的扩展                                    | 初始信任级别               | 主要限制                                                                         |
| ------------------------- | ----------------------------------------------- | -------------------------- | -------------------------------------------------------------------------------- |
| UI / Widget Plugin        | Widget、组件工厂、属性面板、应用扩展视图        | 可支持受限运行期插件       | 只能注册到宿主开放的扩展槽位；遵守 Widget / Layout / Accessibility 协议          |
| Theme / Design Plugin     | Theme、Design Tokens、图标、样式预设            | 可支持受限运行期插件       | 不得引入 CSS；资源需声明和校验                                                   |
| Asset Plugin              | 图片、字体、资源格式解码或导入器                | 受限或可信，按执行方式决定 | 解码器应限制资源占用，避免恶意文件导致崩溃或资源耗尽                             |
| Command / Workflow Plugin | 命令、快捷操作、菜单项、上下文动作、工作流      | 可支持受限运行期插件       | 命令需声明权限、输入输出类型和执行策略                                           |
| Integration Plugin        | 网络服务、数据库、文件格式、外部工具集成        | 可支持受限运行期插件       | 网络、文件系统、凭据等必须通过受控 Host API 访问                                 |
| Developer Tool Plugin     | Inspector、调试面板、诊断器、代码生成与开发命令 | 优先作为开发工具插件       | 不得默认进入终端用户应用；开发权限与生产权限分离                                 |
| Renderer Plugin           | 自定义 Render Backend 或绘制能力                | 可信扩展，初期优先静态链接 | 需要线程、GPU 资源、Surface 和生命周期契约；不能由不可信插件直接接管核心呈现链路 |
| Platform Provider Plugin  | 自定义 Platform Host 能力或系统服务适配器       | 可信扩展，初期优先静态链接 | 需要平台 API、FFI 和系统权限；只能在匹配平台加载                                 |

不是每种插件都必须在第一版开放。首批建议开放 Command / Workflow、Theme / Asset、受限 UI Extension；Renderer 与 Platform Provider 应在核心协议稳定后再逐步开放。

### 6.3 插件系统组成

插件基础设施建议围绕以下职责划分，最终 Crate 数量由实现复杂度决定：

- **Plugin Manifest**：描述插件身份、版本、API 兼容范围、入口、目标平台、依赖和权限请求。
- **Plugin API**：插件与宿主之间最小化、版本化的类型和调用协议。
- **Plugin SDK**：提供插件开发辅助、宏、测试 Host 和打包工具；SDK 不应成为宿主运行时的强制依赖。
- **Plugin Runtime**：管理发现、验证、依赖解析、加载、初始化、激活、停用、卸载和错误状态。
- **Extension Registry**：登记组件、命令、主题、资源处理器等受控扩展贡献。
- **Permission Manager**：检查插件能力请求、应用授权策略和运行时调用权限。
- **Plugin Loader / Sandbox**：负责静态插件注册、WASM 装载或可信原生模块加载。
- **Package / Registry Tooling**：负责打包、签名验证、安装、更新、卸载和来源管理；公共插件市场可以独立部署，不是核心 Runtime 的前置条件。

宿主应用应显式创建并配置 Plugin Runtime。不得因为某个依赖被安装，就在应用启动时自动执行插件代码。

### 6.4 插件 API 与扩展点协议

Plugin API 应作为独立、最小化的兼容边界，避免直接重导出 `ironside-runtime`、`ironside-widget` 或平台内部类型。建议由 API 层定义：

- Plugin ID、Plugin Metadata、Plugin Version 与 Plugin API Version。
- Plugin Context、Host Services 与 Capability Handle。
- Extension Point ID、Contribution Descriptor 与 Registry Handle。
- 插件生命周期回调及其错误类型。
- 跨边界消息、资源句柄和异步任务协议。
- 日志、诊断、取消和资源释放接口。

插件注册的贡献应是描述性、可验证且可撤销的。例如，Widget Plugin 向宿主声明一个组件工厂或视图贡献；Command Plugin 注册带有输入输出契约的命令；Theme Plugin 注册一组类型化设计令牌。具体 UI 插入位置由宿主应用提供 Extension Slot 决定，插件不应获得任意修改整个 Widget Tree 的权限。

Plugin API 必须避免将以下内容暴露为跨插件边界的稳定 ABI：Rust Trait Object、泛型实例、借用引用、未固定布局的 Rust struct、内部 Runtime 指针、GPU 后端对象、平台 SDK 对象。跨边界数据优先使用明确版本化的数据结构、句柄、消息和资源 ID。

### 6.5 插件清单、包结构与依赖

每个插件必须有唯一稳定 ID，不能只依赖显示名称识别。插件清单格式可先以 TOML 为候选，但字段语义应独立于具体序列化格式。示意：

```toml
[plugin]
id = "org.example.ironside.my-plugin"
name = "Example Plugin"
version = "1.0.0"
api = "^0.1"
entry = "plugin.wasm"
runtime = "wasm"
targets = ["windows", "macos", "linux"]

[dependencies]
# ironside-plugin-other = "^1.2"

[capabilities]
request = ["ui.contribute", "commands.register", "http.request"]

[contributes]
extension_points = ["app.sidebar", "app.command"]
```

以上仅展示信息模型，不冻结最终文件名、字段命名、打包格式或版本约束语法。正式 RFC 需要确定：

- 插件身份、版本、作者、许可证、来源与校验和。
- Plugin API 的兼容范围及目标 Ironside 版本范围。
- Runtime 类型、入口文件与目标平台列表。
- 必需 / 可选依赖、版本约束和冲突策略。
- 请求的能力权限与提供的扩展点。
- 插件资源清单、资源大小限制和签名元数据。

插件依赖必须形成可解析的有向图。解析器需要检测循环依赖、缺失依赖、版本冲突和平台不兼容；应用可使用锁定文件固定插件版本及校验和，以保证可复现部署。插件更新失败时，应保留可恢复的旧版本或明确失败状态。

插件包可以支持项目内置、应用随附、用户本地安装、组织私有源和公共 Registry。公共 Registry 不应成为离线应用运行的必要条件；安装来源、签名状态和维护者身份应可供宿主展示和审计。

### 6.6 插件加载模型：静态、WASM 与可信原生

Ironside 不应把所有插件都绑定到单一加载技术。建议定义统一 Plugin API，再由不同 Loader 提供执行实现：

| 加载方式              | 适用范围                                                      | 优点                                               | 风险 / 限制                                                                 | 建议定位                                  |
| --------------------- | ------------------------------------------------------------- | -------------------------------------------------- | --------------------------------------------------------------------------- | ----------------------------------------- |
| Static / Compile-time | 内建插件、Renderer、Platform Provider、对启动和性能敏感的扩展 | 简单、可静态检查、平台覆盖最直接                   | 不能由终端用户独立安装和卸载；更新需重新构建应用                            | 第一阶段必须支持                          |
| WASM / WASI Sandbox   | 受限第三方插件、命令、业务集成和部分 UI 扩展                  | 可定义受限 Host Import、相对清晰的跨平台包边界     | 运行时体积、宿主调用开销、线程/异步/系统能力支持和各平台实现需验证          | 运行期插件首选 POC 方向，不提前承诺全平台 |
| Native Dynamic Plugin | 可信插件、平台专属高性能扩展                                  | 可直接使用 Rust / 平台生态，性能与系统能力接近宿主 | 原生代码拥有进程级权限；ABI、编译器、目标平台和依赖兼容复杂；崩溃可影响宿主 | 后期可选，仅面向明确可信插件              |
| Out-of-process Plugin | 需要更强隔离的系统集成或工具插件                              | OS 进程边界有利于故障和权限隔离                    | IPC、部署、生命周期和移动平台支持成本较高                                   | 按平台与场景评估                          |

WASM / WASI 只是候选插件执行环境，不是 Ironside 的 UI 渲染技术，也不代表支持 Web 应用。沙箱只允许通过受控 Host Import 使用文件、网络、时钟、日志、UI 贡献等能力；不能默认访问宿主文件系统、网络、环境变量、进程或设备。

**禁止将未经版本化的 Rust ABI 或 Rust Trait Object 直接跨动态库边界。** 若未来提供 Native Dynamic Plugin，必须通过稳定 C ABI / 明确版本化函数表 / 不透明句柄等边界设计，并定义内存分配释放责任、线程规则、异常/错误传播、插件卸载和依赖冲突策略。具体 ABI 方案必须通过 POC 和安全评审。

WASM Runtime 和 WASI / Component Model 版本、具体引擎及移动端可用性都需要 POC。不能在未验证 Android、iOS、HarmonyOS 和 Terminal 约束前，承诺一种 WASM Runtime 在所有目标平台都可用。

### 6.7 能力权限与安全模型

插件权限采用 Capability-based Security，默认拒绝（Default Deny）。插件只能通过 Host 提供的 Capability Handle 请求操作，不能绕过权限层直接访问宿主资源。

权限类别可包括：

- UI：注册命令、菜单、侧边栏、Widget Extension Slot、主题或资源。
- 文件：访问指定目录、读取用户显式选择的文件、写入应用数据目录。
- 网络：访问指定域名或由应用策略允许的网络目标。
- 系统：剪贴板、通知、文件选择器、拖放、外部 URL 等。
- 设备：摄像头、麦克风、位置或其他设备能力（若未来开放，必须单独定义授权）。
- 应用数据：访问特定数据域、配置项或数据库连接。
- 开发权限：调试、诊断、Inspector、进程或系统信息访问。

权限要区分“声明请求”和“实际授予”。插件清单中的权限列表不能自动构成授权。宿主应用可以通过应用策略授予、拒绝或限制权限，并可在运行过程中撤销可撤销的能力。敏感能力应在使用时提示或由应用自身策略管理。

安全要求：

1. WASM 插件只拥有宿主显式导入的能力；不得提供隐式全局文件系统或网络访问。
2. Native Dynamic Plugin 按宿主进程内可信代码处理，不得宣传为安全沙箱。
3. 原生插件默认禁用或仅允许应用随附 / 管理员批准的来源；加载前验证来源、版本和签名策略。
4. 插件包在解析前进行大小、路径穿越、压缩炸弹和资源配额检查。
5. 对插件调用设置执行预算、超时 / 取消策略和资源限制；不得允许插件无限占用 UI 线程。
6. 密钥、凭据和系统权限不得以普通配置对象直接暴露给插件；应提供范围受限的句柄或代理服务。
7. 日志应记录插件 ID、版本、能力调用结果和失败原因，但不得泄漏秘密或敏感用户数据。
8. 插件卸载时必须撤销注册贡献、释放资源、取消任务并清理事件订阅。

### 6.8 生命周期与运行时行为

建议定义统一生命周期状态：

```text
Discovered
   -> ManifestValidated
   -> DependenciesResolved
   -> PermissionGranted
   -> Loaded
   -> Initialized
   -> Activated
   -> Running
   -> Deactivating
   -> Unloaded
```

任一阶段都可能进入 Failed / Rejected 状态，并携带可诊断错误。权限未授予、目标平台不匹配、Plugin API 不兼容或依赖无法解析时，不得继续激活。

Plugin Runtime 需要定义：

- 启动时自动激活与按需激活策略；默认应支持按需激活。
- 插件初始化、激活、停用和卸载的幂等性要求。
- 插件回调的线程模型、异步任务模型和取消语义。
- UI 主线程 / Platform 线程的调用限制与线程切换机制。
- 插件崩溃、超时、死锁、panic 或 WASM trap 的处理方式。
- 插件热更新是否允许；更新时组件状态、资源和任务如何迁移。
- 插件卸载时 Native View、GPU 资源、事件监听和异步任务的回收方式。

默认不在 UI 主线程运行任意插件逻辑。插件通过消息、命令或调度接口向宿主提交工作；需要 UI 更新时，由 Runtime 在规定线程和帧边界内应用贡献。宿主必须能观测插件执行耗时和失败状态。

### 6.9 插件与 Ironside 核心架构的集成

插件应通过显式 Extension Point 集成，而不是对核心模块形成反向依赖：

- **Component / Widget**：插件可以提供经宿主注册的 Widget Factory 或受限 View Contribution；Widget Tree 生命周期仍由 Ironside Runtime 管理。
- **Runtime / Events**：插件通过订阅接口接收被授权的事件，通过命令或消息提交操作；不得持有内部 Runtime 指针。
- **Layout / Style / Theme**：插件只能使用公开类型化 API；不允许 CSS 或浏览器式级联。
- **Renderer**：第三方绘制能力先通过 Render Extension API 或静态链接后端验证；不可信运行期插件不得直接操作 GPU Device、Surface 或绘制命令队列。
- **Platform Host**：系统服务适配器属于高信任扩展，必须经过目标平台验证；普通 WASM 插件只能调用 Host 暴露的权限化服务。
- **Accessibility**：插件贡献的 UI 必须提供或能生成语义信息，宿主负责统一纳入 Accessibility Semantic Tree。
- **Terminal**：插件可声明 Terminal 能力与降级视图；没有 Terminal 实现时必须可被识别为不支持，不能导致整个应用崩溃。

每个 Extension Point 都必须定义稳定 ID、API 版本、输入输出契约、生命周期、权限要求、线程模型、错误处理和平台支持矩阵。没有正式契约的内部钩子不能被宣传为公共插件扩展点。

### 6.10 插件兼容性、可观测性与治理

插件兼容性至少包含三条独立维度：Plugin API Version、Ironside Host Version 和目标平台能力。仅满足 SemVer 版本范围不能替代能力协商；运行时仍需检查实际 Extension Point 和 Platform Capability。

宿主应提供插件管理与诊断能力：查看已安装插件、来源、版本、签名状态、权限、启用状态、依赖关系、目标平台和错误记录；支持禁用、卸载、回滚或清理失效插件。插件自身应提供清晰的名称、描述、版本、作者和许可证信息。

插件市场或 Registry 的审核、签名和分发治理应独立于核心 Runtime。官方 Registry 可以提供审核和质量标记，但“已上架”不等于无风险；应用仍应按自身安全策略选择允许的插件来源。

### 6.11 建议的插件 Crate 与工具布局

```text
crates/plugin/
├── ironside-plugin-api/       # 最小、版本化的宿主 / 插件协议
├── ironside-plugin-manifest/  # 插件清单与版本模型
├── ironside-plugin-runtime/   # 生命周期、依赖解析、注册表与调度
├── ironside-plugin-sdk/       # 插件开发体验与测试工具
├── ironside-plugin-wasm/      # 可选 WASM Loader / Sandbox
└── ironside-plugin-native/    # 可选可信原生 Loader

 tools/
├── ironside-plugin-cli/       # create / check / package / sign / install 等命令
└── ironside-plugin-test-host/ # 插件测试宿主与兼容性测试工具
```

上述拆分是候选结构。初期可以把 manifest、runtime 和 API 放在少数 Crate 中，待边界稳定后再拆分。公共 API 不应为实现 Loader 或 Registry 而泄漏其内部类型。

### 6.12 明确不采用的插件设计

- 不把 Cargo Feature 当作运行期插件系统。
- 不把任意 Rust 动态库加载描述为跨平台、安全、稳定的插件方案。
- 不允许插件直接修改 Ironside Runtime、Widget Tree 或 RenderScene 的内部内存。
- 不让插件任意执行平台系统调用；所有能力必须经过宿主授权边界。
- 不默认在应用启动时执行所有安装插件。
- 不把公共插件 Registry 作为离线应用或核心 UI 启动的必要服务。
- 不让插件 API 依赖 HTML、CSS、DOM、WebView 或浏览器运行时。
- 不承诺所有插件类型、所有加载方式在所有平台都具有相同能力。

### 6.13 待 RFC / POC 确定事项

以下问题必须通过独立 RFC 与可运行 POC 决定：

- 首版插件执行环境是否采用 WASM，以及选用哪一版 WASI / Component Model。
- WASM Runtime 在 Windows、macOS、Linux、Android、iOS、HarmonyOS 和 Terminal 的可用性、体积、性能与维护成本。
- Plugin API 的版本策略、兼容窗口和 Host / SDK 分离方式。
- 插件包格式、Manifest Schema、签名与 Registry 协议。
- 插件依赖解析、隔离安装目录、锁文件和更新 / 回滚语义。
- Capability 权限粒度、用户授权 UX 和应用策略接口。
- UI Extension Slot、Widget Factory、Command 与 Theme 等首批扩展点的契约。
- 插件并发模型、任务预算、超时、取消和错误隔离。
- 是否以及何时支持 Native Dynamic Plugin；如支持，确定稳定 ABI 方案。
- Renderer / Platform Provider 是否仅允许静态链接或可信原生扩展。

**POC-06：受限运行期插件**。至少验证插件发现、Manifest 校验、API 版本检查、能力请求与拒绝、Extension Registry 注册 / 撤销、插件失败隔离和跨平台构建。若采用 WASM，还必须验证 Host Import 权限边界、资源配额、异步调用与目标平台运行情况。POC 通过前，不将 WASM 或 Native Dynamic Plugin 标记为正式稳定能力。

---

## 7. Cargo Workspace 与依赖管理

### 7.1 Workspace 规范

根目录使用 Cargo Workspace 统一管理成员 Crate。建议使用 workspace
继承统一维护常见元数据：

```toml
[workspace]
resolver = "2"
members = [
  "crates/foundation/ironside-types",
  "crates/foundation/ironside-geometry",
  "crates/foundation/ironside-core",
  "crates/foundation/ironside-reactivity",
  "crates/component/ironside-component",
  "crates/component/ironside-widget",
  "crates/runtime/ironside-runtime",
  "crates/runtime/ironside-scheduler",
  "crates/runtime/ironside-events",
  "crates/layout/ironside-layout",
  "crates/styling/ironside-style",
  "crates/styling/ironside-theme",
  "crates/graphics/ironside-scene",
  "crates/text/ironside-text",
  "crates/text/ironside-text-input",
  "crates/render/ironside-render",
  "crates/render/ironside-render-gpu",
  "crates/render/ironside-render-native",
  "crates/render/ironside-render-terminal",
  "crates/platform/ironside-platform",
  "crates/plugin/ironside-plugin-api",
  "crates/plugin/ironside-plugin-manifest",
  "crates/plugin/ironside-plugin-runtime",
  "crates/accessibility/ironside-a11y",
  "crates/ironside-ui",
]

[workspace.package]
edition = "2024"
license = "Apache-2.0"
repository = "https://github.com/ironside-rs/ironside"
rust-version = "待项目确定"

[workspace.dependencies]
# 在这里集中管理需要统一版本的第三方依赖
```

示例中的 Rust Edition、MSRV 和仓库 URL
应在项目正式初始化时确认，不应在未验证的情况下直接视为最终承诺。

Crate 使用 workspace 继承：

```toml
[package]
name = "ironside-reactivity"
version = "0.1.0"
edition.workspace = true
license.workspace = true
repository.workspace = true
rust-version.workspace = true
```

### 7.2 第三方依赖规范

- 优先选择维护活跃、许可证兼容、平台支持清晰的依赖。
- 避免重复引入功能相同的依赖。
- 尽可能在 Workspace 层集中管理共同依赖版本。
- 不要为了统一版本而强行统一无关依赖。
- 新增依赖应说明必要性、许可证和维护状况。
- 核心 Crate 应尽量减少依赖数量。
- 默认 Feature 应保持精简。
- 平台专属依赖应使用 Target-specific Dependencies。
- 可选后端应使用 Optional Dependencies 和 Features。

示例：

```toml
[features]
default = []
renderer-gpu = ["dep:some-gpu-backend"]
renderer-native = []
renderer-terminal = ["dep:some-terminal-library"]
plugins = ["dep:ironside-plugin-runtime"]
plugin-wasm = ["plugins", "dep:some-wasm-runtime"]
plugin-native = ["plugins"] # 仅用于可信原生插件；具体 Loader 待 RFC / POC 决定

# 平台能力与 Renderer 能力分开管理；实际平台绑定应使用 target-specific dependencies。
[dependencies]
some-gpu-backend = { version = "待确定", optional = true }
some-terminal-library = { version = "待确定", optional = true }
ironside-plugin-runtime = { path = "../plugin/ironside-plugin-runtime", optional = true }
some-wasm-runtime = { version = "待确定", optional = true }

[target.'cfg(target_os = "windows")'.dependencies]
# Windows 专属 Host / Native View 依赖放在这里，并保持可选与边界清晰。
```

此处依赖名称和版本仅用于展示 Feature 组织方式，不代表选定了具体第三方库。Renderer Feature 与 Platform Target 必须分开：启用 GPU Renderer 不应隐式启用某个特定操作系统；平台绑定应使用 Target-specific Dependencies 或独立 Platform Crate。Plugin Feature 也必须与 Renderer / Platform Feature 分开；普通应用默认不应被迫引入 Plugin Runtime、WASM Runtime 或原生动态加载器。Native Renderer 的平台绑定由对应 Platform Adapter 提供，不应在通用 Renderer Crate 中引入所有平台 SDK。

---

## 8. 版本管理与发布策略

### 8.1 初期采用统一版本节奏

建议项目初期使用统一版本号，例如：

```text
Ironside 0.1.0
├── ironside-core 0.1.0
├── ironside-reactivity 0.1.0
├── ironside-layout 0.1.0
├── ironside-runtime 0.1.0
├── ironside-render 0.1.0
└── ironside-ui 0.1.0
```

统一版本节奏有利于早期 API 快速演进、跨 Crate 协调和用户理解。

但统一版本号不代表所有 Crate 必须相互依赖。独立使用的 Crate
仍然只依赖自己真正需要的包。

### 8.2 成熟后允许独立版本

当模块边界、API 和维护节奏稳定后，可以按 Crate 独立发布：

```text
ironside-reactivity 1.x
ironside-layout     1.x
ironside-render     0.x
ironside-ui         0.x
```

不需要为了整个生态的版本整齐而让成熟模块等待其他模块。

### 8.3 SemVer 规则

遵循语义化版本：

- **PATCH**：向后兼容的 Bug 修复、文档修正和内部优化。
- **MINOR**：向后兼容的新功能和新 API。
- **MAJOR**：不兼容的公共 API 变更。

对于 `0.x` 阶段，应明确标记 API 仍可能变化，并在 Release Notes
中记录破坏性修改。

### 8.4 发布检查

每次 Crate 发布至少检查：

1.  单元测试通过。
2.  文档测试通过。
3.  Feature 组合测试通过。
4.  `cargo fmt --check` 通过。
5.  `cargo clippy` 通过（适用范围内）。
6.  目标平台构建检查通过。
7.  公共 API 变更经过审查。
8.  CHANGELOG / Release Notes 更新。
9.  许可证和依赖元数据完整。
10. crates.io 发布内容经过检查。

建议在 CI 中使用 `cargo package --list`、`cargo package`
和适当的发布前检查。

### 8.5 依赖兼容策略

- 公共 Crate 应明确记录其依赖的其他 Ironside Crate 版本范围。
- 发布时优先保证同一兼容版本线的组合可用。
- 不应依赖 Git 分支作为普通用户的长期依赖方式。
- Git 依赖可用于开发、临时测试和未发布功能验证。
- 发布后的依赖应使用明确的版本约束。

---

## 9. API 稳定性与兼容性

### 9.1 公共 API

每个 Crate 应明确区分：

- 稳定公共 API。
- 实验性 API。
- 内部实现。
- 平台专属扩展。

内部模块不应无意中暴露为公共 API。

### 9.2 Feature 设计

Feature 应表达清晰、可组合的能力，不应出现大量互相矛盾或难以理解的开关。

建议：

- 默认 Feature 尽可能少。
- 可选 Renderer 使用独立 Feature。
- 平台 Feature 与 Renderer Feature 分开。
- 不要让启用一个普通基础能力就引入整个 UI 框架。
- 文档说明 Feature 之间的兼容关系。

### 9.3 弃用策略

稳定版本中的公共 API 如需移除：

1.  优先标记 `deprecated`。
2.  文档说明替代 API。
3.  在适当的后续 Major 版本移除。
4.  Release Notes 记录迁移方法。

安全问题、严重缺陷或无法继续维护的情况可以采用例外流程，但必须公开说明原因。

---

## 10. 社区贡献与治理

### 10.1 贡献入口

建议所有贡献通过核心仓库的公开流程进入：

- GitHub Issues：Bug、功能请求和问题讨论。
- GitHub Discussions：设计讨论和使用交流。
- Pull Requests：代码、文档和测试贡献。
- RFC：架构、公共 API 和重大设计变更。
- Security Advisory：安全问题的私下报告渠道。

### 10.2 RFC 流程

以下改动建议必须经过 RFC：

- 新增核心 Crate。
- 修改 Crate 依赖层级。
- 修改 Runtime 或 Component Model。
- 引入新的 Renderer 类型。
- 修改 Platform 抽象。
- 对外承诺新的官方目标平台。
- 大范围修改公共 API。
- 改变版本、发布或治理政策。

建议 RFC 状态：

```text
Draft
  |
  v
Under Discussion
  |
  v
Accepted / Rejected
  |
  v
Implemented
  |
  v
Final
```

RFC 应至少包含：

- 背景与问题。
- 目标和非目标。
- 设计方案。
- API 或架构示例。
- 替代方案。
- 兼容性影响。
- 性能与安全影响。
- 实施计划。
- 未解决的问题。

### 10.3 Pull Request 规范

PR 应：

- 说明修改目的和背景。
- 尽量保持改动范围聚焦。
- 添加或更新测试。
- 更新受影响的文档。
- 说明公共 API 是否发生变化。
- 说明 Feature 和平台支持影响。
- 关联相关 Issue 或 RFC。

建议采用 Conventional Commits 风格，例如：

```text
feat(reactivity): add memo support
fix(layout): correct flex sizing
docs(core): improve component guide
refactor(runtime): simplify update scheduling
test(terminal): add input event tests
```

Commit 格式是推荐规范，不应成为拒绝有价值贡献的无谓门槛。

### 10.4 Code Review

建议采用以下审查规则：

- 所有代码通过 Pull Request 合并。
- 核心架构、公共 API 和安全相关修改需要更严格审查。
- 涉及多个 Crate 的改动应检查依赖边界。
- 平台相关代码应尽可能由熟悉该平台的维护者审查。
- 未解决的重大 Review 意见不得直接合并。
- 维护者应解释拒绝或要求修改的技术理由。

### 10.5 维护者与决策权

项目初期由核心维护者负责：

- 项目方向和 Roadmap。
- RFC 评审。
- 公共 API 设计。
- 版本发布。
- 安全响应。
- 维护者任命。

随着生态发展，可以建立按领域划分的 Maintainer：

- Foundation Maintainer
- Reactivity Maintainer
- Layout Maintainer
- Runtime Maintainer
- Renderer Maintainer
- Platform Maintainer
- Release Maintainer

维护者权限应基于持续贡献、技术判断和社区协作能力授予，而不是仅依据贡献数量。

---

## 11. 许可证与知识产权

### 11.1 主许可证

Ironside 官方项目采用 **Apache License 2.0**。

所有官方 Crate 默认使用：

```toml
[package]
license = "Apache-2.0"
```

仓库根目录提供完整 `LICENSE`
文件，并在必要的源文件中保留版权和许可证声明。

### 11.2 第三方依赖许可证

引入第三方依赖前，应检查：

- 许可证类型。
- 是否存在许可证冲突。
- 是否包含额外分发义务。
- 是否存在专利或商标限制。
- 是否适合 Ironside 的分发场景。

应建立依赖许可证审计流程，并在发布前执行检查。

### 11.3 贡献者授权

建议采用 Developer Certificate of
Origin（DCO）作为初期贡献者来源确认机制，要求贡献者在提交中签署：

```text
Signed-off-by: Contributor Name <email@example.com>
```

正式启用前，应在仓库的 `CONTRIBUTING.md` 中明确说明 DCO 规则和签署方式。

Apache-2.0
包含明确的专利授权条款。项目应保持许可证文本完整，不应自行删改其法律内容。

---

## 12. CI、测试与质量保障

### 12.1 基础 CI

每个 PR 至少执行：

```bash
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
```

随着 Crate 和平台数量增加，应按改动范围进行分组构建，避免每次 PR
都无差别执行全部昂贵测试。

### 12.2 测试分层

测试类型 主要目标

---

Unit Tests Crate 内部逻辑
API Tests 公共接口和兼容性
Integration Tests 多 Crate 协作
Renderer Tests 不同后端的行为
Platform Tests 平台 API 和生命周期
Snapshot Tests 布局、绘制或终端输出
Benchmarks 性能和资源使用
Examples CI 示例代码持续可编译

### 12.3 平台 CI

建议分阶段增加平台测试：

- Linux：初期主要 CI 环境。
- Windows / macOS：桌面构建和测试。
- Android / iOS：交叉编译、模拟器和设备测试。
- HarmonyOS：在具备对应 SDK 和构建环境后建立专项 CI。
- Terminal：使用伪终端或快照测试验证输出和交互。

不能仅凭交叉编译成功就宣称平台完整支持。正式支持状态还应考虑真实运行、输入、窗口生命周期、无障碍和发布流程。

### 12.4 支持等级

建议对平台能力使用明确等级：

- **Experimental**：实验性，API 和行为可能变化。
- **Preview**：主要能力可用，但仍有已知限制。
- **Stable**：达到正式支持要求。
- **Deprecated**：不再建议使用，准备移除。

平台支持等级应按 Renderer
和具体能力分别记录，避免简单地给整个操作系统贴一个过于笼统的标签。

---

## 13. 安全与维护

仓库应提供：

- `SECURITY.md`：漏洞报告流程。
- `CODE_OF_CONDUCT.md`：社区行为准则。
- Dependabot 或等效依赖更新机制。
- 定期依赖许可证审计。
- 对不可信输入、FFI、平台桥接和资源释放的安全审查。
- 对插件 Manifest、依赖解析、包解压、签名验证、权限检查和更新机制进行安全审查。
- 对插件沙箱逃逸、资源耗尽、宿主 API 越权、原生插件供应链和恶意更新建立威胁模型。
- 对影响多个 Crate 的安全问题建立协调发布流程。

安全漏洞不应要求报告者先公开创建
Issue。应提供私下报告方式，并在确认后协调修复和公告。

---

## 14. 建议的实施阶段与技术验证

Ironside 不应一开始同时实现全部平台、全部 Renderer 和完整控件库。优先验证架构中风险最高的边界，再扩展 Crate 和平台。

### Phase 0：项目治理与架构 RFC

- 建立 GitHub Organization 和核心 Monorepo。
- 确认 Apache-2.0、Cargo Workspace 和基础 CI。
- 建立 README、CONTRIBUTING、CODE_OF_CONDUCT、SECURITY。
- 建立架构 RFC、依赖边界和 No Web 技术红线。
- 建立平台能力矩阵模板与 POC 验收标准。

### Phase 1：Foundation、Component 与 Runtime 最小闭环

优先设计和实现：

1. `ironside-types` / `ironside-geometry`。
2. `ironside-reactivity`，独立使用和测试。
3. `ironside-component` / Widget Tree。
4. `ironside-events` / `ironside-runtime`。
5. 最小 `ironside-layout` 与 `ironside-style`。

**POC-01：Widget Tree + Reactive Runtime**。验收：组件树可创建、更新、销毁；状态更新可定位受影响节点；不依赖 DOM 或浏览器运行时。

### Phase 2：Layout、Scene 与桌面 GPU Renderer

- 定义 Layout API、Constraints、Geometry 和缓存策略。
- 定义 Renderer-independent RenderScene。
- 建立 Platform Host 最小桌面接口。
- 建立 GPU Renderer 原型。
- 在 Linux、Windows、macOS 至少完成逐步扩展的窗口与 Surface 验证。

**POC-02：Layout Engine**。验收：独立单元测试覆盖 Flex / Stack / Absolute 的核心约束行为。

**POC-03：GPU + RenderScene**。验收：真实桌面窗口中显示 Rust 自绘内容；构建产物和运行时不包含 WebView、HTML、CSS、DOM。

### Phase 3：Text、Input、Accessibility 与调度

- 建立 Text Engine 与 IME Protocol。
- 建立 Pointer / Keyboard / Touch / Focus / Hit Testing。
- 建立 Accessibility Semantic Tree 与平台桥接原型。
- 建立 Frame Scheduler、Invalidation 和动画基础。

验收：中文输入、文本选择、键盘导航、基础无障碍和窗口生命周期可在至少一个桌面平台端到端运行。

### Phase 4：Hybrid Rendering

- 建立 Native View Host 与 Native Renderer。
- 建立 Native View Island 的坐标、尺寸、焦点和生命周期协议。
- 实现 Renderer Capability Negotiation 和回退策略。
- 选择至少一个桌面平台和一个原生输入控件完成验证。

**POC-04：GPU + Native View Island**。验收：同一窗口中 GPU 自绘内容与真实系统原生控件共存，输入、焦点、Z-order、尺寸和销毁行为可测试；明确记录不支持的裁剪和变换限制。

### Phase 5：移动端与 HarmonyOS Host

- Android：验证 Activity / Surface、IME、触摸、后台恢复和 Native View。
- iOS：验证 UIKit Host、Metal Surface、IME、生命周期和 Native View。
- HarmonyOS：验证 ArkUI Host、Surface、Rust FFI、IME、生命周期、原生控件与无障碍。

**POC-05：Mobile / HarmonyOS Platform Host**。验收：必须在真实设备或官方模拟器完成运行验证；不能仅凭交叉编译成功宣称平台可用。HarmonyOS 的 GPU 和 ArkUI 能力需单独形成验证报告。

### Phase 6：Terminal Renderer 与组件生态

- 建立 Terminal Cell Renderer。
- 建立终端输入、焦点、滚动和 Resize。
- 建立基础 Widgets、主题、示例和开发文档。
- 建立 Renderer / Platform 能力矩阵。

验收：同一套核心组件与 Runtime 可在 Terminal 环境运行；GPU 专属能力按定义降级。

### Phase 7：Plugin API 与运行期插件 POC

- 建立独立的 `ironside-plugin-api`、Manifest 模型和 Extension Registry。
- 先开放 Command / Workflow、Theme / Asset 等低风险扩展点。
- 完成权限模型、生命周期、依赖解析和插件诊断能力。
- 评估 WASM / WASI 运行时，并在目标平台上执行 POC-06。
- Renderer / Platform Provider 继续优先采用静态扩展；不因插件系统而提前开放高权限原生插件。

### Phase 8：稳定化与生态治理

- 明确稳定 API 与实验性 API。
- 建立正式版本发布流程和跨平台 CI。
- 完成性能、内存、无障碍和长期运行测试。
- 逐步授予领域维护者权限。
- 评估 Crate 独立版本节奏与第三方扩展生态。

### 14.1 POC 优先级

POC 的顺序应按架构风险而不是控件数量决定：

1. Widget Tree + Reactive Runtime。
2. 独立 Layout Engine。
3. WGPU / RenderScene / 桌面 Surface。
4. GPU 与 Native View Island 混合。
5. Android / iOS / HarmonyOS Host 与输入法。
6. Terminal Cell Renderer。
7. Plugin API、权限与受限运行期加载模型。

任何 POC 未通过验收前，不应把对应能力描述为已实现或稳定支持。

---

## 15. 不可违反的架构约束

以下规则作为代码评审、RFC 和架构演进的长期依据：

1. Ironside 官方不支持 Static Site、SSR 和 Web Hydration。
2. Ironside UI 核心与官方 Renderer 禁止依赖 HTML、CSS、DOM、WebView、Chromium、WebKit 或浏览器运行时。
3. Ironside 的核心组件、状态、布局、事件和业务逻辑以 Rust 实现；平台胶水仅限必要系统集成。
4. HarmonyOS 只允许最小必要的平台胶水使用 ArkTS / ArkUI。
5. `ironside-reactivity` 必须能够脱离 Ironside UI 独立使用。
6. Component / Widget Tree 不得依赖具体 Renderer。
7. Layout Engine 不得依赖 GPU、Native View 或 Terminal 后端。
8. RenderScene 必须与具体 GPU API 和平台 View 类型解耦。
9. Renderer 与 Platform Host 必须职责分离，通过明确协议协作。
10. GPU 自绘、原生控件和 Terminal 是不同的呈现后端。
11. Native View Island 必须具有明确的生命周期、层级、坐标、输入和能力边界。
12. Renderer 能力必须可查询；不支持能力必须明确降级或报错，不得静默伪装。
13. 文本输入必须考虑 IME，不得仅依靠普通键盘事件。
14. 自绘 UI 必须提供无障碍语义，不得将无障碍推迟为可有可无的附加功能。
15. Terminal Renderer 不得依赖 GPU 或桌面窗口系统。
16. 基础 Crate 不得依赖 `ironside-ui`。
17. 任何 Crate 都不得无理由依赖整个 Ironside 生态。
18. 不得为了目录结构而过度拆分 Crate。
19. 不得为了保持 Monorepo 而牺牲模块独立性。
20. 公共 API 变更必须遵循版本兼容政策。
21. 重大架构变更必须公开讨论并通过 RFC。
22. 目标平台只有在真实运行、输入、生命周期、无障碍和发布流程通过验证后，才能升级支持等级。
23. Plugin API 必须独立、版本化并与 Ironside 内部实现解耦。
24. 插件只能通过正式 Extension Point 扩展能力，不得直接修改核心 Runtime、Widget Tree 或 RenderScene 内部状态。
25. 插件权限必须默认拒绝，并由宿主应用或用户明确授予；请求权限不等于获得权限。
26. 运行期插件必须具备 Manifest、API 兼容检查、依赖解析、生命周期管理和可诊断错误状态。
27. 不可信运行期插件必须处于受限执行环境；Native Dynamic Plugin 必须明确标记为可信进程内代码。
28. 禁止把 Rust Trait Object 或未固定布局的 Rust 类型作为跨动态库稳定 ABI。
29. Plugin Runtime、WASM Runtime 和 Native Loader 必须为可选依赖，不得成为普通 Ironside UI 应用的强制依赖。
30. 插件不得依赖 HTML、CSS、DOM、WebView 或浏览器运行时构建 Ironside UI。

---

## 16. 最终决策记录

| 决策项           | 已确定方案                                                        |
| ---------------- | ----------------------------------------------------------------- |
| 项目定位         | Rust-first 跨平台混合渲染 UI Framework 与模块化 UI 基础设施生态   |
| GitHub 策略      | Monorepo                                                          |
| 包管理           | Cargo Workspace                                                   |
| 模块边界         | 独立 Crate，按真实边界拆分                                        |
| 发布方式         | Crate 可独立发布                                                  |
| 早期版本策略     | 统一版本节奏                                                      |
| 成熟后版本策略   | 允许独立版本                                                      |
| Reactivity       | 共享基础，提供可选集成                                            |
| 许可证           | Apache-2.0                                                        |
| 桌面平台         | Windows / macOS / Linux                                           |
| 移动平台         | Android / iOS / HarmonyOS                                         |
| 终端环境         | Terminal / TUI                                                    |
| 默认渲染         | GPU 自绘                                                          |
| 可选渲染         | 平台原生控件                                                      |
| 终端渲染         | 独立 Terminal Renderer                                            |
| 混合机制         | Native View Island + Capability Negotiation                       |
| UI 模型          | Ironside 自有 Component / Widget Tree / RenderScene               |
| Layout           | 独立 Rust Layout Engine                                           |
| Styling          | Rust 类型化样式与 Theme，不使用 CSS                               |
| Text             | 独立 Text Engine + IME Protocol                                   |
| Accessibility    | 独立语义树 + 平台桥接                                             |
| Web Static Site  | 不支持                                                            |
| Web SSR          | 不支持                                                            |
| Hydration        | 不支持                                                            |
| HTML / CSS / DOM | 官方 UI 核心与 Renderer 禁止                                      |
| WebView          | 官方 UI 运行时禁止                                                |
| 核心语言         | Rust                                                              |
| HarmonyOS 胶水   | 允许最小必要 ArkTS / ArkUI                                        |
| 技术选型         | WGPU、Vello、cosmic-text、AccessKit 等均先经 POC 验证，不提前锁死 |
| 插件系统         | 一等能力；编译期静态扩展 + 可选运行期插件                         |
| 插件 API         | 独立、最小化、版本化协议；不暴露 Ironside 内部实现                |
| 插件权限         | Capability-based、Default Deny，由宿主显式授权                    |
| 运行期沙箱       | WASM / WASI 为优先 POC 方向，未验证前不承诺全平台支持             |
| 原生动态插件     | 非首发必需；仅可信插件，禁止直接依赖 Rust ABI                     |
| 插件市场         | 可独立部署的可选分发服务，不是核心 Runtime 依赖                   |

### 16.1 尚待 RFC / POC 决定的事项

以下事项不应在治理文档中提前假定已经解决：

- Component API 最终采用何种声明式语法与宏设计。
- Widget Tree 与 Runtime 的具体所有权和线程模型。
- Layout Engine 是完全自研还是内部复用布局算法库。
- GPU Renderer 的最终 2D 绘制后端及文本栅格化方案。
- Winit 与各平台原生 Host 的职责边界。
- Native View Island 的首版裁剪、变换、滚动和层级限制。
- Android、iOS、HarmonyOS 的 Surface 与 GPU 接入细节。
- 移动端和 HarmonyOS 无障碍桥接的具体实现。
- Terminal 与图形布局之间的能力映射和降级规范。
- Plugin API 的版本化边界、首批 Extension Point 与插件 SDK 设计。
- WASM / WASI 插件执行环境、目标平台支持和安全能力边界。
- 插件 Manifest、包格式、签名、Registry、依赖解析与升级回滚策略。
- 插件权限 UX、Capability 粒度、线程 / 异步执行模型与故障隔离。
- Native Dynamic Plugin 是否纳入官方支持范围，以及稳定 ABI 的技术方案。

这些决策应由独立 RFC、可运行原型和平台验证报告确定，而不是仅凭架构图冻结实现细节。

---

## 17. 结语

Ironside 应当以清晰的模块边界、独立的 Rust UI Runtime 和开放的基础设施生态为长期目标。

Monorepo 用于降低协作成本，独立 Crate 用于保证模块自治，独立发布用于服务不同使用者，可选集成用于避免生态锁定；插件系统则为应用和社区提供受控、可管理、可授权的运行期扩展能力。Ironside UI 是这些能力的组合与使用入口，而不是所有基础能力的唯一使用者。

Ironside 的跨平台基础不是 WebView，而是自有 Component Model、Layout Engine、RenderScene、Renderer 和 Platform Host。GPU 自绘是默认路径，真实原生控件是受能力协商约束的可选路径，Terminal 是独立的一等后端。

**最终目标：开发者使用一套 Rust UI 代码，在不依赖 HTML、CSS、DOM 或 WebView 的前提下，运行于 Ironside 支持的桌面、移动和终端环境；应用可以通过版本化、权限受控的插件系统扩展组件、主题、命令、工具和集成；开发者仍可独立使用 Ironside 生态中的基础 Crate，而不必引入整个 UI 框架。**
