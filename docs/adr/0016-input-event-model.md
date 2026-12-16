# 0016: 输入事件模型：指针生命周期、滚轮、IME、拖放、快捷键与剪贴板

## 状态

已批准 - 2026-12-16。评审结论：外部拖放首版只支持文件；0.5.0 直接做破坏性变更并加 `#[non_exhaustive]`；时钟在本 ADR 内定义，不单独写 ADR。

## 背景

`ironside_core::component::Event` 目前只有 `Pointer`、`Keyboard`、`Focus`、`Window` 四类。`PointerEvent` 只有 `widget_id`、`position`、`button`，宿主只在按下时分发它，相当于只有「点击」。`Key` 只有 9 个键。`ironside-platform` 的 `InputEvent` 没有 IME 和拖放。桌面、终端和 `AppController` 三个入口各自只转发按下事件，`StateStyle` 没有任何事件驱动它。文本编辑、悬停、拖拽、滚动、中文输入都因此无法实现。

## 决策

### 1. 事件类型（`ironside-core`，纯数据，不加依赖）

- **指针**：`PointerEvent` 增加 `kind: PointerEventKind`（`Down`、`Up`、`Move`、`Enter`、`Leave`、`Cancel`）、`pointer_type`（`Mouse`、`Touch`、`Pen`）、`pointer_id`、`click_count`（双击即 `Down` 且 `click_count == 2`）和 `modifiers`。保留 `button`。坐标统一为逻辑坐标（ADR-0009）。
- **滚轮**：新增 `Event::Wheel(WheelEvent)`，携带 `delta: ScrollDelta`（`Lines(x, y)` 或 `Pixels(x, y)`）、`position`、`modifiers`。
- **IME**：新增 `Event::Ime(ImeEvent)`，变体对齐 winit 0.30 的 `Ime`：`Enabled`、`Preedit { text, cursor }`、`Commit(String)`、`Disabled`。终端的 bracketed paste 和移动端软键盘提交的文本也统一映射为 `Commit`，文本控件只需要处理一种「外部提交文本」。
- **操作系统拖放**：新增 `Event::ExternalDrop(ExternalDropEvent)`，变体为 `Hover { payload, position }`、`Drop { payload, position }`、`Cancel`。`payload` 是 `DropPayload::Files(Vec<DroppedFile>)`（`DroppedFile` 含 `name`、可选 `path`、可选 `size` 与宿主分配的 `handle`，浏览器里拖入的文件没有路径，见 ADR-0018 决策 5），预留 `Text`、`Url` 变体（见已定事项 1）。
- **键**：`Key` 增加 `Delete`、`Home`、`End`、`PageUp`、`PageDown`、`Insert`、`Space`、`F(u8)`（1–24）。

### 2. 快捷键语义（`ironside-engine`）

不新增「命令」事件。引擎提供共享的 `EditCommand` 表（`SelectAll`、`Copy`、`Cut`、`Paste`、`Undo`、`Redo`、按词/行移动等），由 `(Key, Modifiers)` 映射得到。「主修饰键」在 macOS 上是 Cmd，在其他平台上是 Ctrl，由 `Modifiers::primary()` 判断。控件收到 `Keyboard` 事件后自己查表。应用可以覆盖这张表。

### 3. 剪贴板 seam

在 `ironside-core` 定义纯 trait `Clipboard { fn read_text(&self) -> ClipboardText; fn write_text(&self, text: &str); }`。`ClipboardText` 为 `Ready(Option<String>)` 或 `Deferred`；返回 `Deferred` 时，宿主稍后用 `Ime::Commit` 送来粘贴文本（浏览器读取剪贴板是异步的，见 ADR-0018 决策 5）。`ironside-engine` 提供内存实现，供离线测试使用。运行时通过上下文把剪贴板交给控件。应用在示例中用 `arboard` 实现这个 trait（`arboard` 只作为示例的 dev-dependency）。

### 4. 分发规则（`ironside-engine` runtime）

