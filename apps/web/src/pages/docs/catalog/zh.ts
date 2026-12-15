import type { DocPage } from "./types"

export const DOC_PAGES_ZH: DocPage[] = [
  {
    slug: "getting-started",
    group: "getting-started",
    order: 1,
    tag: "01 // 快速开始",
    title: "快速开始与环境要求",
    summary: "安装 Rust 1.85（Edition 2024），直接运行桌面 GPU、macOS Native Island 与终端示例。",
    sections: [
      {
        id: "requirements",
        heading: "工具链要求",
        paragraphs: [
          "Ironside 基于 Rust 1.85、Rust Edition 2024 与 Cargo Resolver 3。克隆工作区后可直接通过 Cargo 运行示例，无需安装 Node、WebView 或前端打包工具。",
        ],
        bullets: [
          "工作区版本：0.3.1（Apache-2.0 开源协议）",
          "最低 Rust 版本：1.85（已在 rust-toolchain.toml 中固定）",
          "桌面 GPU 后端需要支持 wgpu 的图形适配器（Metal、Vulkan 或 DirectX 12）",
          "终端后端可通过 crossterm 在任意标准 ANSI 终端中运行",
        ],
      },
      {
        id: "run-examples",
        heading: "运行内置示例",
        paragraphs: ["全部四个参考示例均位于 crates/ui/examples/，并共享来自 ironside-ui 的平台无关组件。"],
        code: {
          filename: "terminal",
          lang: "bash",
          code: `# 最小组件挂载示例
cargo run -p ironside-ui --example hello-world

# 交互式终端 Todo List（crossterm + CellBuffer）
cargo run -p ironside-ui --example todo-list

# 桌面 GPU Todo List（wgpu + cosmic-text）
cargo run -p ironside-ui --example todo-list-gpu

# macOS 混合渲染示例（GPU + AppKit Native View Island）
cargo run -p ironside-ui --example native-island-macos`,
        },
      },
      {
        id: "first-component",
        heading: "编写第一个组件",
        paragraphs: [
          "组件实现 Component trait 并从 Signal 句柄读取状态。在 build 过程中读取的任意 Signal 都会自动建立订阅，确保状态变更时仅触发最小范围重建。",
        ],
        code: {
          filename: "crates/ui/examples/hello-world.rs",
          lang: "rust",
          code: `use ironside_ui::*;

struct HelloWorld {
    count: Signal<usize>,
}

impl Component for HelloWorld {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.count.get();
        WidgetNode::container(vec![
            WidgetNode::text(format!("Count: {}", count)),
            WidgetNode::container(vec![WidgetNode::text("Hello, Ironside!")]),
        ])
    }
}

fn main() {
    let _app = Application::new().with_component(HelloWorld { count: signal(0) });
}`,
        },
      },
    ],
  },
  {
    slug: "architecture",
    group: "core-architecture",
    order: 2,
    tag: "02 // 工作区架构",
    title: "五层扁平工作区架构",
    summary: "按功能域划分的 9 个 Crate，严格遵守自上而下的五层单向依赖，彼此零横向耦合。",
    sections: [
      {
        id: "layer-model",
        heading: "严格五层单向依赖",
        paragraphs: [
          "crates/* 中的每一个 Crate 都明确归属五层之一。下层严禁反向依赖上层，第 4 层各渲染后端与平台宿主之间严禁横向依赖。",
        ],
        table: {
          headers: ["层级", "包含 Crate", "核心职责", "发布到 crates.io"],
          rows: [
            ["第 1 层", "ironside-reactivity", "零依赖 Signal、ReadSignal、WriteSignal 与 Observer 响应式内核", "是"],
            [
              "第 2 层",
              "ironside-core",
              "纯数据类型、几何、样式、组件/Widget 协议、RenderScene、Renderer trait、文本与无障碍",
              "是",
            ],
            [
              "第 3 层",
              "ironside-engine",
              "运行时差分重建、焦点与事件冒泡、Taffy 布局、半开区间命中测试、SceneBuilder 与 memory_renderer",
              "是",
            ],
            [
              "第 4 层",
              "ironside-platform, render-gpu, render-terminal, plugins",
              "系统窗口与 Native View Island、wgpu + cosmic-text、crossterm CellBuffer、插件运行时",
              "4 个中的 3 个",
            ],
            [
              "第 5 层",
              "ironside-ui, ironside-xtask",
              "DesktopHost、移动端 AppController、共享 TodoApp 示例与 cargo release 一键发版 CLI",
              "否",
            ],
          ],
        },
      },
      {
        id: "module-rules",
        heading: "文件组织与编码规范",
        bullets: [
          "crates/*/src/**/*.rs 中任意手写生产源文件严格控制在 500 行以内。",
          "同一职责的多文件模块放入高内聚子目录（<module>/mod.rs + 子模块），避免在父目录平铺重复前缀文件。",
          "模块单元测试放置在同级 tests.rs 或 <file>_tests.rs，不使用 #[path] 属性。",
          "工作区开启 unsafe 代码告警（#![warn(unsafe_code)]）。",
        ],
      },
    ],
  },
  {
    slug: "reactivity",
    group: "core-architecture",
    order: 3,
    tag: "03 // 响应式内核",
    title: "响应式内核与运行时",
    summary: "独立零依赖的 Signal / Observer 响应式原语与 Widget 树增量差分运行时。",
    sections: [
      {
        id: "signals",
        heading: "Signal 与 Observer 内核",
        paragraphs: [
          "ironside-reactivity 零外部依赖、零工作区内部依赖，按 ADR-002 设计目标可作为独立状态库单独分发使用。",
        ],
        bullets: [
          "Signal<T>：持有响应式状态并提供轻量可克隆句柄。",
          "ReadSignal<T> 与 WriteSignal<T>：跨组件边界分离只读与写入能力。",
          "Observer 与 Subscription：注册细粒度观察者并在卸载时自动释放订阅。",
        ],
      },
      {
        id: "reconciliation",
        heading: "Widget 树差分重建与事件冒泡",
        paragraphs: [
          "ironside-engine 将组件挂载为语义化 Widget 树，在更新周期追踪节点身份、维护键盘焦点并调度冒泡指针与按键事件。",
        ],
        code: {
          filename: "crates/ui/src/todo_app/mod.rs",
          lang: "rust",
          code: `let all_items = self.state.items.get();
let active_filter = self.state.filter.get();
let remaining = all_items.iter().filter(|item| !item.completed).count();`,
        },
      },
    ],
  },
  {
    slug: "backends",
    group: "rendering-host",
    order: 4,
    tag: "04 // 渲染后端",
    title: "GPU、Native Island 与终端后端",
    summary: "同一份 RenderScene 如何同时驱动 wgpu 表面、系统原生控件与 crossterm CellBuffer。",
    sections: [
      {
        id: "gpu-renderer",
        heading: "GPU 渲染器（wgpu + cosmic-text）",
        paragraphs: [
          "ironside-render-gpu 是桌面与移动端默认渲染后端，将 RenderScene 中的几何图元、裁剪区域、圆角边框与 cosmic-text 字形流直接提交至 wgpu HiDPI 表面与自定义 WGSL 着色器。",
        ],
        bullets: [
          "CI 中可直接借助 wgpu 适配器执行无头图元与文本契约测试。",
          "重绘调度遵循 ADR-004，实现事件驱动的低空闲功耗帧更新。",
          "ironside-engine 内置 MemoryRenderer，提供确定性的纯内存无头契约校验。",
        ],
      },
      {
        id: "shader-system",
        heading: "着色器体系架构（WGSL、Slang 与 SPIR-V）",
        paragraphs: [
          "Ironside 将着色器编写与执行划分为源码层、中间层与运行层三层结构：以 WGSL 为主力语言，可选 Slang 编写跨平台高级着色器，通过 Naga / SPIR-V 反射驱动独立的图形、计算与光追管线。",
        ],
        table: {
          headers: ["层级", "格式 / 组件", "职责"],
          rows: [
            [
              "源码层",
              "WGSL (.wgsl，主力)、GLSL (.vert/.frag/.geom/.tesc/.tese/.comp)、HLSL (.hlsl)、Slang (.slang，可选)",
              "着色器编写格式与共享头文件（.inc、.glslinc、.shader、.material）",
            ],
            [
              "中间层",
              "SPIR-V (.spv)、DXIL (.dxil)",
              "通过 Naga 或 Slang 编译器生成的可移植 Vulkan / DX12 二进制中间表示",
            ],
            [
              "运行层",
              "Shader Modules、Naga / SPIR-V 反射、Pipeline Layout、图形/计算/光追管线与缓存",
              "独立管线管理以及编译产物与 Pipeline Cache 复用",
            ],
          ],
        },
      },
      {
        id: "native-island",
        heading: "Native View Island 原生视图岛",
        paragraphs: [
          "当应用需要输入法文本编辑框、系统选择器或平台原生媒体/Web 视图时，ironside-platform 将真实操作系统控件挂载至 Taffy 求解出的裁剪 Z-order 槽位中（ADR-0011）。",
        ],
        table: {
          headers: ["平台", "宿主工具集", "当前状态"],
          rows: [
            ["macOS", "AppKit (objc2-app-kit)", "实验阶段 · 可直接运行示例"],
            ["Windows", "Win32 HWND", "实验阶段 · 交叉编译门禁验证"],
            ["Linux", "Wayland / X11", "实验阶段 · 交叉编译门禁验证"],
            ["Android / iOS / HarmonyOS", "Android Views / UIKit / ArkUI", "实验阶段 · 原生薄壳模板"],
          ],
        },
      },
      {
        id: "terminal-renderer",
        heading: "终端 Cell 渲染器（crossterm）",
        paragraphs: [
          "ironside-render-terminal 是一等公民第 4 层后端，使用 unicode-width 测量字符宽度，将带样式 Widget 光栅化到二维 CellBuffer 并通过 crossterm 刷新最小 ANSI 差分序列。",
        ],
        code: {
          filename: "terminal",
          lang: "bash",
          code: `cargo run -p ironside-ui --example todo-list`,
        },
      },
    ],
  },
  {
    slug: "plugins",
    group: "rendering-host",
    order: 5,
    tag: "05 // 扩展与移动壳",
    title: "插件系统与移动端薄壳",
    summary: "正式的运行期插件清单协议、能力权限模型与移动端 AppController 薄壳桥接。",
    sections: [
      {
        id: "plugin-runtime",
        heading: "插件 API、清单与宿主运行时",
        paragraphs: [
          "ironside-plugins 通过显式清单、具名扩展点与能力权限声明（UI、文件、网络）将第三方扩展隔离在宿主 Extension Registry 边界之内。",
        ],
        bullets: [
          "api.rs：宿主服务 trait 与扩展贡献注册协议",
          "manifest.rs：结构化插件清单解析与能力权限模型",
          "runtime.rs：插件加载、初始化与卸载的宿主生命周期管理",
        ],
      },
      {
        id: "mobile-shells",
        heading: "移动端 AppController 桥接",
        paragraphs: [
          "platform-shells/ 提供面向 Android、iOS 与 HarmonyOS 的轻量原生宿主模板，将系统生命周期、输入与表面回调转发至 ironside-ui 的 AppController。",
        ],
      },
    ],
  },
  {
    slug: "glossary",
    group: "reference",
    order: 6,
    tag: "06 // 术语表",
    title: "核心领域术语表",
    summary: "Component、Widget Tree、RenderScene、SceneBuilder 与 Platform Host 的权威定义。",
    sections: [
      {
        id: "core-terms",
        heading: "框架核心概念",
        table: {
          headers: ["术语", "规范定义"],
          rows: [
            ["Component", "开发者编写的可组合 Rust 单元，声明属性、Signal 状态与 build 构建逻辑。"],
            ["Widget", "挂载在 Widget 树中、由核心引擎运行时管理的组件实例。"],
            ["Layout Engine", "基于 Taffy 的几何布局求解器，根据布局约束计算每个节点的位置与尺寸。"],
            ["RenderScene", "与渲染后端无关的视觉指令集合，包含几何图元、裁剪、变换、颜色与文本流。"],
            ["SceneBuilder", "将带样式的 Widget 树与 Taffy 计算几何翻译为 RenderScene。"],
            ["Native View Island", "按 Taffy 计算坐标嵌入 GPU 渲染表面的系统原生控件槽位。"],
            ["CellBuffer", "由 ironside-render-terminal 维护并执行最小差分刷新的二维字符网格。"],
          ],
        },
      },
    ],
  },
  {
    slug: "adrs",
    group: "reference",
    order: 7,
    tag: "07 // 架构决策",
    title: "架构决策记录（ADR）",
    summary: "仓库 docs/adr/ 目录下 ADR-001 至 ADR-012 完整架构决策索引。",
    sections: [
      {
        id: "adr-catalog",
        heading: "ADR-001 至 ADR-012 索引",
        paragraphs: ["Ironside 的每一项核心架构边界均在 docs/adr/ 中记录了背景、取舍与决策依据。"],
        table: {
          headers: ["编号", "决策主题", "源文件"],
          rows: [
            ["ADR-001", "Widget Tree、Layer Tree 与 RenderScene 分离", "docs/adr/001-widget-tree-layer-tree-render-scene.md"],
            ["ADR-002", "异步响应式模型与独立响应式内核", "docs/adr/002-async-reactivity.md"],
            ["ADR-003", "插件系统技术选型与运行期边界", "docs/adr/003-plugin-system-technology.md"],
            ["ADR-004", "GPU 渲染器按需重绘策略", "docs/adr/004-gpu-renderer-redraw.md"],
            ["ADR-005", "一等公民终端渲染器设计", "docs/adr/005-terminal-renderer.md"],
            ["ADR-006", "运行时动态主题切换架构", "docs/adr/006-theme-runtime-switch.md"],
            ["ADR-007", "与现有 Rust 及跨平台 UI 框架对比", "docs/adr/007-comparison-with-existing-frameworks.md"],
            ["ADR-008", "PoC 概念验证计划", "docs/adr/008-poc-validation-plan.md"],
            ["ADR-009", "自包含样式化 Widget 树模型", "docs/adr/0009-self-contained-styled-widget-tree.md"],
            ["ADR-010", "渲染器宿主边界与终端后端协议", "docs/adr/0010-renderer-host-boundaries-and-terminal-backend.md"],
            ["ADR-011", "Native Island Z-order 合成与移动端 AppController", "docs/adr/0011-native-island-zorder-and-mobile-app-controller.md"],
            ["ADR-012", "9 包扁平工作区收敛整合", "docs/adr/0012-flat-workspace-consolidation.md"],
          ],
        },
      },
    ],
  },
  {
    slug: "release",
    group: "reference",
    order: 8,
    tag: "08 // 门禁与发布",
    title: "CI 质量门禁与 cargo release",
    summary: "本地一键复现全量工作区质量门禁，并按拓扑顺序发布 6 个核心 Crate。",
    sections: [
      {
        id: "quality-gates",
        heading: "提交前必跑质量门禁",
        paragraphs: ["Linux 与 Windows 的平台门控 Native View Island 代码通过跨目标 Clippy 与本机检查一并校验。"],
        code: {
          filename: "ci-gates.sh",
          lang: "bash",
          code: `cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked
cargo build -p ironside-ui --examples --locked`,
        },
      },
      {
        id: "release-cli",
        heading: "自动化发版 CLI（crates/xtask）",
        paragraphs: [
          "零外部依赖的 ironside-xtask 统一编排版本号升级、Cargo.lock 同步、全量质量门禁与 GitHub Actions 发布流程，自动发布 6 个核心 Crate：ironside-reactivity、ironside-core、ironside-engine、ironside-platform、ironside-render-gpu 与 ironside-render-terminal。",
        ],
        code: {
          filename: "release.sh",
          lang: "bash",
          code: `# 本地演练（升级版本、同步锁文件、执行全量门禁与打包干跑，结束后自动还原）
cargo release 0.3.2 --dry-run

# 正式发布（改版本 -> 全量门禁 -> commit -> 打 v0.3.2 标签 -> 推送触发 GitHub Actions）
cargo release 0.3.2 --push`,
        },
      },
    ],
  },
]
