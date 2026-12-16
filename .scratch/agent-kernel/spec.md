# Agent-First 无头确定性内核、统一语义树与标准外部接入契约（阶段 1）

**Status:** done

---

## 问题陈述

当前 Ironside 以人类桌面、终端与移动界面渲染为核心设计，AI Agent 尚未作为应用架构的一等公民进入核心层。随着 AI Agent 需要与人类实时协同操作应用，现有架构暴露出六类根本性缺口：

1. **缺少独立于图形界面的语义世界**：现有 **Widget** 结构只有五种极简节点，缺少文档地标、表格、完整表单控件、浮层通知、音视频轨道与结构化矢量图等实用语义原语；无障碍数据结构也处于未接入状态，导致 AI Agent、无头自动化与无障碍系统缺乏统一的语义真相源。
2. **缺少跨主体统一操作入口**：交互仅围绕鼠标坐标、物理按键与焦点等低级输入事件建模，外部 Agent 要么无法操作，要么只能依赖脆弱的几何坐标模拟。
3. **缺少跨线程与无头运行能力**：现有响应式内核与界面运行时均为单线程同步模型，桌面与终端事件循环缺乏外部异步唤醒通道，应用无法脱离图形窗口常驻运行，也无法同时接受本地界面与外部 Agent 的并发连接。
4. **缺少并发冲突防护与安全审批边界**：多主体同时操作同一应用时，缺乏状态版本校验与人工编辑保护机制，也缺乏覆盖 Agent 与 **Plugin** 的统一权限策略和原生人工审批状态机。
5. **外部接入缺少机器可读的规范契约**：尚无遵循权威领域规范（如 JSON Schema Draft 2020-12、JSON-RPC 2.0、MCP、RFC 6902、CLI 机器输出规范）的协议适配与契约回归体系。
6. **业务状态与界面强耦合**：现有应用示例直接把业务逻辑写在界面组件内，无法以纯无头形态复用为 Agent 可驱动的服务核心。

## 解决方案

依照 `ADR-0013` 与 `ADR-0014`，以 AI Agent 与人类双一等公民为目标重构 Ironside 核心架构，在阶段 1 完成无头确定性 **Agent Kernel**、统一 **Semantic Tree**、标准外部协议适配层以及跨端人机协同标杆闭环：

1. **升级核心语义与协议模型（`ironside-core`）**：合并吸收既有无障碍模型，建立对齐 WAI-ARIA 1.2/1.3 与 WHATWG HTML Elements 语义分类的 8 大标准语义节点族（含音视频与 **MediaTrack**、**VectorGraphic**、**Native View Island** 与带模式声明的自定义节点），同时定义 **SemanticKey**、**Actor**、**Action**、**Revision**、**EditLease**、**Capability**、**Approval** 与 **Action Log** 的核心数据结构及可选 JSON Schema Draft 2020-12 导出能力。
2. **新建 Sans-I/O 无头内核（`ironside-kernel`）**：构建零图形、零窗口、零终端、零网络、零具体异步运行时绑定的单写者确定性状态机核，提供 **KernelApp** 语义优先应用抽象、**Semantic Tree** 局部摘要/子树/RFC 6902 增量补丁观测、乐观并发校验、TTL **EditLease** 保护、默认拒绝 **Capability** 策略引擎、原生 **Approval** 审批状态机、可插拔日志与快照存储抽象（含内存实现与 NDJSON 导入/导出）以及可选轻量异步 `KernelHandle`。
3. **新建外部规范协议层（`ironside-protocol`）**：作为所有 **Protocol Adapter** 与外部契约校验的唯一归属层，在阶段 1 落地标准 JSON Schema Draft 2020-12 校验、JSON-RPC 2.0 本地双工 IPC、MCP（Model Context Protocol）适配器（将 **Semantic Tree** 映射为 MCP Resources/Subscriptions，将带契约的 **Action** 映射为 MCP Tools）以及遵循 POSIX / GNU 与 clig.dev 约定的 `--json` CLI 适配器；并为后续阶段的 HTTP/OpenAPI/SSE 与 WASM Component Model/WIT 预留清晰隔离边界。
4. **打通多端附着与异步唤醒（`ironside-engine`、`ironside-platform`、`ironside-render-terminal`、`ironside-ui`）**：建立从 **Semantic Tree** 到 **Widget Tree** 的默认渲染映射器及按 **SemanticKey** 注册自定义 **Component** 的视图覆盖机制，为桌面与终端宿主补齐外部变更异步唤醒，并把现有 Todo List 升级为首个 **KernelApp** 人机协同标杆，让同一个无头内核实例同时接受 Terminal UI、Desktop GPU UI 与本地 MCP/CLI Agent 的并发协同操作。

