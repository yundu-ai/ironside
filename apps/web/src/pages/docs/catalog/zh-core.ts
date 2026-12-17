import type { DocPage } from "./types"

export const DOC_PAGES_ZH_CORE: DocPage[] = [
  {
    slug: "getting-started",
    group: "getting-started",
    order: 1,
    tag: "01 // 快速开始",
    title: "快速开始与环境要求",
    summary: "安装 Rust 1.85（Edition 2024），直接运行无头 Agent CLI/MCP、桌面 GPU、macOS Native Island 与终端示例。",
    sections: [
      {
        id: "requirements",
        heading: "工具链要求",
        paragraphs: [
          "Ironside 基于 Rust 1.85、Rust Edition 2024 与 Cargo Resolver 3。克隆工作区后可直接通过 Cargo 运行无头 Agent Kernel 或全端 UI 示例，无需 WebView 或前端打包环境。",
        ],
        bullets: [
          "工作区版本：0.4.0（Apache-2.0 开源协议）",
          "最低 Rust 版本：1.85（已在 rust-toolchain.toml 中固定）",
          "无头 Agent CLI 与 MCP stdio 零图形、零窗口、零终端依赖即可直接运行",
          "桌面 GPU 后端需要支持 wgpu 的图形适配器（Metal、Vulkan 或 DirectX 12）",
          "终端后端可通过 crossterm 在任意标准 ANSI 终端中运行",
        ],
      },
      {
        id: "run-examples",
        heading: "运行内置示例",
        paragraphs: ["全部参考示例均位于 crates/ui/examples/，并共享 ironside-ui 中的跨端组件与 TodoKernelApp。"],
        code: {
          filename: "terminal",
          lang: "bash",
          code: `# 最小组件挂载示例
cargo run -p ironside-ui --example hello-world

# Agent-First 无头 CLI 观测（输出受 JSON Schema Draft 2020-12 约束的 JSON）
cargo run -p ironside-ui --example todo-agent -- --json observe

# 启动标准 MCP（JSON-RPC 2.0 stdio）服务端对接 TodoKernelApp
cargo run -p ironside-ui --example todo-agent -- --mcp-stdio

# 将同一 Agent Kernel 附着到终端或桌面 GPU 协同渲染面
cargo run -p ironside-ui --example todo-agent -- --terminal
cargo run -p ironside-ui --example todo-agent -- --gpu

# 交互式终端 / 桌面 GPU Todo List 与 macOS Native View Island 示例
cargo run -p ironside-ui --example todo-list
cargo run -p ironside-ui --example todo-list-gpu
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
    title: "十二包五层扁平工作区架构",
    summary: "按功能域划分的 12 个框架 Crate，严格遵守自上而下的五层单向依赖，第 4 层彼此零横向耦合。",
    sections: [
      {
        id: "layer-model",
        heading: "严格五层单向依赖",
        paragraphs: [
          "crates/* 中的每一个 Crate 均归属 ADR-013 与 ADR-014 确立的五层单向拓扑。下层严禁反向依赖上层，第 4 层平台、渲染后端、插件与协议适配层之间彼此零横向依赖。",
        ],
        table: {
          headers: ["层级", "包含 Crate", "核心职责", "发布到 crates.io"],
          rows: [
            [
              "第 1 层",
              "ironside-reactivity",
              "零依赖 Signal、ReadSignal、WriteSignal 与 Observer 响应式内核",
              "是（1/1）",
            ],
            [
              "第 2 层",
              "ironside-core",
              "纯数据类型、几何、样式、8 大标准语义族 Semantic Tree、Actor/Action/Revision/EditLease/Capability/Approval 契约、RenderScene、Renderer trait 与无障碍投影",
              "是（1/1）",
            ],
            [
              "第 3 层",
              "ironside-kernel, ironside-engine",
              "Sans-I/O 无头确定性 Agent Kernel（ironside-kernel）+ 响应式 UI 运行时、Taffy 布局、命中测试、SceneBuilder 与 memory_renderer（ironside-engine）",
              "是（2/2）",
            ],
            [
              "第 4 层",
              "ironside-platform, render-gpu, render-terminal, widget, widget-macros, plugins, protocol",
              "系统窗口与 Native View Island、wgpu + cosmic-text、crossterm CellBuffer、标准控件库与 semantic_surface、声明式过程宏、统一 Capability 插件运行时，以及 JSON Schema 2020-12 / MCP / CLI 协议适配层",
              "7 个中的 6 个",
            ],
            ["第 5 层", "ironside-ui", "DesktopHost、移动端 AppController 与 TodoKernelApp 多端协同示例", "否（0/1）"],
          ],
        },
      },
      {
        id: "module-rules",
        heading: "文件组织与编码规范",
        bullets: [
          "任意手写生产 Rust 源文件与前端 TS/TSX 源文件严格控制在 500 行以内。",
          "同一职责的多文件模块放入高内聚子目录（<module>/mod.rs + 子模块），避免在父目录平铺重复前缀文件。",
          "模块单元测试放置在同级 tests.rs 或 <file>_tests.rs，不使用 #[path] 属性。",
          "工作区开启 unsafe 代码告警（#![warn(unsafe_code)]）。",
        ],
      },
    ],
  },
  {
    slug: "agent-kernel",
    group: "core-architecture",
    order: 3,
    tag: "03 // AGENT 内核",
    title: "Agent Kernel、统一语义树与协议层",
    summary: "模型无关的 Sans-I/O 确定性 Agent Kernel、8 大标准语义族 Semantic Tree 与权威规范协议适配层。",
    sections: [
      {
        id: "headless-kernel",
        heading: "Sans-I/O 确定性无头内核（ironside-kernel）",
        paragraphs: [
          "ironside-kernel 是零图形、零窗口、零终端、零网络运行时绑定的确定性状态与交互核心。应用通过 KernelApp 声明语义模型与 Action 处理器，所有人类交互与 AI Agent 调用统一汇聚为带模式校验的类型化 Action。",
        ],
        bullets: [
          "单写者 Action 管线：每次成功提交单调递增 Revision 并追加记录至 Action Log。",
          "乐观并发与编辑保护：通过 expected_revision 检测冲突，结合渲染面 TTL 软性 EditLease 保护进行中的人工编辑。",
          "统一权限与原生审批：与 ironside-plugins 共用默认拒绝 Capability 策略引擎，高风险 Action 原生挂起为 Approval 状态机。",
          "确定性补丁与回放：内置可插拔存储抽象、RFC 6902 增量补丁追赶与 NDJSON 离线回放。",
          "可选异步封装：通过独立 feature 暴露运行时无关的 KernelHandle，并为终端与桌面 GPU 提供外部变更唤醒机制。",
        ],
      },
      {
        id: "semantic-tree",
        heading: "统一 Semantic Tree 与 8 大标准语义族",
        paragraphs: [
          "定义于 ironside-core::semantic 的 Semantic Tree 是 AI Agent 观测、无头自动化、终端降级与系统无障碍投影的单一真相源，所有节点通过声明式稳定路径 SemanticKey 进行确定性寻址。",
        ],
        table: {
          headers: ["语义族", "覆盖节点范围", "核心特性"],
          rows: [
            ["文档与地标", "应用区域、导航、标题、页眉页脚", "摘要视图的稳定骨架定位"],
            ["文本与内联", "段落、代码、链接、状态徽章", "无损提取文本语义内容"],
            ["结构化数据", "列表、表格、树视图、键值记录", "大集合折叠与局部子树分页查询"],
            ["表单与交互控件", "按钮、输入框、开关、选择器、滑块", "类型化 Action 与 EditLease 聚焦保护"],
            ["浮层与实时通知", "对话框、浮层、Toast、实时提醒", "优先级播报与原生 Approval 审批承接"],
            ["音视频与 MediaTrack", "音视频节点与 WebVTT 时间戳轨道", "无需解码画面即可供 Agent 与终端读取字幕/章节"],
            ["VectorGraphic 与画布", "结构化矢量图元与语义元数据", "跨渲染器绘制且可被 Agent 直接理解图标/图表"],
            ["Native Island 与 Custom", "原生视图岛与带 Schema 的自定义节点", "受 Draft 2020-12 约束的受控宿主互操作"],
          ],
        },
      },
      {
        id: "protocol-adapters",
        heading: "权威规范协议适配层（ironside-protocol）",
        paragraphs: [
          "ironside-protocol 将外部协议校验与传输依赖隔离在第 4 层，严格落实 ADR-014 冻结的领域权威规范基线。",
        ],
        bullets: [
          "JSON Schema Draft 2020-12：同步校验元模式与真实 Action 入参/出参、Custom 节点与 CLI JSON 输出。",
          "JSON-RPC 2.0 与 MCP（2025-03-26）：stdio 服务端暴露 Semantic Tree 资源、Schema 工具目录与 Revision 变更订阅。",
          "标准化无头 CLI（POSIX / clig.dev）：--json 模式下 stdout 仅输出契约化 JSON、stderr 输出诊断日志并遵循标准退出码。",
        ],
      },
    ],
  },
  {
    slug: "reactivity",
    group: "core-architecture",
    order: 4,
    tag: "04 // 响应式与引擎",
    title: "响应式内核与 UI 引擎",
    summary: "独立零依赖的 Signal / Observer 响应式原语、Widget 树差分运行时、Taffy 布局与语义默认渲染映射。",
    sections: [
      {
        id: "signals",
        heading: "Signal 与 Observer 内核",
        paragraphs: [
          "ironside-reactivity 零外部依赖、零工作区内部依赖，按 ADR-002 可作为独立状态库单独分发。订阅表采用 O(1) 嵌入式双向链表槽位表与合并分配的 SubscriberNode。",
        ],
        bullets: [
          "Signal<T>：持有响应式状态并提供轻量可克隆句柄。",
          "ReadSignal<T> 与 WriteSignal<T>：跨组件边界分离只读与写入能力。",
          "with_observer 与 Subscription：重入安全的细粒度依赖追踪、严格 FIFO 通知顺序与卸载自动退订。",
        ],
      },
      {
        id: "reconciliation",
        heading: "Widget 树差分重建、布局与语义渲染面",
        paragraphs: [
          "ironside-engine 将组件挂载为 Widget 树，通过局部脏子树剪枝加速 Taffy 布局与半开区间命中测试，并提供 Semantic Tree 开箱即用的默认渲染映射及按 SemanticKey 的视图覆盖能力。",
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
]
