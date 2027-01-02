# Ironside

面向人类与 AI Agent 双主体的 Rust-first 跨平台应用与混合渲染框架，官方核心与渲染器不依赖 HTML、CSS、DOM 或 WebView，用户侧可通过插件按需接入外部技术。

## Language

### Agent 内核与语义交互层

**Agent Kernel**：
模型无关、可无头独立运行的确定性状态与交互核心，负责维护 **Semantic Tree**、调度 **Action**、执行 **Capability** 策略与 **Approval** 状态机，并协调多端 **Renderer** 与外部客户端的附着。
_Avoid_: LLM Runtime、编排器（Orchestrator）、AI 引擎

**Semantic Tree**：
与布局几何和具体 **Renderer** 解耦的统一语义真相源，描述应用当前的语义节点、角色、状态与可执行 **Action**，同时服务于 AI Agent 感知、无头自动化与无障碍树投影。
_Avoid_: Accessibility Tree（现为其投影视图）、DOM Tree

**SemanticKey**：
赋予 **Semantic Tree** 节点的声明式稳定语义路径标识，用于跨刷新与跨会话的确定性寻址，独立于运行期临时分配的内部节点序号。
_Avoid_: WidgetId（易漂移的运行期内部 ID）、CSS Selector

**MediaTrack**：
附属于音视频语义节点的带时间戳轨道语义对象（字幕、章节、音频描述等），使 AI Agent、无头环境与 **Terminal Renderer** 无需解码画面即可直接读取媒体内容。
_Avoid_: Subtitle（范围过窄，遗漏章节与描述轨道）

**VectorGraphic**：
由结构化矢量图元与语义元数据组成的图形节点，既支持跨 **Renderer** 绘制，也允许 AI Agent 与无障碍系统直接理解图标与图表结构。
_Avoid_: SVG（特定文件格式名）、Bitmap

**Protocol Adapter**：
位于 **Agent Kernel** 外围、遵循特定外部领域规范的接入转换层，负责将外部请求校验并映射为 **Agent Kernel** 内部的 **Action** 与 **Semantic Tree** 观测。
_Avoid_: Gateway（范围过窄）、Transport（仅指底层通道）

**Actor**：
向 **Agent Kernel** 发起观测或操作的主体身份（如人类用户、AI Agent、系统或 **Plugin**），用于操作归因、并发控制、权限判定与审计。
_Avoid_: User（仅指人类）、Client（指传输连接端）

**Action**：
携带类型化参数契约与 **Actor** 归因的语义操作原语，是驱动 **Agent Kernel** 状态变更的唯一正式入口；人类在渲染面的交互与 AI Agent 的调用最终均汇聚为 **Action**。
_Avoid_: Event（物理输入事件）、RPC、Tool Call（特定外部协议映射）

**Revision**：
**Agent Kernel** 每次成功提交 **Action** 后单调递增的状态版本号，用于乐观并发校验、冲突检测与增量快照同步。
_Avoid_: Version（易与包版本混淆）、Timestamp

**EditLease**：
附着渲染面为人类正在聚焦编辑的语义节点声明的软性编辑租约，用于保护进行中的人工编辑不被并发 **Action** 静默覆盖或删除。
_Avoid_: Lock（易误解为阻塞互斥锁）

**Capability**：
**Agent Kernel** 与 **Plugin** 共享的默认拒绝（Default-Deny）权限单元，用于约束特定 **Actor** 或扩展包可观测的语义范围与可执行的 **Action**。
_Avoid_: Permission（在系统级权限语境易歧义）、Role（已被语义节点角色占用）

**Approval**：
当高风险 **Action** 触发 **Capability** 策略拦截时由 **Agent Kernel** 创建的挂起审批单及其流转状态，供附着的人类渲染面确认或拒绝，或在无头环境下按策略裁决。
_Avoid_: Confirmation Dialog（仅指界面弹窗形态）

**KernelApp**：
零界面依赖的语义优先应用定义，封装应用状态、带模式契约的 **Action** 处理器以及向 **Semantic Tree** 的状态投影；既可无头直接服务 AI Agent，也可被附着的 **Renderer** 自动映射或按 **SemanticKey** 自定义视图覆盖。
_Avoid_: UI App、Backend Service

**Action Log**：
**Agent Kernel** 按 **Revision** 顺序维护的确定性变更与审计记录（含 **Actor**、**Action**、参数、执行结果与 **Approval** 裁决），支撑离线回放、审计追踪与断线增量追赶。
_Avoid_: Event Log（易与物理输入事件混淆）、Debug Log

### 组件层

**Component**：
开发者编写的可组合声明单元，定义属性、状态订阅和子组件组合关系。
_Avoid_: 视图（View，会与 View trait 冲突）、元素（Element）

