import type { DocPage } from "./types"

export const DOC_PAGES_ZH_REFERENCE: DocPage[] = [
  {
    slug: "backends",
    group: "rendering-host",
    order: 5,
    tag: "05 // 渲染后端",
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
          "CI 中可直接借助 wgpu 适配器执行无头图元与文本契约测试（Linux 环境配合 Mesa Lavapipe）。",
          "重绘调度遵循 ADR-004，并通过 EventLoopProxy 支持 Agent Kernel 外部异步唤醒。",
          "ironside-engine 内置 MemoryRenderer，提供确定性的纯内存无头契约校验。",
        ],
      },
      {
        id: "ui-test-seam",
        heading: "无头界面测试 Seam（UiTestHarness）",
        paragraphs: [
          "ironside_widget::UiTestHarness 是替代 SSR 快照测试的官方无头界面测试工具。无需 GPU 或系统窗口，即可在固定逻辑视口下挂载任意 Component，注入指针、键盘与 IME 事件，并对投影后的 SemanticTree 角色或 RenderScene 绘制调用执行确定性断言。",
        ],
        bullets: [
          "覆盖文本框输入与中文 IME 提交、DataTable 多选断言以及模态对话框打开/Esc 关闭流程。",
          "可运行示例位于 crates/widget/tests/ui_test_seam_examples.rs 与 docs/testing-ui-seam.md。",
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
          "当应用需要输入法文本编辑框、系统选择器或用户侧插件接入的外部宿主视图时，ironside-platform 将真实操作系统控件挂载至 Taffy 求解出的裁剪 Z-order 槽位中（ADR-011 与 ADR-013）。",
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
          "ironside-render-terminal 是一等公民第 4 层后端，使用 unicode-width 测量字符宽度，将带样式 Widget 光栅化到二维 CellBuffer 并刷新最小 ANSI 差分，同时支持附着 Agent Kernel 后的外部唤醒通道。",
        ],
        code: {
          filename: "terminal",
          lang: "bash",
          code: `cargo run -p ironside-ui --example todo-agent -- --terminal`,
        },
      },
    ],
  },
  {
    slug: "plugins",
    group: "rendering-host",
    order: 6,
    tag: "06 // 扩展与移动壳",
    title: "插件系统与移动端薄壳",
    summary:
      "正式的运行期插件清单协议、与 Agent Kernel 共用的默认拒绝 Capability 模型与移动端 AppController 薄壳桥接。",
    sections: [
      {
        id: "plugin-runtime",
        heading: "插件 API、清单与统一 Capability 运行时",
        paragraphs: [
          "ironside-plugins 通过显式清单、具名扩展点以及与 ironside-kernel 共用的默认拒绝 Capability 策略模型，将第三方扩展隔离在受控宿主边界之内。",
        ],
        bullets: [
          "api.rs：宿主服务 trait 与扩展贡献注册协议",
          "manifest.rs：复用 ironside-core::agent 权限契约的结构化插件清单解析",
          "runtime.rs：执行统一默认拒绝 Capability 鉴权的宿主生命周期管理",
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
    order: 7,
    tag: "07 // 术语表",
    title: "核心领域术语表",
    summary: "Agent Kernel、Semantic Tree、Action 治理原语与 Component / RenderScene / Platform Host 的权威定义。",
    sections: [
      {
        id: "agent-terms",
        heading: "Agent 内核与语义交互术语",
        table: {
          headers: ["术语", "规范定义"],
          rows: [
            [
              "Agent Kernel",
              "模型无关、可无头独立运行的确定性状态与交互核心，维护 Semantic Tree、调度 Action 并执行 Capability 与 Approval 治理。",
            ],
            [
              "Semantic Tree",
              "与布局几何和具体 Renderer 解耦的统一语义真相源，包含 8 大标准语义族，同时服务 AI Agent、无头自动化与无障碍投影。",
            ],
            ["SemanticKey", "赋予 Semantic Tree 节点的声明式稳定语义路径标识，用于跨刷新与跨会话确定性寻址。"],
            [
              "Actor",
              "向 Agent Kernel 发起观测或操作的主体身份（人类、AI Agent、系统或插件），用于归因、并发控制、鉴权与审计。",
            ],
            [
              "Action",
              "携带类型化 Schema 契约与 Actor 归因的语义操作原语，是驱动 Agent Kernel 状态变更的唯一正式入口。",
            ],
            ["Revision", "每次成功提交 Action 后单调递增的状态版本号，用于乐观并发校验、冲突检测与增量补丁同步。"],
            [
              "EditLease",
              "渲染面为人类正在聚焦编辑的语义节点声明的 TTL 软性租约，防止并发 Action 静默覆盖进行中的人工编辑。",
            ],
            ["Capability", "Agent Kernel 与 Plugin 共用的默认拒绝权限单元，约束可观测语义范围与可执行 Action。"],
            ["Approval", "高风险 Action 触发确认策略时由 Agent Kernel 原生创建的挂起审批单及其裁决状态机。"],
            ["Action Log", "按 Revision 顺序记录的确定性变更与审计日志，支持 NDJSON 离线回放与断线增量追赶。"],
            ["KernelApp", "零界面依赖的语义优先应用定义，封装状态、带契约 Action 处理器及 Semantic Tree 投影。"],
            [
              "Protocol Adapter",
              "位于 Agent Kernel 外围的权威规范接入层（ironside-protocol），负责 JSON Schema 2020-12、MCP 与 CLI 校验映射。",
            ],
            [
              "MediaTrack",
              "附属于音视频语义节点的带时间戳轨道元数据（字幕、章节、音频描述），供 Agent 与终端直接读取。",
            ],
            ["VectorGraphic", "由结构化矢量图元与语义元数据组成的图形节点，兼顾跨端渲染与 Agent 语义理解。"],
          ],
        },
      },
      {
        id: "core-terms",
        heading: "核心 UI 与渲染概念",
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
    order: 8,
    tag: "08 // 架构决策",
    title: "架构决策记录（ADR）",
    summary: "仓库 docs/adr/ 目录下 ADR-001 至 ADR-018 完整架构决策索引。",
    sections: [
      {
        id: "adr-catalog",
        heading: "ADR-001 至 ADR-018 索引",
        paragraphs: ["Ironside 的每一项核心架构边界均在 docs/adr/ 中记录了背景、候选方案取舍与决策影响。"],
        table: {
          headers: ["编号", "决策主题", "源文件"],
          rows: [
            [
              "ADR-001",
              "Widget Tree、Layer Tree 与 RenderScene 分离",
              "docs/adr/001-widget-tree-layer-tree-render-scene.md",
            ],
            ["ADR-002", "异步响应式模型与独立响应式内核", "docs/adr/002-async-reactivity.md"],
            ["ADR-003", "插件系统技术选型与运行期边界", "docs/adr/003-plugin-system-technology.md"],
            ["ADR-004", "GPU 渲染器按需重绘策略", "docs/adr/004-gpu-renderer-redraw.md"],
            ["ADR-005", "一等公民终端渲染器设计", "docs/adr/005-terminal-renderer.md"],
            ["ADR-006", "运行时动态主题切换架构", "docs/adr/006-theme-runtime-switch.md"],
            ["ADR-007", "与现有 Rust 及跨平台 UI 框架对比", "docs/adr/007-comparison-with-existing-frameworks.md"],
            ["ADR-008", "PoC 概念验证计划", "docs/adr/008-poc-validation-plan.md"],
            ["ADR-009", "自包含样式化 Widget 树模型", "docs/adr/0009-self-contained-styled-widget-tree.md"],
            [
              "ADR-010",
              "渲染器宿主边界与终端后端协议",
              "docs/adr/0010-renderer-host-boundaries-and-terminal-backend.md",
            ],
            [
              "ADR-011",
              "Native Island Z-order 合成与移动端 AppController",
              "docs/adr/0011-native-island-zorder-and-mobile-app-controller.md",
            ],
            [
              "ADR-012",
              "9 包扁平工作区收敛整合（已由 ADR-014 演进替代）",
              "docs/adr/0012-flat-workspace-consolidation.md",
            ],
            [
              "ADR-013",
              "Agent-First 无头确定性内核、统一语义树与 Sans-I/O 并发模型",
              "docs/adr/0013-agent-first-headless-kernel-and-semantic-tree.md",
            ],
            [
              "ADR-014",
              "外部接入权威规范基线与 11 包五层 Workspace 拓扑",
              "docs/adr/0014-external-contract-standards-and-workspace-topology.md",
            ],
            [
              "ADR-015",
              "应用开发者组件 API、ironside-widget 控件库与组件语义投影",
              "docs/adr/0015-app-component-api-and-controls-ownership.md",
            ],
            [
              "ADR-016",
              "输入事件模型：指针生命周期、滚轮、IME、拖放、快捷键与剪贴板",
              "docs/adr/0016-input-event-model.md",
            ],
            ["ADR-017", "覆盖层栈、绝对定位与锚定定位", "docs/adr/0017-overlay-stack-and-layering.md"],
            ["ADR-018", "WebAssembly 支持：无头层、浏览器宿主与 WASI 组件", "docs/adr/0018-webassembly-support.md"],
          ],
        },
      },
      {
        id: "adr-013-summary",
        heading: "ADR-013：Agent-First 无头内核与统一语义树",
        paragraphs: [
          "确立人类与 AI Agent 双一等公民地位：引入模型无关的 Sans-I/O Agent Kernel，以 8 大标准语义族 Semantic Tree 统一替代孤立无障碍树，并通过 Action、Revision、EditLease、默认拒绝 Capability、Approval 与 Action Log 收口所有人机状态变更。",
        ],
      },
      {
        id: "adr-014-summary",
        heading: "ADR-014：外部规范基线与 11 包五层拓扑",
        paragraphs: [
          "在五层单向依赖架构中新增第 3 层 ironside-kernel 与第 4 层 ironside-protocol，将工作区正式演进为 11 包，并冻结 7 类外部接入边界权威规范（JSON Schema Draft 2020-12、JSON-RPC 2.0 / MCP、WAI-ARIA / WHATWG 语义分类、RFC 6902 JSON Patch 与 POSIX / clig.dev CLI 规范）。",
        ],
      },
    ],
  },
  {
    slug: "release",
    group: "reference",
    order: 9,
    tag: "09 // 质量门禁",
    title: "CI 质量门禁与发布包清单",
    summary: "在本地复现全量工作区质量门禁，并了解按拓扑顺序发布到 crates.io 的 10 个核心 Crate。",
    sections: [
      {
        id: "quality-gates",
        heading: "提交前必跑质量门禁",
        paragraphs: [
          "Linux 与 Windows 平台门控 Native View Island 代码通过三目标 Clippy 与全量测试、示例构建及前端门禁一并校验。",
        ],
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
        id: "published-crates",
        heading: "crates.io 发布包清单",
        paragraphs: [
          "10 个核心 Crate 按分层拓扑顺序发布至 crates.io：ironside-reactivity、ironside-core、ironside-kernel、ironside-engine、ironside-platform、ironside-render-gpu、ironside-render-terminal、ironside-widget-macros、ironside-widget 与 ironside-protocol；ironside-plugins 与 ironside-ui 通过 publish = false 保持工作区内部使用。",
        ],
        code: {
          filename: "package-check.sh",
          lang: "bash",
          code: `# 校验全部可发布 Crate 的 crates.io 打包完整性
cargo publish --workspace --dry-run --locked`,
        },
      },
    ],
  },
]