## User Stories

### 顶层架构与无头内核运行

1. 作为框架使用者，我希望创建并运行一个完全无头的 **Agent Kernel** 实例，以便应用可以在服务器、后台守护进程、CLI 或无图形 CI 环境中独立工作。
2. 作为跨端应用开发者，我希望将本地 **Terminal Renderer**、**GPU Renderer** 以及多个外部 AI Agent 客户端同时附着到同一个 **Agent Kernel** 实例，以便人类与 Agent 实时共享同一份应用状态。
3. 作为框架维护者，我希望仅引入 `ironside-core`、`ironside-kernel` 与 `ironside-protocol` 即可编译无头 Agent 服务，以便纯服务端和命令行应用免于携带布局引擎、图形驱动和窗口依赖。
4. 作为嵌入式与移动端开发者，我希望 **Agent Kernel** 的核心状态机保持 Sans-I/O 纯粹同步确定性且不绑定特定异步运行时，以便能在移动端同步 FFI 边界和确定性离线测试中无负担运行。
5. 作为异步服务开发者，我希望通过可选特性启用轻量跨线程 `KernelHandle`，以便多个外部协议连接与本地界面宿主能够安全并发地提交 **Action** 和订阅变更流。
6. 作为框架维护者，我希望仓库严格保持 11 包五层单向依赖与第 4 层零横向依赖，以便每个渲染后端、平台宿主、插件宿主与外部协议层均能独立演进与测试。

### 统一语义树与 8 大标准语义节点族

7. 作为 AI Agent，我希望通过统一 **Semantic Tree** 感知应用全部有意义的结构与状态，以便无需截取像素画面即可准确理解界面内容。
8. 作为应用开发者，我希望使用覆盖文档与地标（`Document`、`Region`/`Section`、`Header`/`Footer`/`Nav`/`Main`/`Aside`、`Heading`、`Paragraph`、`Article`、`Figure`/`Figcaption`、`Separator`）的标准语义节点构建清晰的信息层级，以便 Agent 与读屏工具能够快速定位页面区域。
9. 作为应用开发者，我希望使用丰富的文本与内联语义节点（`Text`、`Link`、`Code`/`Pre`、`Quote`、`Emphasis`/`Strong`、`Time`/`Badge`），以便关键文本含义能被精确传达给人类与 Agent。
10. 作为应用开发者，我希望使用标准结构化数据节点（`List`/`ListItem`、`DescriptionList`、`Table`/`Row`/`Cell`/`ColumnHeader`/`RowHeader`、`Tree`/`TreeItem`、`Grid`），以便表格与树形数据以结构化方式呈现与查询。
11. 作为应用开发者，我希望使用完整的表单与交互控件节点（`Form`、`Button`、`TextInput`/`TextArea`、`Checkbox`/`Radio`/`Switch`、`Select`/`Combobox`/`Option`、`Slider`/`SpinButton`、`DateTime`/`Color`/`FilePicker`、`Progress`/`Meter`），以便常见录入与配置交互拥有统一语义与验证状态。
12. 作为应用开发者，我希望使用浮层、导航与实时通知节点（`Dialog`/`AlertDialog`、`Popover`/`Tooltip`、`Menu`/`MenuItem`、`TabList`/`Tab`/`TabPanel`、`Disclosure`、`Status`/`Alert`），以便模态审批弹窗、菜单与状态变更能被所有客户端准确感知。
13. 作为媒体应用开发者，我希望在核心层声明 `Image`、`Audio`、`Video` 与附带的 **MediaTrack** 节点（遵循 W3C WebVTT 时间戳与字幕/章节/音频描述语义）及其标准播放状态机与控制动作，以便 AI Agent 与 **Terminal Renderer** 在无需解码画面的情况下也能读懂音视频内容并控制播放。
14. 作为数据可视化与图标开发者，我希望使用 **VectorGraphic**（含结构化矢量图元与标题/描述元数据）与带语义描述的 `Canvas` 节点，以便图表和图标既能被精确绘制，也能被 AI Agent 读懂结构含义。
15. 作为高级应用与插件开发者，我希望使用 `NativeIsland` 声明操作系统原生控件或第三方 **Plugin** 接入的外部宿主视图边界，并使用 `Custom` 节点配合 JSON Schema Draft 2020-12 声明领域专有节点，以便核心在坚持官方零 Web 运行时的同时支持用户侧灵活扩展。
16. 作为无障碍用户，我希望系统无障碍树直接从统一 **Semantic Tree** 投影生成，以便读屏软件读取到的角色、标签、值与状态和 AI Agent 感知的语义始终一致。

