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
          "工作区版本：0.8.1（Apache-2.0 开源协议）",
          "最低 Rust 版本：1.85（在根 Cargo.toml 中通过 rust-version = \"1.85\" 声明，rust-toolchain.toml 跟踪 stable）",
          "无头 Agent CLI 与 MCP stdio 零图形、零窗口、零终端依赖即可直接运行",
          "桌面 GPU 后端需要支持 wgpu 的图形适配器（Metal、Vulkan 或 DirectX 12）",
          "终端后端可通过 crossterm 在任意标准 ANSI 终端中运行",
        ],
      },
      {
        id: "run-examples",
        heading: "运行内置示例",
        paragraphs: [
          "推荐从轻量公开单包入口 ironside（crates/ironside/examples/）起步，也可运行工作区内置展示包 ironside-ui（crates/ui/examples/）中的全端参考示例与 TodoKernelApp。",
        ],
        code: {
          filename: "terminal",
          lang: "bash",
          code: `# 轻量公开单包入口桌面 Counter 示例（ironside）
cargo run -p ironside --example counter --locked

# 最小组件挂载示例（工作区内置展示包 ironside-ui）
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
          "编写声明式界面时，优先推荐使用 ironside-widget-macros 提供的 rsx! 过程宏（经 ironside::prelude::* 直接导出）——零运行期开销直编译为原生控件树。组件实现 Component trait，从 Copy Signal 句柄读取状态，并通过 run_window 启动窗口；build 过程中读取的任意 Signal 都会自动建立订阅，确保状态变更时仅触发最小范围重建。",
        ],
        code: {
          filename: "crates/ironside/examples/counter.rs",
          lang: "rust",
          code: `use ironside::prelude::*;

struct Counter(Signal<usize>);

impl Component for Counter {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.0;
        rsx! {
            <Col surface p={20} gap={12}>
                <Row items-center gap={12}>
                    <Text title_md>"Count: " {count.get()}</Text>
                    <Spacer />
                    <PrimaryButton on_click={count.updater(|n| *n += 1)}>"Increment"</PrimaryButton>
                </Row>
                <Text muted>"Pure-native Ironside counter with default AccessKit."</Text>
            </Col>
        }
    }
}

fn main() {
    run_window("Ironside Counter", 420, 180, Counter(signal(0))).unwrap();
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
    title: "二十二包五层单向工作区架构",
    summary: "按功能域划分的 22 个工作区 Crate，严格遵守五层单向依赖，面向七大原生平台（桌面 / 移动 / 鸿蒙 / 嵌入式 MCU）+ Terminal / Headless，明确不支持生产 Web 浏览器端。",
    sections: [
      {
        id: "layer-model",
        heading: "严格五层单向依赖",
        paragraphs: [
          "crates/* 中的全部 22 个 Crate 归属 ADR-013、ADR-014、ADR-019、ADR-020、ADR-024、ADR-029 与 ADR-045 确立的五层单向拓扑（五大渲染后端收敛于 crates/render/*，可选重型扩展归入 crates/extras/*）。下层严禁反向依赖上层，第 4 层彼此零横向依赖（仅按 ADR-015 豁免 ironside-widget -> ironside-widget-macros）。",
          "官方生产 GUI 渲染目标严格限定为七大原生平台（Windows / macOS / Linux / Android / iOS / HarmonyOS / 嵌入式 MCU），外加 Terminal TUI 与 Headless CLI / MCP。明确不支持 Web 浏览器端生产交付：`wasm-debug-host` 仅限默认关闭的开发期调试；未来若提供类 Web 声明式语法，仅允许编译期 AOT 降低为各平台 Native Atom 原生二进制（ADR-024 / ADR-026）。",
        ],
        table: {
          headers: ["层级", "包含 Crate", "核心职责", "发布到 crates.io"],
          rows: [
            [
              "第 1 层",
              "ironside-reactivity, ironside-debug",
              "零依赖 Signal/Scope/Memo/Effect 响应式内核、发布构建零残留 Debug Event 与 Reactivity/Cache/Storage/Network 探针 Trait",
              "是（2/2）",
            ],
            [
              "第 2 层",
              "ironside-core",
              "纯数据类型、几何、样式（含原生 Position::Sticky）、System UI 契约（WindowInsets/SafeArea/SystemBars）、CLDR i18n、8 大标准语义族 Semantic Tree、RenderScene 与无障碍投影",
              "是（1/1）",
            ],
            [
              "第 3 层",
              "ironside-kernel, ironside-engine",
              "Sans-I/O 无头确定性 Agent Kernel（ironside-kernel）+ 响应式 UI 运行时、组件持久状态、Taffy 布局、原生 Sticky 吸顶、LazyAsset、命中测试、SceneBuilder 与 memory_renderer（ironside-engine）",
              "是（2/2）",
            ],
            [
              "第 4 层",
              "platform, extras/updater, render/{gpu,software,pdf,embedded,terminal}, widget, widget-macros, plugins, protocol",
              "可选 winit-host 与零子进程桌面服务、独立 Ed25519+rustls 自动更新包、五大渲染后端（wgpu / CPU tiny-skia / PDF 1.4 / `#![no_std]` Embedded BinaryV1 / crossterm）、可裁剪控件库与 `rsx!`、Wasmtime 插件运行时及 22 份 JSON Schema / MCP 2026-07-28 适配层",
              "是（11/11）",
            ],
            [
              "第 5 层",
              "ironside, ironside-ui, ironside-devtools, ironside-testing, ironside-cli, ironside-xtask",
              "单包公开入口（`ironside`）、58 符号移动端 AppController 门面（`ironside-ui`）、实时 7 面板 Web DevTools/Perfetto/Inspector（`ironside-devtools`）、无头 TestHarness（`ironside-testing`）、`is` CLI 与 `is mcp`（`ironside-cli`）及统一 `verify-release` / 8/8 审计门禁（`ironside-xtask`）",
              "6 个中的 3 个",
            ],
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
          "JSON-RPC 2.0 与 MCP（2026-07-28，向后兼容 2025-03-26）：stdio、Unix Socket、Win32 Named Pipe 与 Streamable HTTP /mcp 服务端暴露 Semantic Tree 资源、Schema 工具目录与 Revision 变更订阅。",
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
          "Signal<T>：轻量级 Copy 代际 Arena 句柄，闭包可直接捕获而无需手动 .clone()。",
          "ReadSignal<T> 与 WriteSignal<T>：跨组件边界分离只读与写入能力。",
          "Scope、Memo<T>、Effect 与 batch：结构化作用域回收、无毛刺派生缓存、响应式副作用与多信号原子批量更新。",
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
