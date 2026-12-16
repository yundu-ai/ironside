# 0013: Agent-First 无头确定性内核、统一语义树与 Sans-I/O 并发模型

为将 AI Agent 与人类确立为 Ironside 的双一等公民，我们决定引入模型无关、可无头独立运行的 **Agent Kernel**，以统一 **Semantic Tree** 取代“UI 树与无障碍树割裂”的旧前提，并通过 Sans-I/O 单写者并发模型与 **Actor** / **Action** / **Capability** / **Approval** 管线统一收口所有人机交互。本决策正式演进 `ADR-001` 的前端单向渲染假设，保留 `ADR-002` 的零依赖本地响应式底座，并修订历史治理文档中关于用户插件扩展视图的边界。

## 决策细节

1. **模型无关的 Headless `Agent Kernel`**：**Agent Kernel** 负责确定性状态演进、语义投影、权限判定、人工审批与审计回放，不内置具体 LLM SDK 或推理编排循环；外部 AI Agent、CLI 与多端 **Renderer** 均作为对等客户端附着于同一内核实例（支持进程内直连与跨进程无头附着）。
2. **统一 `Semantic Tree` 与 8 大标准语义族**：吸收原孤立的 `a11y` 模型，确立 **Semantic Tree** 为 AI Agent、无头自动化、终端降级与系统无障碍的单一语义真相源。借鉴 WAI-ARIA 1.2/1.3 与 WHATWG HTML Elements 分类，在核心定义 8 大标准语义节点族（文档与地标、文本与内联、结构化数据、表单与交互控件、浮层与实时通知、音视频与 **MediaTrack**、**VectorGraphic** 与画布、**Native View Island** 与带模式声明的 `Custom` 节点），但不引入浏览器 DOM/CSS 运行时。音视频解码与帧渲染等重能力通过能力矩阵由可选后端或插件 Provider 注入。
3. **稳定寻址与按需观测**：每个语义节点具备内部 `NodeId` 与声明式稳定路径 **SemanticKey**；外部观测支持摘要视图、按 **SemanticKey**/角色过滤的子树查询，以及基于 **Revision** 的增量补丁订阅。
4. **`Action` 优先与确定性并发**：带 **Actor** 归因的类型化 **Action** 是驱动状态变更的唯一正式入口。内核以单写者顺序消费所有入队 **Action**，每次成功提交递增 **Revision** 并写入 **Action Log**；通过 `expected_revision` 乐观并发校验与渲染面 TTL 软性 **EditLease** 保护人工正在进行的编辑。
5. **统一 `Capability` 与原生 `Approval`**：AI Agent 与 **Plugin** 共用一套 Default-Deny **Capability** 策略引擎；触发确认策略的高风险 **Action** 在内核原生挂起为 **Approval** 单，可由任意附着的人类渲染面裁决，无头环境下按预设策略处理。
6. **Sans-I/O 核与 OS 主线程渲染投影**：**Agent Kernel** 核心状态机零线程、零系统 I/O、零 `tokio` 绑定，仅通过可选 feature 暴露轻量异步 `KernelHandle`。桌面/终端渲染面作为响应式投影客户端运行在各自宿主主线程，通过 `EventLoopProxy` 或多路事件循环异步唤醒重绘；`ironside-reactivity` 继续服务本地视图状态并保持零依赖。
7. **语义优先编程范式（`KernelApp`）与持久化抽象**：应用以零 UI 依赖的 **KernelApp** 为一等入口，附着渲染面时提供开箱即用的默认视图映射，并允许按 **SemanticKey** 注册自定义 **Component** 覆盖视觉呈现。事件日志与快照通过可插拔存储 Trait 抽象，内置内存窗口与 NDJSON 导入/导出，支持基于 `last_revision` 的断线补丁追赶。
8. **修订第三方插件技术边界**：Ironside 官方核心、官方 **Renderer** 与标准 Plugin API 坚守零 HTML/CSS/DOM/WebView 红线；同时明确允许用户侧第三方 **Plugin** 按自身需求通过 **Native View Island** 等受控宿主边界接入外部技术栈，不再对用户私有插件做一刀切禁止。浏览器 **Platform Host**（ADR-0018）可以把 `<canvas>` 与 DOM 输入事件当作宿主管道，但界面不使用 HTML 元素、CSS 或 DOM 布局渲染，不构成对本红线的例外。

## Considered Options

- **内置 LLM 编排与推理循环进 Kernel**：把模型调用、Prompt 编排与多轮 Agent Loop 做进核心。放弃原因：LLM SDK 与模型接口迭代极快且引入重网络依赖，会破坏底层确定性内核的轻量与长寿命定位；编排能力更适合作为上层可选生态包叠加。
- **保留现有 5 种 `WidgetKind` 并把复杂语义留给业务自定义**：保持核心极小。放弃原因：缺少标准表格、表单、媒体轨道与矢量语义会导致每个应用各造一套私有结构，外部 Agent 无法形成跨应用通用理解力。
- **将 `ironside-reactivity` 改造为全锁化 `Arc<RwLock<...>>` 供 Agent 与 UI 直写**：允许外部直接改 `Signal`。放弃原因：容易产生跨线程死锁与画面半更新撕裂，且绕开了 **Action** 权限、审批与审计边界。
- **让 `Agent Kernel` 深度绑定 `tokio` 运行时**：简化内部并发实现。放弃原因：会导致确定性单测和回放变重，同时给移动端同步 FFI（**AppController**）与未来 WASM 嵌入引入沉重的运行时约束。

## Consequences

- `crates/core/src/a11y.rs` 的独立无障碍数据结构将演进合并为统一语义模型；系统无障碍树改为从 **Semantic Tree** 投影生成。
- 桌面 `WinitHost` 与终端 `TerminalHost` 需补齐外部异步唤醒机制以接收来自 **Agent Kernel** 的 **Revision** 变更通知。
- 首版端到端验证聚焦 **Headless + Terminal + Desktop GPU**（以升级后的 `TodoApp` 为首个双端人机协同标杆）；富媒体解码 Provider 与移动端完整桥接在后续阶段增量接入。
