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
          "可运行示例位于 crates/widget/tests/ui_test_seam_examples.rs。",
        ],
      },
      {
        id: "shader-system",
        heading: "GPU 渲染管线架构（WGSL 与 wgpu）",
        paragraphs: [
          "Ironside 的 GPU 后端（`ironside-render-gpu`）直接构建在 `wgpu` 与纯 WGSL 着色器之上，提供线性/sRGB 色彩空间、4x MSAA、圆角 SDF 裁剪、纯 Rust GPU 矢量三角化（`tessellate` + `tiny-skia` 软件兜底）、持久化顶点/实例缓冲池、ROI Dual-Kawase 背景模糊与 64px 分桶图层池。",
        ],
        table: {
          headers: ["阶段", "实现组件", "职责"],
          rows: [
            [
              "着色器",
              "纯 WGSL（`shader.wgsl`），由 wgpu / Naga 编译",
              "圆角矩形、渐变、圆角 SDF 裁剪、纹理与字形图集采样及 ROI 背景模糊",
            ],
            [
              "文本与图集",
              "cosmic-text + 512 项 LRU 塑形缓存 + Skyline LRU 字形图集",
              "亚像素对齐文本排版、字体回退链与有界显存字形图集管理",
            ],
            [
              "图形后端",
              "Metal（macOS/iOS）、Vulkan（Linux/Android/Windows）、DX12（Windows）",
              "零 Web 运行时的原生跨平台硬件加速渲染",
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
            ["macOS", "AppKit (objc2-app-kit) 委托回调与自定义原生岛", "已验证 · Metal CI 与像素黄金基线"],
            ["Windows", "Win32 HWND 与自定义原生岛", "已验证 · DX12 CI 与交叉编译门禁"],
            ["Linux", "Wayland / X11 自定义原生岛 + D-Bus", "已验证 · Vulkan / lavapipe CI"],
            ["HarmonyOS", "ArkUI XComponent（N-API + C-API）", "已验证（Verified）· 真机验收与宿主流水线就绪"],
            ["iOS", "UIKit（58 符号 C-FFI，Metal 120Hz）", "部分验证（Partial）· 模拟器 CI 与 XCFramework 流水线"],
            ["Android", "Android Views（58 符号 C-FFI + JNI）", "脚手架（Scaffold）· ABI 对齐与 Gradle 构建脚本就绪"],
            [
              "Web 浏览器端 / DOM",
              "不支持生产交付（wasm-debug-host 仅限开发调试）",
              "不支持 · Native Atom AOT 边界",
            ],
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
          "api/：宿主服务 trait 与扩展贡献注册协议",
          "manifest/：复用 ironside-core::agent 权限契约的结构化插件清单解析",
          "runtime/：执行统一默认拒绝 Capability 鉴权的宿主生命周期管理",
          "wasm/：可选 Wasmtime 沙箱宿主，隔离不可信插件执行",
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
            [
              "Native Atom",
              "七大原生平台（六大原生 OS 平台 + 嵌入式 MCU）上的最细粒度原生渲染与交互原语（GPU/嵌入式绘制图元 + 操作系统原生控件原子）；未来若提供类 Web DOM 声明式编译前端，仅允许编译期 AOT 降低为 Native Atom 原生程序，运行期零 WebView 与零浏览器 DOM（ADR-026）。",
            ],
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
    summary: "核心架构决策索引（ADR-001 至 ADR-031；完整历史 ADR 归档于 Git 提交 3856a9a）。",
    sections: [
      {
        id: "adr-catalog",
        heading: "ADR-001 至 ADR-031 索引",
        paragraphs: ["Ironside 的每一项核心架构边界均记录了背景、候选方案取舍与决策影响。下表列出的 docs/adr/*.md 均为 Git 提交 3856a9a 的历史归档路径，而非当前工作树文件。"],
        table: {
          headers: ["编号", "决策主题", "Git 归档路径（3856a9a）"],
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
              "外部接入权威规范基线与五层 Workspace 拓扑",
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
            [
              "ADR-018",
              "WebAssembly 支持：仅无头 WASI 与开发调试（生产浏览器宿主已由 ADR-024 / ADR-026 废止）",
              "docs/adr/0018-webassembly-support.md",
            ],
            ["ADR-019", "Debug Mode、零残留剔除与 Inspector", "docs/adr/0019-debug-mode-and-inspector.md"],
            [
              "ADR-020",
              "Agent Skills、统一 `is` CLI 与 MCP 2026-07-28 协议升级",
              "docs/adr/0020-skills-cli-and-mcp-2026-07-28.md",
            ],
            [
              "ADR-021",
              "GPU 渲染缓冲池化、ROI Dual-Kawase 模糊、字形图集与线性 sRGB 色彩管线",
              "docs/adr/0021-gpu-resource-pooling-and-compositing-pipeline.md",
            ],
            [
              "ADR-022",
              "响应式图人体工学与运行时托管组件持久局部状态",
              "docs/adr/0022-reactivity-ergonomics-and-retained-component-state.md",
            ],
            [
              "ADR-023",
              "跨平台宿主解耦、移动端坐标不变量与实证能力矩阵",
              "docs/adr/0023-cross-platform-decoupling-and-verified-feature-matrix.md",
            ],
            [
              "ADR-024",
              "纯原生六端渲染红线与生产级跨平台演进架构",
              "docs/adr/0024-native-six-platform-boundary-and-production-architecture.md",
            ],
            [
              "ADR-025",
              "iOS 原生生产宿主、ProMotion 120Hz 与 XCFramework 真机交付流水线",
              "docs/adr/0025-ios-native-production-host-and-device-pipeline.md",
            ],
            [
              "ADR-026",
              "生产零 WebView/DOM 禁令、Web WASM 仅限开发调试与 Web DOM AOT 至 Native Atom",
              "docs/adr/0026-web-dom-aot-to-native-atom-and-zero-webview-production-gate.md",
            ],
            [
              "ADR-027",
              "六大原生平台去子进程化系统集成、三端 ABI 单源门禁与分发打包标准",
              "docs/adr/0027-six-native-platforms-os-integration-and-abi-gates.md",
            ],
            [
              "ADR-028",
              "Android 与 HarmonyOS 原生真机闭环、系统 CJK 字体发现与上机验收门禁",
              "docs/adr/0028-android-and-harmonyos-native-device-pipelines.md",
            ],
            [
              "ADR-029",
              "独立渲染提交线程、持久化 GPU 管线缓存、局部脏区与纯 CPU SoftwareRenderer",
              "docs/adr/0029-decoupled-render-thread-pipeline-cache-and-software-renderer.md",
            ],
            [
              "ADR-030",
              "声明式单一真源跨语言 ABI 代码生成（xtask bindgen 与 __counted_by）",
              "docs/adr/0030-declarative-cross-language-abi-codegen.md",
            ],
            [
              "ADR-031",
              "六大原生平台零拷贝硬件媒体管线与桌面三端安全自动更新闭环",
              "docs/adr/0031-zero-copy-hardware-media-and-desktop-auto-update.md",
            ],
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
        heading: "ADR-014：外部规范基线与五层工作区拓扑",
        paragraphs: [
          "确立五层单向依赖工作区拓扑（现已演进为 22 包五层架构、19 个可发布包），并冻结外部接入边界权威规范（JSON Schema Draft 2020-12、JSON-RPC 2.0 / MCP 2026-07-28、WAI-ARIA / WHATWG 语义分类、RFC 6902 JSON Patch 与 POSIX / clig.dev CLI 规范）。",
        ],
      },
      {
        id: "adr-024-026-summary",
        heading: "ADR-024、ADR-026 与 ADR-044：纯原生七端、零 WebView 与 Native Atom AOT",
        paragraphs: [
          "官方生产 GUI 目标严格限定为 Windows / macOS / Linux / Android / iOS / HarmonyOS / 嵌入式 MCU（ESP32）七大原生平台外加终端与无头协议。明确不支持 Web 浏览器端生产交付，wasm-debug-host 隔离在默认关闭的开发特性下，由 ironside-xtask 强制审计零 Web DOM/WebView 依赖与产物，未来类 Web 声明式语法仅允许编译期 AOT 降低为 Native Atom 原生程序。",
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
    summary: "在本地复现与 GitHub Actions release.yml 完全同源的 22 包统一发版门禁，并了解按五层单向拓扑顺序发布到 crates.io 的 19 个核心 Crate。",
    sections: [
      {
        id: "quality-gates",
        heading: "提交前与统一发版门禁",
        paragraphs: [
          "本地 `cargo release <version> --dry-run` 与线上 GitHub Actions `release.yml` 共用同一份 `cargo xtask verify-release` 单一真源门禁，完整覆盖代码格式、8/8 零残留架构审计、多目标 Clippy（宿主 + Linux/Windows + WASM）、最小切片零 winit/Web DOM 校验、全量与 wasm32-wasip2/可选特性测试、示例运行、ABI bindgen 零漂移校验及 crates.io 打包干跑。",
        ],
        code: {
          filename: "ci-gates.sh",
          lang: "bash",
          code: `# 快速运行 8/8 架构、零残留与源码结构审计
cargo xtask audit

# 一键运行与 ci.yml / web.yml 对齐的本地 CI 门禁
cargo gate:crates
cargo gate:web
cargo gate:all

# 运行完整统一发版门禁（与 GitHub Actions release.yml 100% 同源）
cargo run -p ironside-xtask --locked -- verify-release --allow-dirty`,
        },
      },
      {
        id: "published-crates",
        heading: "crates.io 发布包清单",
        paragraphs: [
          "19 个可发布 Crate 按五层单向拓扑顺序发布至 crates.io：ironside-reactivity、ironside-debug、ironside-core、ironside-kernel、ironside-engine、ironside-platform、ironside-plugins、ironside-updater、ironside-render-embedded、ironside-render-gpu、ironside-render-pdf、ironside-render-software、ironside-render-terminal、ironside-widget-macros、ironside-widget、ironside-protocol、ironside、ironside-devtools 与 ironside-cli；ironside-testing、ironside-ui 与 ironside-xtask 通过 publish = false 保留为工作区内部包。",
        ],
        code: {
          filename: "package-check.sh",
          lang: "bash",
          code: `# 校验全部 19 个可发布 Crate 的 crates.io 打包完整性
cargo publish --workspace --dry-run --locked`,
        },
      },
    ],
  },
]
