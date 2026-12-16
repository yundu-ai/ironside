# 0015: 应用开发者组件 API、`ironside-widget` 控件库与组件语义投影

## 状态

已批准 - 2026-12-16。评审结论：新建第 4 层 crate 并复用 crates.io 上的 `ironside-widget` 名称；声明式宏用过程宏实现；纯组件界面也能被 Agent 观测；高频推送采用「不审计 Action」。

本 ADR 修订 ADR-0013 第 2、7 条和 ADR-0014 第 1 节的包清单（见决策 7）。

## 背景

要让外部应用（以下载管理器为参照）把完整的桌面界面迁到 Ironside，需要一套标准控件：下拉框、单选、开关、滑块、数字输入、进度条、选项卡、树视图、数据表格、对话框等。现状是：

- 应用有两条编写界面的路径。**语义路径**：`KernelApp` 投影 **Semantic Tree**，渲染面用 `ironside-engine::semantic_surface` 的默认映射或按 **SemanticKey** 注册的 `ViewOverrideFn` 生成 **Widget Tree**。**组件路径**：直接实现 `Component::build`，返回 `WidgetNode`。
- `WidgetNode` 不携带语义角色。只有语义路径的界面能被 AI Agent 观测、被 `--json observe` 输出。
- 引擎内只有 `semantic_surface/widgets.rs` 里的几个私有控件，它们直接读 `SemanticNode` 并调用 `SemanticViewContext::dispatch_action`，没法在其他地方复用。
- `KernelApp` 只能通过 **Action** 改变状态，每次成功的 **Action** 都写入 **Action Log** 并递增 **Revision**。`KernelHandle` 在独立线程上运行 Kernel，`Component` 和 `Signal` 是 `!Send` 的，只能留在 UI 线程。

## 决策

1. **新建第 4 层 crate `crates/widget`（`ironside-widget`）。** 它依赖 `ironside-core`、`ironside-reactivity`、`ironside-kernel`、`ironside-engine`，不依赖任何其他第 4 层 crate。内容分两部分：
   - `controls/`：标准控件库，每个控件一个子目录。
   - `semantic_surface/`：从 `ironside-engine` 整体迁入，包括默认映射、`ViewOverrideRegistry`、`KernelSurfaceSync` 和适配层。
   
   `ironside-ui` 改为依赖并重新导出 `ironside-widget`。迁出后，`ironside-engine` 只保留运行时、布局、**Hit Test**、**SceneBuilder** 和内存参考渲染器。核实结果：目前只有 `ironside-engine` 自身和 `ironside-ui` 使用 `semantic_surface`，迁出不会产生第 4 层横向依赖。

2. **控件与 Kernel 解耦，适配放在 `semantic_surface`。** 每个控件是一个普通 `Component`，输入是 props（值、选项、禁用等）和回调（`on_change`、`on_submit` 等），不引用 `KernelHandle`、`SemanticNode` 或 `SemanticViewContext`。`semantic_surface` 按角色写一层适配：把 `SemanticNode` 的 `value`、`state`、`payload` 转成 props，把回调转成 `dispatch_action`。

3. **状态分两类，归属不同。**
   - **语义状态**：值、勾选、选中、展开、排序列、当前选项卡等。语义路径中它们由 **Semantic Tree** 节点提供，变更走 **Action**；组件路径中由应用的 `Signal` 提供，并通过决策 4 的语义标注对外可见。
   - **视图局部状态**：光标、选区、IME 组字、滚动偏移、弹层开关、列宽、悬停、拖拽中间态。它们由控件内部的 `Signal` 持有，不进 Kernel，也不出现在语义投影中。

4. **组件语义投影：纯组件界面也能被 Agent 观测。**
   - `WidgetNode` 增加可选的语义标注 `semantics: Option<Box<WidgetSemantics>>`，内容与 `SemanticNode` 对齐：`role`、`key`、`label`、`value`、`state`、`actions`。所有标准控件都会自动填写标注，应用自己写的 `Component` 用 `.semantics(...)` 链式方法补充。
   - `ironside-engine` 在每次 flush 后，在 UI 线程上把带标注的 **Widget** 投影成一棵 **Semantic Tree**。没有标注的 **Widget** 不生成语义节点，它的带标注子孙挂到最近的带标注祖先下。
   - `ironside-widget` 提供内置的 `WidgetSurfaceApp: KernelApp`，它在 Kernel 侧持有最新一次的投影：
     - 观测：投影变化后由 UI 线程推送给 `WidgetSurfaceApp`，走决策 5 的「不审计」路径，**Revision** 递增，`--json observe` 和 MCP 直接可用。
     - 操作：Agent 对某个 **SemanticKey** 提交的 **Action**（如 `press`、`set_value`、`select`），由 `WidgetSurfaceApp` 放进一个 `Send` 队列，再唤醒 UI 线程。UI 线程把它交给对应控件的语义处理器执行，执行结果体现在下一次投影里。这类 **Action** 照常走 **Capability** 和 **Approval** 检查，并写入 **Action Log**。
   - 语义路径保持不变：`KernelApp` 投影的 **Semantic Tree** 仍然是该应用唯一的语义来源。同一个窗口只用一条路径作为语义来源。