- `Down`/`Up`/`Move`/`Wheel`/`ExternalDrop` 发给 **Hit Test** 命中的 **Widget**，然后向祖先冒泡。`Wheel` 由最近的可滚动祖先消费。
- `Enter`/`Leave` 不冒泡。运行时记住上一次的悬停路径，每次 `Move` 后对比新旧路径，给离开的节点发 `Leave`，给进入的节点发 `Enter`。
- **指针捕获（新发现缺口 C）**：控件在 `Down` 时可以请求捕获，之后的 `Move`/`Up` 直接发给它，直到 `Up` 或 `Cancel`。列宽拖拽、滑块拖动、组件内拖放排序都基于捕获实现，不再单独定义组件内拖放事件。
- `Keyboard` 和 `Ime` 发给焦点 **Widget**（ADR-0011 的 **Native View Island** 焦点规则不变）。
- 运行时维护每个 **Widget** 的悬停、按下、聚焦、禁用标志。`Style` 增加可选的 `states: Option<Box<StateStyle>>`，**SceneBuilder** 按标志合并 `StateStyle`。
- **双击判定需要时间源（新发现缺口 B）**：运行时增加 Sans-I/O 时钟。宿主在每次分发前传入当前时间，运行时对外报告下一次需要唤醒的时刻（`next_deadline`）。双击、Tooltip 延迟、光标闪烁、过渡动画和惯性滚动共用这一机制。运行时不起线程，也不调用系统时间。

### 5. 宿主映射

- **`ironside-platform`**：`InputEvent` 增加 `Ime`、`FileDrop`（来自 `HoveredFile`/`DroppedFile`/`HoveredFileCancelled`）、`PointerEntered`/`PointerLeft`（来自 `CursorEntered`/`CursorLeft`），并补齐 `Up` 和 `Move` 的转发。
- **桌面宿主**：焦点控件接受文本输入时调用 `Window::set_ime_allowed(true)`，并用 `set_ime_cursor_area` 上报光标矩形作为候选框锚点。光标矩形由文本控件在布局后经运行时报告。
- **终端宿主**：映射 crossterm 的 `Moved`、`Drag`、`Up`、`ScrollUp`/`ScrollDown` 和 `Paste`，并启用 bracketed paste。
- **`AppController`**：`on_touch` 把 `Down`/`Move`/`Up`/`Cancel` 映射为 `pointer_type == Touch` 的完整指针事件。多指手势不在本 ADR 范围内。

### 6. 测试

所有新事件都能在无窗口环境下通过 `Runtime::dispatch_event` 或 `Application::handle_platform_event` 注入，并断言状态或 **RenderScene**。时钟由测试手动推进。

## 已定事项（第一轮评审）

1. **外部拖入 URL 或文本**：winit 0.30 只提供文件路径。首版只支持拖入文件，`DropPayload::Url` 和 `DropPayload::Text` 变体先保留，另开工单在 `ironside-platform` 为三个系统实现原生拖放。阶段 6 的验收场景相应改为「拖入文件」。
2. **破坏性变更**：在 0.5.0 中直接修改 `PointerEvent`，并为 `Event`、`Key`、`PointerEventKind`、`DropPayload` 加 `#[non_exhaustive]`，以后增加变体不再破坏下游。
3. **时钟**：在本 ADR 内定义最小形态（宿主传入当前时间，运行时输出 `next_deadline`），不单独写 ADR。阶段 5 的过渡动画复用同一机制。

## Considered Options

- **组件内拖放单独定义 `DragStart`/`DragOver`/`Drop` 事件**：接近 HTML 拖放模型。放弃原因：列宽调整、滑块、排序本质上都是「按下后持续跟踪指针」，指针捕获更简单，也不需要数据载荷。
- **快捷键作为独立 `Event::Command` 由宿主产生**：控件不用关心修饰键。放弃原因：同一组键在文本框和表格里含义不同（如 Cmd+A），宿主无法知道上下文；查表留给控件更直接。
- **剪贴板放进 `ironside-platform`**：接近 GLOSSARY 中 **Platform Host** 的定义。放弃原因：第 3 层控件无法依赖第 4 层；trait 放在 `ironside-core`，`ironside-platform` 以后可以提供原生实现。

## Consequences

- `ironside-core`、`ironside-engine`、`ironside-platform`、`ironside-render-terminal`、`ironside-ui` 都需要修改；依赖方向不变，不新增外部依赖。
- GLOSSARY 需要新增 **Pointer Capture**、**Clipboard** 等术语。
- `StateStyle` 将第一次被实际使用。