### 稳定寻址与按需增量观测

17. 作为 AI Agent，我希望每个重要语义节点拥有跨刷新、跨重排和跨会话稳定的声明式 **SemanticKey**，以便计划步骤、审批引用和自动化脚本在界面刷新后依然准确命中目标。
18. 作为 AI Agent，我希望先拉取低开销的 **Semantic Tree** 摘要视图（仅展开地标、当前焦点、活跃浮层及折叠后的长列表计数与分页句柄），以便在大型应用中控制上下文体量与响应延迟。
19. 作为 AI Agent，我希望按指定 **SemanticKey** 或节点角色按需查询局部子树与分页数据，以便只展开当前任务真正关心的细节。
20. 作为外部客户端或渲染面，我希望订阅基于 **Revision** 的 RFC 6902（JSON Patch）增量变更流，以便只接收实际变化的语义差异并保持低带宽同步。

### Action 管线、乐观并发与人工编辑保护

21. 作为应用开发者，我希望无论是人类在界面点击提交还是 AI Agent 通过外部协议发起调用，所有状态变更都汇聚为带 **Actor** 归因的类型化 **Action**，以便校验、权限、审批与日志逻辑只需编写一次。
22. 作为 AI Agent，我希望在提交修改类 **Action** 时携带我所观察到的 `expected_revision`，以便当应用状态已被他人改写时内核明确返回版本冲突错误，促使我读取最新语义后再决策。
23. 作为正在输入文字的人类用户，我希望渲染面在我聚焦编辑某个语义节点时自动向内核声明带 TTL 的软性 **EditLease**，以便后台并发执行的 Agent 无法静默覆写或删除我正在编辑的内容。
24. 作为系统维护者，我希望当持有 **EditLease** 的渲染面异常断开且心跳超时后，内核按逻辑时钟 TTL 自动回收该租约，以便不会出现永久死锁的孤儿租约。
25. 作为 AI Agent，我希望在我发起的 **Action** 因 **EditLease** 冲突被拦截时收到清晰的结构化拒绝或升级审批响应，以便向用户说明原因或等待人工完成编辑。

### 统一权限策略与原生人工审批

26. 作为应用安全管理员，我希望 AI Agent 与 **Plugin** 共享同一套默认拒绝（Default-Deny）的 **Capability** 策略引擎，按风险等级（如只读、写入、破坏性操作、外部副作用）精细授权，以便杜绝越权调用。
27. 作为人类用户，我希望当 AI Agent 触发高风险 **Action**（如删除待办或批量清空）时，**Agent Kernel** 自动将其挂起为带完整归因、参数与影响说明的 **Approval** 单，并实时推送到我当前附着的桌面或终端界面。
28. 作为人类用户，我希望在任意已附着的渲染面（终端或桌面 GPU）批准或拒绝挂起的 **Approval** 单，以便批准后内核立即按最新一致性约束执行对应 **Action** 并向发起方回传结果，拒绝后记录裁决并安全中止。
29. 作为无头自动化运维人员，我希望为纯无头且无人类附着的运行环境配置明确的 **Approval** 策略（如超时自动拒绝或显式白名单放行），以便无头任务不会无限期挂起。