**Widget**：
**Component** 被 **Runtime** 实例化后，在 **Widget Tree** 中存在的界面实例节点。一个 **Component** 定义产生一个 **Widget** 实例。（注：`ironside-widget` 作为第 4 层 crate 名称指构造 **Widget** 的标准可复用 **Component** 库与 `semantic_surface` 投影层，详见 ADR-0015。）
_Avoid_: 组件实例（Component Instance）

**Widget Tree**：
**Runtime** 管理的全部 **Widget** 实例的层级结构。对应开发者视角的组件树，但持有运行时状态。
_Avoid_: 组件树（Component Tree）

**Lazy Route**：
仅在导航首次命中目标路径时才实例化 **Component**、创建 **Scope** 与构建 **Widget Tree**，并按卸载策略回收资源的惰性路由单元。
_Avoid_: 动态分包、代码分割（暗示运行期下发可执行代码）

**Pointer Capture**：
**Widget** 在指针按下后向 **Runtime** 申请独占后续 `Move`/`Up`/`Cancel` 事件的机制，用于实现列宽拖拽、滑块拖动和组件内排序，无需单独定义组件内拖放事件。
_Avoid_: Drag Capture、Mouse Grab

**IME**：
输入法组字与提交协议（`ImeEvent`），覆盖启用、组字预览（`Preedit`）、文本提交（`Commit`）与停用；终端粘贴与移动端软键盘提交也统一映射为 `Commit`。
_Avoid_: Input Method Editor（仅在需要缩写说明时展开）、Composition Event

**ExternalDrop**：
来自宿主操作系统或浏览器的外部文件、URL 或文本拖放事件（`ExternalDropEvent` / `DropPayload`），携带跨平台 `DroppedFile` 元数据（路径在浏览器宿主下可选）。
_Avoid_: OS Drag-and-Drop、File Drop（范围过窄）

**Clipboard**：
定义在 `ironside-core` 中的平台无关剪贴板读写接缝（`Clipboard` trait 与 `ClipboardText::{Ready, Deferred}`），支持原生同步读取与浏览器异步延迟粘贴（经 `ImeEventKind::Commit` 回传）。
_Avoid_: Pasteboard、Copy Buffer

### 布局层

**Layout Tree**：
布局计算所使用的节点与约束信息，从 **Widget Tree** 推导而来。**Layout Engine** 消费它并产出 **Computed Geometry**。
_Avoid_: Render Tree（已被 **RenderScene** 和浏览器 Render Tree 两者占用）

**Constraints**：
父节点向子节点传递的尺寸约束范围（min/max width/height）。
_Avoid_: 限制、边界

**Computed Geometry**：
**Layout Engine** 对某节点的输出：在统一坐标系中确定的 position + size。
_Avoid_: 布局结果、LayoutResult

**Style**：
附着在 **Widget** 上的类型化布局与视觉属性集合（尺寸、间距、排版方向、颜色、字号等），供 **Layout Engine** 与各 **Renderer** 消费。
_Avoid_: CSS、Props（Props 属于 **Component** 字段）

**TextMeasurer**：
由具体 **Renderer** 或平台层向 **Layout Engine** 提供的文本尺寸测量协议，用于在不耦合字体引擎或终端字符宽度的前提下计算文本 **Widget** 的宽高。
_Avoid_: Font Engine、Text Renderer

**Hit Test**：
根据输入坐标在 **Computed Geometry** 上反查命中最顶层 **Widget** 的过程，用于把原始指针位置映射为 **Event** 的目标节点。
_Avoid_: Picking、Raycast

### 渲染层

**RenderScene**：
与任何具体 **Renderer** 解耦的视觉场景描述：几何、裁剪、变换、颜色、图像、文本绘制指令。不包含 GPU 对象或平台 View 句柄。
_Avoid_: Render Tree、Draw List

**SceneBuilder**：
将 **Widget Tree** 与 **Computed Geometry** 翻译为统一 **RenderScene** 的转换组件，供 **GPU Renderer**、**Software Renderer**、**Terminal Renderer**、**Embedded Renderer** 与矢量 PDF 渲染后端（`ironside-render-pdf`）共 5 套渲染后端共享消费。
_Avoid_: Paint Pipeline、Draw Builder

**Renderer**：
消费 **RenderScene**（或原生视图节点）并输出像素、终端 Cell、嵌入式显示条带或平台控件的后端实现。五种官方类型：**GPU Renderer**、**Software Renderer**、**Native Renderer**、**Terminal Renderer**、**Embedded Renderer**。
_Avoid_: 后端（歧义）

**Embedded Renderer**：
归属第 4 层的纯 Rust `#![no_std]` 嵌入式渲染与显示输出后端（`ironside-render-embedded`），面向受限内存 MCU 与物理显示屏，按 **Display Target** 契约执行像素格式编码、条带脏区刷新与轻量本地光栅化（ADR-0044）。
_Avoid_: 单片机驱动、MCU Backend