5. **高频状态推送采用「不审计 Action」。** `ActionDescriptor` 增加 `audit: false` 标记（默认 `true`）。标记为不审计的 **Action** 照常执行 **Capability** 检查、递增 **Revision**、通知订阅者，但不写入 **Action Log**，也不参与回放。适用场景：外部数据源的进度推送，以及决策 4 的投影刷新。需要 **Approval** 的 **Action** 不能标记为不审计。

6. **提供声明式宏。** 宏只是 `WidgetNode` 和控件构造函数的语法糖，展开后与手写的链式调用完全等价，不引入新的运行时概念。控件的构造函数加链式方法（如 `Select::new(options).value(v).on_change(f)`）仍然是一等 API：宏能做的事，构造函数都能做。宏用过程宏实现，放在独立的 `crates/widget-macros`（`ironside-widget-macros`，`proc-macro = true`），由 `ironside-widget` 重新导出；它只引入 `syn`、`quote`、`proc-macro2` 三个编译期依赖，不进入任何运行时依赖图。宏 crate 不依赖任何 Ironside crate，展开结果引用 `::ironside_widget` 路径。

7. **对既有 ADR 的修订。**
   - ADR-0013 第 2 条：**Semantic Tree** 仍是单一语义真相源，但来源可以是 `KernelApp` 投影，也可以是带语义标注的 **Widget Tree** 投影（经由 `WidgetSurfaceApp`）。
   - ADR-0013 第 7 条：`KernelApp` 仍是推荐的一等入口；纯组件界面通过 `WidgetSurfaceApp` 获得同等的观测和操作能力。
   - ADR-0013 第 4 条：「**Action** 是唯一正式入口」不变。不审计 **Action** 仍是 **Action**，只是不写入 **Action Log**。
   - ADR-0014 第 1 节：第 4 层新增 `ironside-widget` 与 `ironside-widget-macros`，Workspace 从 11 包变为 13 包，可发布包数量增加 2 个。
   - ADR-0012「影响」一节：`ironside-widget` 原是 0.2.0 时代的细碎包（「Widget Tree 与节点模型」，ADR-0012 之后停在 0.2.0）。现在复用这个名称，从 0.5.0 起发布控件库，内容与 0.2.0 完全不同，需要在 README 和 crates.io 描述中写清楚。

## 已定事项（评审记录）

1. **crate 名称**：复用 crates.io 上已归你们所有的 `ironside-widget`。备选 `ironside-widgets` 和旧包只差一个字母，容易混淆；`ironside-controls` 与 GLOSSARY 更一致，但会多占用一个新名字。GLOSSARY 中 **Widget** 的含义不变，`ironside-widget` 作为包名指「构造 **Widget** 的可复用 **Component** 库」。
2. **宏的实现形式**：过程宏。`macro_rules!` 不能自由混写 `if`/`for`，报错信息也差，不足以替代 `rsx!` 的使用体验。

## Considered Options

- **控件放在 `ironside-engine::controls`**：不新建 crate。放弃原因：`ironside-engine` 会继续变大，控件库和运行时无法分开演进与发布。
- **控件直接读写 `SemanticNode`（沿用 `semantic_surface/widgets.rs` 的写法）**：少一层适配。放弃原因：控件没法在 `ViewOverrideFn` 之外复用，也没法脱离 Kernel 做离线测试。
- **所有状态都进 Kernel**：Agent 能看到一切。放弃原因：光标、滚动、悬停每帧都在变，写入 **Action Log** 没有意义，还会拖慢渲染。
- **在 Kernel 线程上直接运行组件树**：省掉跨线程队列。放弃原因：`Component` 和 `Signal` 是 `!Send` 的，而且会让 Kernel 绑定 UI 运行时，违反 ADR-0013 的 Sans-I/O 原则。

## Consequences

- 新增的两个 crate 需要同步更新 `.agents/rules/ironside-architecture.md`、`GLOSSARY.md`、`README*.md`、`apps/web` 文档站（中英双语）和 `crates/xtask` 的发版拓扑。
- `semantic_surface` 迁出 `ironside-engine` 是破坏性变更，下游的 `ironside_engine::semantic_surface::*` 路径要改为新 crate 路径，`ironside-ui` 的重新导出可以缓冲一部分影响。
- 默认映射中 `Table`、`Tree`、`Grid`、`Select` 等角色改用对应控件，默认外观会变化，已有的快照测试需要更新。
- 1000 行级的语义节点会让默认映射每次全量重建 **Widget Tree**，阶段 2 的虚拟化列表需要让适配层只为可见行生成控件。组件语义投影同样需要增量化，否则每次 flush 都要遍历全树。两者都在阶段 5 的性能基准中验证。