### 确定性审计日志、持久化抽象与断线追赶

30. 作为审计与调试人员，我希望 **Agent Kernel** 将每一次提交的 **Action**、**Revision**、**Actor**、入参、执行结果、**Approval** 裁决及 W3C Trace Context（`traceparent`）按顺序写入 **Action Log**，以便完整追踪跨边界人机协同链路。
31. 作为框架开发者，我希望 **Action Log** 与快照持久化通过无重依赖的存储 Trait 抽象提供，并内置内存环形窗口与标准 NDJSON 导入/导出能力，以便离线回放整段人机操作历史并按需在外部接入 SQLite/WAL。
32. 作为外部 Agent 或远程渲染面，我希望断线重连时携带上次处理的 `last_revision`，当仍在日志窗口内时内核直接补发缺失的 RFC 6902 增量补丁，超出窗口时返回明确的同步重置指示并下发最新摘要，以便无缝恢复一致状态。

### 语义优先编程范式（`KernelApp`）与多端视图映射

33. 作为应用开发者，我希望只编写一份零界面依赖的 **KernelApp**（声明状态、带 JSON Schema 的 **Action** 处理器与 **Semantic Tree** 投影），就能开箱即用地在无头模式、终端界面与桌面 GPU 界面中运行。
34. 作为界面设计师与开发者，我希望按 **SemanticKey** 为特定节点或子树注册自定义 **Component** 视图覆盖，以便在共享同一份业务状态与 **Action** 契约的前提下实现精致的桌面与终端定制视觉呈现。
35. 作为终端与桌面用户，我希望当外部 AI Agent 在后台修改数据或触发审批单时，我打开的桌面窗口与终端界面无需手动按键即自动被异步唤醒并刷新画面。

### 权威外部规范契约（JSON Schema、MCP、CLI）

36. 作为外部 Agent 开发者，我希望通过标准 JSON-RPC 2.0 本地 IPC 与锁定版本日期的 **MCP** 适配器连接任何 Ironside 应用，通过标准 MCP Resources 读取并订阅 **Semantic Tree**、通过标准 MCP Tools 发现和调用所有受授权的 **Action**，以便主流 AI Agent 宿主零定制开箱集成。
37. 作为契约测试与工具链开发者，我希望所有 `Action` 参数与返回值、`Custom` 节点扩展、`Plugin Manifest` 与 CLI JSON 输出均以单一真源导出并校验 **JSON Schema Draft 2020-12** 文档，且所有契约经标准校验器通过 meta-schema 与真实实例双重验证。
38. 作为 CLI 用户与脚本作者，我希望通过遵循 POSIX/GNU 与 clig.dev 约定的命令行入口驱动无头 **KernelApp**，使用 `--json` 在 `stdout` 获取受 Schema 约束的纯机器数据、在 `stderr` 查看诊断日志并依据标准退出码判断结果。
39. 作为协同演示体验者，我希望运行升级后的标杆 Todo List 应用，在终端、桌面 GPU 窗口与本地 MCP/CLI Agent 三端同时完成新增、筛选、人工持租约编辑防护、高风险删除审批与全链路回放，完整验证 Agent-First 架构闭环。

## 实现决策

### 1. Workspace 拓扑与分层依赖（ADR-0014）