**GPU Renderer**：
使用 GPU（`wgpu` 路径）将 **RenderScene** 转换为帧缓冲像素的 **Renderer**，支持独立渲染提交线程、持久化 `PipelineCache` 与零拷贝外部硬件纹理（`ExternalTextureHandle` + `NV12`/`P010` YUV 着色器，ADR-0029 / ADR-0031）。
_Avoid_: 自绘渲染器

**Software Renderer**：
归属第 4 层的纯 Rust CPU 软件光栅化渲染后端（`ironside-render-software`，基于 `tiny-skia` 与 `cosmic-text`），消费与 **GPU Renderer** 完全相同的 **RenderScene**，支持帧间局部脏矩形增量重绘，并在无 GPU 适配器或不可恢复 `DeviceLost` 时作为自动回退后端（ADR-0029）。
_Avoid_: CPU 回退桩、软渲染模拟

**Native Renderer**：
通过 **Platform Host** 创建和管理真实操作系统原生控件的 **Renderer**，不绘制像素。
_Avoid_: 系统控件渲染器、平台渲染器

**Terminal Renderer**：
将 **Widget** 语义和 **Computed Geometry** 映射为终端 Cell/Buffer 的 **Renderer**。独立后端，不依赖 **GPU Renderer**。
_Avoid_: TUI 渲染器

**CellBuffer**：
**Terminal Renderer** 输出的二维字符单元格内存画布，记录每个行列位置的字符、前景色与背景色，独立于真实终端设备。
_Avoid_: Screen Buffer、TTY Buffer

**Native View Island**：
同一窗口内，操作系统原生控件或用户通过 **Plugin** 接入的外部宿主视图与 **GPU Renderer** 自绘内容共存的边界区域。**Native View Island** 有明确的生命周期、坐标同步、Z-order 和能力限制契约。
_Avoid_: 原生视图、Native View（指单个视图对象，Island 特指混合区域）

**Native Atom**：
七大原生生产目标（Windows / macOS / Linux / Android / iOS / HarmonyOS / Embedded MCU）上的最细粒度原生渲染与交互原语，包含三类形态：(1) **GPU Renderer** 提交至 Metal / DX12 / Vulkan 硬件管线的不可分割绘制图元，(2) 经由 **Native Renderer** 或受控 **Native View Island** 创建的操作系统原生原子视图，(3) 经由 **Embedded Renderer** 按 **Display Target** 输出至嵌入式硬件显示总线的原生像素/条带图元。若未来提供类 Web DOM 声明式编译前端，也仅允许在编译期 AOT 降低为 **Native Atom** 原生程序，运行期零 WebView 与零浏览器 DOM（ADR-0026 / ADR-0044）。
_Avoid_: WebView Element、DOM Node

**Native Control Binding**：
上层声明式标准控件通过显式切换（如 `.native()`），在运行期经由 **Native View Island** 挂载至对应操作系统标准原生控件并与核心状态保持双向受控同步的机制；未显式开启时控件默认由 **GPU Renderer** 自绘（ADR-0041）。
_Avoid_: 原生替换、Native Wrapper

### 平台层

**Platform Embedder**：
框架内置于各目标操作系统之上的黑盒原生宿主底座，负责承载 **Surface**、原生 VSync、软硬件键盘与输入法动画、无障碍投影、系统偏好与 **Native View Island** 宿主；业务应用开发者只编写跨端 Rust 代码，无需直接维护 **Platform Embedder**（ADR-0041）。
_Avoid_: 薄壳、原生胶水层

**Platform Host**：
提供窗口、Surface、硬件显示屏、系统事件循环、输入设备、IME、剪贴板、原生 View 宿主等宿主系统能力的抽象层，生产交付面向七大原生目标（桌面 winit / 原生桌面宿主、Android / iOS / HarmonyOS 原生壳、嵌入式 MCU 固件宿主）与终端/无头环境；浏览器端 `<canvas>` 宿主 `WebHost` 仅作为默认关闭的开发期调试特性（`wasm-debug-host`），不属于生产交付平台（ADR-0024 / ADR-0026 / ADR-0044）。不决定 UI 如何布局或绘制。
_Avoid_: 平台、Host（无前缀时歧义）

**Surface**：
由 **Platform Host** 提供、**GPU Renderer** 写入像素的绘制目标（如 Metal Drawable、D3D Swap Chain 等）。
_Avoid_: 窗口画布

**AppController**：
面向移动端与鸿蒙等外部原生应用壳暴露的统一生命周期与事件转发控制器，将宿主回调收口为对内部 **Runtime** 与 **Renderer** 的受控调用。
_Avoid_: App Bridge、Engine Handle

**Platform Slice**：
在多端框架或业务工程中按单一目标操作系统在编译期完全隔离的代码、依赖与资源切片，确保单端构建零其他平台代码与依赖残留。
_Avoid_: 平台分支、平台插件（与运行期 **Plugin** 混淆）

### 响应式层

**Signal**：
持有单个可观察值的响应式基础单元。读写可分为 **ReadSignal** 和 **WriteSignal**。`!Send`，仅限 UI 线程。
_Avoid_: 状态（State，歧义太广）、Observable

**Scope**：
管理一组 **Signal**、**Memo**、**Effect** 生命周期的所有者。**Scope** 释放时自动清理其下所有订阅和副作用。
_Avoid_: Context、Owner

**Effect**：
当其依赖的 **Signal** 或 **Memo** 变化时自动重新执行的副作用函数。在 **Scope** 内存活。
_Avoid_: Subscriber、Watcher

**Memo**：
派生自其他 **Signal** 的缓存计算值；仅在依赖变化时重新计算。
_Avoid_: Computed、Selector

### 插件层

**Plugin**：
拥有独立 **Plugin Manifest**、生命周期、版本约束和 **Capability** 声明的运行期可加载扩展包。区别于 Cargo feature（编译期能力选择）。
_Avoid_: 扩展、addon

**Plugin Manifest**：
描述 **Plugin** 身份、版本、API 兼容范围、入口、目标平台、依赖和 **Capability** 请求的元数据文件。
_Avoid_: 插件配置、plugin.toml（格式名不是概念名）

**Extension Point**：
宿主应用显式开放、供 **Plugin** 注册贡献的受控挂接位置（如 `app.sidebar`、`app.command`）。**Plugin** 只能向已声明的 **Extension Point** 贡献，无法修改 **Widget Tree** 内部状态。
_Avoid_: 钩子（hook，不严格区分权限边界）、插槽（slot，前端语义污染）

### 调试与可观测层

**Debug Mode**：
开发构建中按层开启的调试运行状态，启用后各层上报 **Debug Event** 并可被 **Inspector** 附着；正式发布构建中不存在。
_Avoid_: 调试开关、verbose 模式

**Debug Event**：
任一层在关键环节（如 **Signal** 写入、差分重建、布局计算、**Hit Test**、帧渲染）上报的结构化调试记录，携带所属层、环节、帧序号与 **Revision**，可展示未脱敏的本地细节。
_Avoid_: Diagnostic（已专指 Trace Context 校验告警）、日志行、Span（专指 OpenTelemetry 概念）

**Debug Sink**：
接收并消费 **Debug Event** 的终点，如终端格式化输出、**Inspector** 推送通道或 OpenTelemetry 桥接。
_Avoid_: Logger、Observer（已用于内核 Trace 观测钩子）

**Inspector**：
作为只读 **Actor** 通过 **Protocol Adapter** 附着到运行中应用的外部调试工具，用于查看 **Widget Tree**、**Semantic Tree**、**Debug Event** 流、帧性能与 **Action Log**。
_Avoid_: DevTools（可作产品口语名，但不是概念名）、调试器（Debugger，暗示断点单步）

**Live Preview**：
在 **Debug Mode** 下将开发机上运行中的应用画面（**RenderScene** 或按 **Display Target** 光栅化的脏区像素块）与交互状态实时流式同步至移动设备或硬件开发板的真机预览模式。
_Avoid_: 热预览、远程投屏、Preview Host（边界歧义）

**Preview Relay**：
运行在开发机上的长驻本地预览代理，负责维护会话配对、设备连接与资产/帧缓存，并在开发进程重编重启期间保持预览连接不中断。
_Avoid_: Preview Host、Dev Server

**Preview Client**：
安装在移动设备上的开发态通用原生预览终端，依托目标平台 **Platform Embedder** 与本地 **GPU Renderer** 渲染远端 **RenderScene** 并将原生交互事件回传开发机。
_Avoid_: Preview Host（与 **Platform Host** 碰撞）、预览壳（口语简称）

**Display Target**：
描述物理显示屏尺寸、像素格式、颜色位深、旋转方向与缓冲约束的目标规格契约，用于驱动跨端光栅化输出与 **Live Preview** 传输协商。
_Avoid_: Screen Config、Framebuffer Spec

**Hardware Preview Bridge**：
一次性烧录至嵌入式 MCU 的开发态轻量常驻固件，接收来自 **Preview Relay** 的增量画面数据直接驱动本地显示屏，并将 **Hardware Input Event** 实时回传开发机。
_Avoid_: 热重载固件、MCU Shell、Remote Screen

**Hardware Input Event**：
来自物理硬件面板的输入与外设信号原语（触摸、实体按键、旋转编码器及自定义 GPIO/传感器事件），在开发期经 **Hardware Preview Bridge** 回传并由 **Runtime** 统一路由。
_Avoid_: Raw Pin Event、Serial Input