- 将现行 9 包结构演进为 **11 包五层单向依赖**：
  - 第 1 层：`ironside-reactivity`（保持零内外依赖，服务渲染面局部视图状态）。
  - 第 2 层：`ironside-core`（零重运行时依赖；收敛几何、样式、8 大标准语义族与 **Semantic Tree** 数据模型、**SemanticKey**、**Actor**/**Action**/**Revision**/**EditLease**/**Capability**/**Approval**/**Action Log** 协议、**RenderScene** 与 **Renderer** trait；仅在启用 `schema` 可选特性时导出标准 JSON Schema Draft 2020-12 描述）。
  - 第 3 层：`ironside-kernel`（新增，依赖 `ironside-core`，零图形/窗口/终端/网络/重异步依赖）与 `ironside-engine`（升级以附着 `ironside-kernel`，负责默认与自定义 **Component** 视图投影、Taffy 布局、**Hit Test** 与 **SceneBuilder**）。
  - 第 4 层（零横向依赖）：`ironside-platform`、`ironside-render-gpu`、`ironside-render-terminal`、`ironside-plugins`（迁移共用统一 **Capability** 协议）以及新增的 `ironside-protocol`（收敛全部 **Protocol Adapter** 与外部规范校验器，按 Cargo feature 隔离重依赖）。
  - 第 5 层：`ironside-ui`（应用装配门面、升级后的跨端标杆示例与 CLI 入口）与 `ironside-xtask`（同步发版拓扑与门禁）。
- 严格遵守单文件生产代码 ≤ 500 行、按高内聚子目录拆分、同级测试模块命名与三目标平台 `clippy` 门禁。

### 2. 统一语义模型与 8 大标准语义族（ADR-0013）

- 废弃孤立的无障碍树独立模型，将角色、状态、标签、值、描述、可执行动作列表与实时通知级别统一建模为 **Semantic Tree** 节点结构；系统无障碍树定义为从 **Semantic Tree** 派生的投影视图。
- 8 大标准语义族（文档与地标、文本与内联、结构化数据、表单与交互控件、浮层与实时通知、音视频与 **MediaTrack**、**VectorGraphic** 与 `Canvas`、`NativeIsland` 与带 Schema 的 `Custom`）全部在 `ironside-core` 具备确定性可序列化类型定义。
- **MediaTrack** 对齐 W3C WebVTT 语义（轨道类型、语言、激活状态及时间戳文本线索），**VectorGraphic** 包含结构化图元描述与无障碍标题/说明；`Video`/`Audio` 在核心仅定义播放状态机与标准控制动作，具体解码与纹理呈现能力通过能力矩阵由可选 Provider 注入，无 Provider 时在终端与无头模式下确定性降级为状态与轨道摘要。
- 每个节点具备内部 `NodeId` 与唯一稳定路径 **SemanticKey**；观测接口提供摘要模式、按 **SemanticKey**/角色过滤的局部子树查询（含列表分页令牌）及基于 **Revision** 的 RFC 6902（JSON Patch）增量差异生成。

### 3. Sans-I/O `Agent Kernel` 状态机与并发契约（ADR-0013）

- `ironside-kernel` 核心采用 Sans-I/O 单写者状态机：接收显式命令输入（提交 **Action**、查询语义、管理 **EditLease**、裁决 **Approval**、拉取增量补丁、推进逻辑时钟）并同步返回确定性输出事件与新 **Revision**，完全不持有操作系统线程、真实时钟或特定异步运行时。
- 同一包内通过可选特性提供轻量跨线程异步封装 `KernelHandle`，供多客户端与本地渲染面并发提交请求和订阅广播变更。
- 并发与一致性规则：
  - 所有修改类 **Action** 经过“参数 Schema 校验 → `expected_revision` 乐观并发检查 → **EditLease** 冲突检查 → **Capability** 权限评估 → 必要时挂起 **Approval** → 单写者应用至 **KernelApp** → 递增 **Revision**、计算 RFC 6902 补丁并追加 **Action Log**”的固定管线。
  - **EditLease** 绑定 `(SemanticKey, Actor, session_id, expires_at_logical_tick)`；存在有效租约时，其他 **Actor** 对冲突节点或其祖先删除/覆写动作按策略直接返回租约冲突错误或升级为 **Approval**。
  - **Capability** 策略默认拒绝，覆盖 Agent 与 **Plugin** 两类主体，支持按动作名、风险等级与目标 **SemanticKey** 前缀授权；审批单流转覆盖 `Pending -> Approved/Rejected/Expired/Cancelled` 完整状态机，获批后若底层 **Revision** 已发生不兼容变化则明确拒绝执行并报告过时，避免基于过期上下文的误执行。
- 持久化抽象：提供 `EventStore`（存储 **Action Log**）与 `SnapshotStore` Trait，内置有界内存窗口实现与标准 NDJSON 序列化导入/导出，并透传 W3C Trace Context（`traceparent`）字段；重连时按 `last_revision` 决定增量补发或要求全量摘要重同步。

### 4. `KernelApp` 编程模型与渲染面投影

- 定义零界面依赖的 `KernelApp` Trait：提供应用元数据、带 JSON Schema 2020-12 契约的 **Action** 目录、状态初始化与执行入口、以及将状态确定性投影为 **Semantic Tree** 的方法。
- 在 `ironside-engine` 提供通用 **Semantic Tree** → **Widget Tree** 默认渲染映射器（覆盖阶段 1 所需的地标、文本、列表、表格、表单输入、按钮、标签筛选、状态提示与原生 **Approval** 审批弹窗/面板），同时提供按 **SemanticKey** 注册自定义 **Component** 视图的覆写表，将界面交互事件映射为带人类 **Actor** 归因的 **Action** 与 **EditLease** 生命周期维护。
- 在桌面与终端宿主层补齐外部变更唤醒机制（桌面端通过窗口事件循环代理触发按需重绘，终端端通过输入与内核变更事件多路复用即时刷新），确保外部 Agent 提交的变更与挂起审批能主动反映在人类屏幕上。

### 5. 外部规范协议适配层（ADR-0014，阶段 1 范围）

- **JSON Schema Draft 2020-12**：引入成熟的 Rust 标准 Schema 生成与校验生态，单一真源生成 **Action**、**Custom** 节点、**Plugin Manifest**、审批单与 CLI 响应的 Schema 文档，禁止手写局部校验器。
- **JSON-RPC 2.0 与 MCP 适配器**：在 `ironside-protocol` 实现基于抽象双工字节流（默认绑定 stdio 与本地 IPC 套接字）的 JSON-RPC 2.0 帧处理与明确锁定版本日期的 MCP 服务端适配器：
  - 将 **Semantic Tree** 摘要、局部子树与审批队列暴露为 MCP Resources，支持变更订阅通知；
  - 将当前 **Actor** 获授权的 **Action** 列表自动映射为带 JSON Schema 2020-12 `inputSchema` 的 MCP Tools；
  - 对未知参数、非法类型、权限拒绝、版本冲突、租约冲突与审批挂起返回结构化、语义明确的标准错误码或挂起回执。
- **标准化 CLI 适配器**：在应用层暴露遵循 POSIX/GNU 与 clig.dev 约定的无头命令入口，支持观察语义树、调用 **Action**、管理 **Approval** 与导出/回放 NDJSON **Action Log**；启用 `--json` 时 `stdout` 仅输出通过 Schema 校验的 JSON 数据，`stderr` 承载人类诊断信息，退出码明确区分成功、参数/契约错误、权限/并发冲突与内部故障。
- **标杆应用升级**：将现有 Todo List 示例重构为共享 **KernelApp**，在原有新增/勾选/删除/筛选能力上补充批量清理或删除的高风险 **Approval** 策略与焦点 **EditLease** 保护，并保留终端、桌面 GPU 与新增无头 MCP/CLI 启动入口。

## 测试决策

- **什么构成好测试**：只验证外部可观察行为与真实契约一致性——给定真实的 JSON-RPC/MCP 报文、CLI 命令参数、模拟人类键鼠事件与逻辑时钟步进，断言协议响应内容、JSON Schema 2020-12 校验结果、RFC 6902 补丁应用后的 **Semantic Tree** 一致性、**Approval** 与 **EditLease** 业务效果、NDJSON 回放等价性，以及终端 **CellBuffer** 与 GPU 离屏 RGBA 像素的最终可见画面；不测试内部私有数据结构、锁或脏标记细节。
- **被测模块与测试 Seam（已确认）**：
  1. **单一新增高层 Seam — 内存双工协议边界（`ironside-protocol` + `ironside-kernel` 公开接口）**：通过内存双向字节流向 **Protocol Adapter** 投递真实 JSON-RPC 2.0 / MCP 请求与 CLI `--json` 命令，驱动挂载了升级版 Todo **KernelApp** 的 **Agent Kernel**。同步调用标准 JSON Schema Draft 2020-12 校验器对所有导出 Schema 做 meta-schema 校验，并对全部真实请求/响应、RFC 6902 Patch、审批单与 NDJSON 日志记录执行实例级契约回归，覆盖 8 大语义族序列化、**SemanticKey** 寻址、乐观并发冲突、默认拒绝 **Capability** 策略、**Approval** 完整流转与 `last_revision` 断线补丁追赶。
  2. **复用已有 2 个离线 UI Seam — 多端并发协同闭环**：将同一 **Agent Kernel** 实例同时附着于仓库既有的离线终端帧管道（`CellBuffer` 字符、中文对齐与审批栏位断言）与离线桌面 GPU 无头渲染入口（`GpuRenderer` 离屏 RGBA 像素回读断言），与内存 MCP/CLI 客户端联合演练完整多主体协同流（人类持 **EditLease** 编辑防护 → Agent 发起删除触发 **Approval** 挂起 → 渲染面批准提交 → 三端 **Revision**、**Semantic Tree** 与渲染画面完全同步）。
  3. **Sans-I/O 逻辑时钟确定性测试（`ironside-kernel` 公开入口）**：使用可注入逻辑时钟高速离线覆盖 **EditLease** TTL 自动回收、无头审批超时策略、日志窗口溢出重置以及 NDJSON **Action Log** 离线重放产生字节级一致状态。
- **已有测试先例**：延续仓库既有的无 TTY `CellBuffer` 集成测试、无显示器离屏 GPU 像素回归测试及公开 API 集成测试风格，叠加“协议行为 + 契约校验 + 业务效果”三层回归闭环，确保全套测试在无图形界面、无真实终端、无外部网络的 CI 环境下 100% 确定性通过。

## Out of Scope

- 内置 LLM SDK、模型调用客户端、Prompt 编排或自主推理循环（留作独立上层生态扩展）
- 真实音视频文件解码、流媒体拉流与 GPU 视频帧纹理渲染 Provider（阶段 2 在已建立的 `Video`/`Audio`/`MediaTrack` 语义契约上扩展）
- 复杂矢量路径完整 GPU 光栅化与 SVG 文件解析器（阶段 1 完成 **VectorGraphic** 语义结构与降级契约，完整光栅化归属阶段 2）
- HTTP / OpenAPI / RFC 9457 / SSE 远端网络网关运行实现（规范已在 `ADR-0014` 冻结，实现归属阶段 2+）
- WASM Component Model / WIT 运行期动态沙箱插件加载器（规范已在 `ADR-0014` 冻结，实现归属阶段 2+）
- 内置强绑定的 SQLite/WAL 磁盘存储引擎（阶段 1 提供存储 Trait、内存窗口与 NDJSON 导入/导出）
- Android / iOS / HarmonyOS 实机完整宿主与平台无障碍原生桥接（AccessKit / VoiceOver / AT-SPI / ArkUI）

## 补充说明

- 本规格严格遵循根目录 `GLOSSARY.md` 领域词汇以及 `ADR-0013`、`ADR-0014` 确立的架构边界。
- 启动具体代码实现前，应同步更新仓库架构规则文档与内置发布 CLI 的 11 包拓扑清单，使 CI 门禁（格式化、三目标 `clippy`、全量测试、示例构建与发版干跑）从首笔提交起覆盖新增的 `ironside-kernel` 与 `ironside-protocol`。
- 阶段 1 验收完成后，将在其上按独立规格推进阶段 2：富媒体解码与矢量渲染 Provider、HTTP/OpenAPI/SSE 远端网关及 WASM Component Model/WIT 插件运行时。
