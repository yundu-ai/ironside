# 让 adownloadmanager（ADM）能以 ironside 为界面底座：能力缺口与补齐计划

**Status:** ready-for-agent

---

## 背景

adownloadmanager（下称 ADM，路径 `/Users/cyrus/codes/hubs/adownloadmanager`）是一个跨端下载管理器，界面层目前用 Dioxus 0.7 实现：

- `crates/ui/adm-ui`、`apps/desktop`、`apps/mobile` 合计约 3.7 万行 Rust，88 个文件使用 `rsx!`，另有约 6000 行 CSS（`apps/desktop/assets/*.css`）。
- 桌面端额外依赖 `arboard`（剪贴板）、`muda`（原生菜单）、`rfd`（文件对话框）、`tray-icon`（托盘），用 `tokio` + WebSocket 与守护进程 `adm-daemon` 通信。
- 界面测试依赖 `dioxus-ssr` 做渲染快照（`cargo test -p adm-desktop --lib ssr_renders_`）。

目标是让 ADM 的界面层可以迁移到 ironside。本文列出 ironside 当前（0.4.0）阻碍迁移的缺口，并给出补齐计划。**本文只要求修改 ironside 仓库，不要求修改 ADM。**

### 已经可以接入的部分（无需本计划）

`ironside-kernel` + `ironside-protocol` 可以直接把 ADM 的 `DownloadManager` 包装为 `KernelApp`，对外提供 MCP stdio 与 `--json` 无头 CLI。这条路径不依赖下面任何缺口。

## ADM 界面实际用到的能力（统计自 ADM 源码）

| 能力 | ADM 中的出现次数 / 位置 |
| --- | --- |
| `input` 文本框 | 809 处（新建下载 URL、设置、代理、站点登录等） |
| `select` 下拉框 | 493 处 |
| `progress` 进度条 | 239 处 |
| `title:` 悬浮提示 | 331 处 |
| `checkbox` | 68 处 |
| 内联 SVG 图标 | 69 处 |
| 拖放 `ondrop`/`ondrag` | 22 处，另有独立拖放窗口 `apps/desktop/src/windows/drop_target.rs` |
| 键盘处理 `onkeydown` | 14 处 |
| 右键菜单 `oncontextmenu` | 5 处（`components/tasks/context_menu.rs`） |
| 多窗口 | `apps/desktop/src/windows/{progress,complete,drop_target,offer}` |
| 任务表格 | `components/tasks/{table,row,columns_popover}.rs`（列显隐、排序、多选） |
| 对话框 / 弹层 | `components/dialogs/*`、`publish/qr_modal.rs`、`scheduler/power_modal.rs` |
| 多步向导 + 树视图 | `components/grabber/{wizard,tree_view}.rs` |
| 运行时多语言 | `apps/desktop/src/i18n`，约 884 处调用 |

## 能力缺口清单

每一项都给出了 ironside 中的证据位置。标注「待核实」的项，要先读代码确认，再决定是否开票。

### P0：不补齐就无法迁移任何主界面

1. **文本编辑**
   - `SemanticTextInput`（`crates/engine/src/semantic_surface/widgets.rs`）只支持在末尾追加字符、`Backspace` 删除最后一个字符、`Enter` 提交，不支持光标移动、选区、粘贴、Delete、Home/End。
   - `crates/core/src/text.rs` 里已有 `selection_start`/`selection_end` 的编辑状态，但没有接入任何控件。
   - `ironside_core::component::Key`（`crates/core/src/component/event.rs`）只有 9 个键，缺少 Delete、Home、End、PageUp/PageDown、F1–F12，也没有带 Ctrl/Cmd 修饰的快捷键语义（全选、复制、剪切、粘贴、撤销）。
   - 没有 IME（中文输入法）组字事件：`ironside-platform` 的 `InputEvent` 只有 Pointer 和 Keyboard，没有 winit 的 `Ime` 事件。中文用户无法输入。
   - 缺少多行文本框（TextArea 现在和 TextInput 共用同一实现）和密码框（站点登录、代理认证要用）。

2. **滚动**
   - `Overflow`（`crates/core/src/style/layout.rs`）只有 `Visible` 和 `Clip`，没有 `Scroll`/`Auto`，也没有滚动偏移状态。
   - `ironside-platform` 的 `PointerKind::Scroll(i32, i32)` 已有滚轮事件，但没有分发到组件层：`ironside_core::component::Event` 里没有滚轮事件。
   - 缺少虚拟化长列表。ADM 任务列表可能有上千行，并且每秒都要刷新速度和进度。

3. **指针事件模型**
   - `ironside_core::component::PointerEvent` 只有 `widget_id`、`position`、`button`，相当于只有「点击」。缺少按下/抬起/移动/进入/离开/双击。
   - `StateStyle.hovered` 已有定义，但没有悬停事件来驱动它（待核实宿主是否另有悬停分发）。
   - 缺少拖放：既缺组件内拖拽（列宽调整、排序），也缺从操作系统拖入文件或 URL（winit 的 `DroppedFile`/`HoveredFile`）。

4. **浮层与层级**
   - 布局只有 `Flex` 和 `Stack` 两种模式，没有绝对定位，也没有覆盖层（overlay）的层级机制。
   - 因此没法做模态对话框（遮罩、焦点锁定、Esc 关闭）、锚定定位的下拉框/Popover/右键菜单，以及悬浮提示（Tooltip）。
   - `SemanticRole` 已定义 `Dialog`/`AlertDialog`/`Menu`/`MenuItem`/`Tooltip`，但 `semantic_surface/mapper.rs` 没有为它们提供交互实现。

5. **表单与数据控件**
   - `SemanticRole` 已定义 `Select`、`Slider`、`Progress`、`TabList`/`Tab`/`TabPanel`、`Table`、`Tree`。但 mapper 只为 Button/Tab/MenuItem、Checkbox、TextInput/TextArea 提供了交互组件，`Table`/`Tree`/`Grid` 只是按普通列表渲染（`mapper.rs` 约 69–80 行）。
   - ADM 需要的控件：下拉框、单选、开关、滑块、数字输入、进度条（含分段进度，见 `adm-ui/src/components/segment_strip.rs`）、选项卡、树视图（带勾选）、数据表格（表头、列显隐、列宽、排序、Shift/Ctrl 多选、行右键菜单）。
   - 需要先确定组件化的公开 API 形态：应用开发者是直接写 Widget/Component，还是只能通过 Semantic Tree 与 ViewOverride 来描述界面。这一点要写成 ADR，再开始实现控件。

### P1：桌面外壳集成

6. **多窗口**：`WinitHost::run(config, root)`（`crates/ui/src/desktop_host/winit_host.rs`）只创建一个窗口。ADM 还需要进度小窗、完成提示窗、悬浮拖放窗，以及运行期创建、隐藏、显示窗口（关闭时隐藏到托盘）。

7. **宿主扩展点**。ironside 不必自己实现托盘、原生菜单、文件对话框、剪贴板，但必须让应用能自己接入 `tray-icon`、`muda`、`rfd`、`arboard`。为此需要：
   - 拿到原生窗口句柄（`raw-window-handle`）；
   - 能向 winit 事件循环注入应用自定义事件（托盘点击、菜单命令）；
   - 能在事件循环中控制窗口（显示/隐藏/聚焦、修改标题、任务栏进度）。
   - 剪贴板至少要有一个 trait seam，让文本框可以粘贴。

8. **外部异步数据驱动界面**：ADM 在 tokio 线程收到 WebSocket 推送后要更新界面。目前 `EventLoopProxy` 唤醒是绑在 `AgentKernel` 上的（`winit_host.rs` 的 `run_with_kernel_sync`、`handle.bind_wakeup`）。待核实：不使用 Kernel 时，Signal 从别的线程更新后能否唤醒重绘（`DesktopApp::flush_external_updates` 是一个入口）。如果不能，需要提供一个不依赖 Kernel 的跨线程更新 API，并给出 tokio 示例。

### P2：表现力与工程化

9. **样式表达力**。`Style`（`crates/core/src/style/style.rs`）目前缺少：
   - 绝对定位、Grid 布局；
   - 分边边框和分角圆角、阴影、渐变；
   - 字体族、行高、字间距、文本省略号（`text-overflow: ellipsis`，表格单元格要用）；
   - 光标形状；
   - 过渡动画（悬停、展开收起、进度平滑过渡）。
   - 运行时主题切换在 ADR-006 中有设计，但 `crates/core`、`crates/engine` 里搜不到主题相关代码（待核实是否在别处实现）。ADM 有浅色/深色主题。

10. **文本**
    - 中日韩字体回退：`TextMeasurer` 会加载系统字体（`crates/render-gpu/src/text/measurer.rs`）。待核实中英混排、Emoji 的测量和绘制是否一致。
    - 缺少富文本：同一段落内混排粗体、颜色、等宽字体。
    - 缺少可选中、可复制的只读文本：日志、诊断信息、校验和面板要用。

11. **图标**：ADM 用内联 SVG 图标。待核实 `VectorGraphic`（`crates/render-gpu/src/vector`）的路径解析能否覆盖 ADM 图标所用的 SVG 子集（`apps/desktop/src/icons`）。

12. **界面测试 Seam**：ADM 目前靠 `dioxus-ssr` 做渲染快照测试。ironside 需要提供一套等价且有文档的测试方式，比如用 `memory_renderer` 或 Semantic Tree 观测做断言，并给出示例：挂载组件、注入事件、断言输出。

13. **性能基线**：需要一个基准，验证「1000 行任务表格、每秒刷新全部行的速度和进度」时的增量重绘耗时和 CPU 占用。

14. **移动端与鸿蒙**（待核实，优先级最低）：`AppController` 和 `platform-shells/` 已经有了。还要确认触摸手势、惯性滚动、软键盘弹出与避让、安全区域是否齐全。

15. **发布形态**：`ironside-ui`（`DesktopHost`/`AppController` 门面）是 `publish = false`，ADM 只能用 git 依赖接入。需要决定是发布 `ironside-ui`，还是把应用开发者需要的门面拆成一个可发布的 crate。

### 已有计划、不重复开票

- 系统原生无障碍：见 `.scratch/platform-a11y-bridge/`。

## 实施计划

每个阶段先写 ADR 或 spec，再按 `docs/agents/issue-tracker.md` 的规范拆成 `.scratch/adm-adoption/issues/NN-<slug>.md` 工单，一个工单一个文件，写明 `Status:` 和 `Blocked by:`。

### 阶段 0：核实与决策（必须先做）

1. 逐条核实上面标「待核实」的项，在本文末尾 `## Comments` 下记录结论，删掉不成立的缺口。
2. 写 ADR：**应用开发者组件 API 与控件库归属**。内容包括：控件放在 `ironside-engine` 还是新建一个第 4/5 层 crate；控件与 Semantic Tree 的关系；是否需要声明式宏。新建 crate 必须符合五层单向依赖，并同步更新 `.agents/rules/ironside-architecture.md`、`README*.md` 和 `apps/web` 文档站的 crate 清单。
3. 写 ADR：**输入事件模型**（指针全生命周期、滚轮、IME、拖放、快捷键）和 **覆盖层与层级模型**（overlay 栈、焦点锁定、锚定定位）。
4. 按阶段 1–5 拆工单。

### 阶段 1：输入基础（缺口 1、3）

- 扩展 `ironside_core::component::Event`，增加完整的指针生命周期、悬停、双击、滚轮，以及 IME 的组字、提交事件；扩展 `Key`。
- 在 `ironside-platform` 映射 winit 的 `Ime`、`DroppedFile`/`HoveredFile`、`CursorEntered/Left` 事件；在宿主层启用 IME，并上报光标位置作为候选框锚点。
- 实现可编辑文本控件：光标、选区、键盘导航、快捷键、剪贴板 trait、IME 组字下划线、多行模式和密码模式。
- 用离线测试覆盖：在无窗口环境下注入事件序列，断言文本状态。

### 阶段 2：滚动与覆盖层（缺口 2、4）

- 增加 `Overflow::Scroll`/`Auto`、滚动偏移状态、滚动条绘制，同步修改 Hit Test 的坐标换算。
- 实现虚拟化列表：固定行高优先，只布局和绘制可见区域内的行。
- 实现覆盖层栈：模态对话框、Popover、右键菜单、Tooltip，含锚定定位、碰到边缘时翻转、Esc 和点击外部关闭、焦点锁定与归还。

### 阶段 3：控件库（缺口 5）

- 按阶段 0 的 ADR 实现：下拉框、单选、开关、滑块、数字输入、进度条、分段进度条、选项卡、带勾选的树视图。
- 实现数据表格：表头、排序、列显隐、列宽拖拽、单选/多选（Shift 和 Ctrl/Cmd）、行右键菜单，基于阶段 2 的虚拟列表。
- 每个控件都要映射到对应的 `SemanticRole`，保证 Agent 观测和终端降级渲染可用。

### 阶段 4：桌面宿主（缺口 6、7、8）

- `WinitHost` 支持多窗口：运行期创建、关闭、隐藏、显示，每个窗口挂一个独立组件根。
- 暴露宿主扩展点：原生窗口句柄、自定义事件注入、窗口控制 API。
- 提供不依赖 Kernel 的跨线程界面更新 API，附带 tokio 示例。
- 示例要演示与 `tray-icon`、`muda`、`rfd`、`arboard` 的集成。这些只作为示例的 dev-dependencies，不进入核心 crate。

### 阶段 5：样式、文本、测试与性能（缺口 9–13）

- 补齐 `Style` 字段和运行时主题切换，并实现对应的 GPU 渲染与终端降级。
- 实现文本省略号、富文本段落和可选中文本。
- 编写界面测试 Seam 的文档和示例。
- 增加性能基准，记录基线数值。

### 阶段 6：验收示例

新增 `crates/ui/examples/download-manager.rs`（按 500 行红线拆模块）。示例使用虚构数据，不依赖 ADM 代码，要求覆盖：

- 1000 行虚拟化任务表格，每秒刷新速度和进度；支持排序、多选、右键菜单（暂停/删除/打开目录）；
- 「新建下载」模态对话框：URL 文本框（可用中文输入法输入、可粘贴）、保存目录（调用 `rfd`）、分类下拉框；
- 设置页：选项卡、开关、滑块、数字输入；
- 关闭窗口时隐藏到托盘，托盘菜单可恢复窗口；
- 从 Finder/资源管理器拖入一个 URL 或文件即可新建任务；
- 浅色/深色主题切换；
- 同一份界面可以用 `--terminal` 降级运行，并能用 `--json observe` 输出语义树。

### 阶段 7：发布

- 按阶段 0 的决策发布门面 crate，更新 `docs/RELEASE.md` 和可发布包数量，并同步更新 `README*.md` 和 `apps/web` 文档站（中英双语）。

## 完成标准

- 缺口清单中所有 P0、P1 项已关闭，或经核实不成立并记录了原因。
- 阶段 6 的验收示例在 macOS 上可以手动跑通全部场景；Linux 和 Windows 至少通过交叉 clippy。
- `.agents/rules/ironside-architecture.md` 第 3 节的全部门禁通过，0 warning；涉及 `apps/web` 时 `.agents/rules/web-architecture.md` 第 4 节的门禁也通过。
- 新增或修改的 ADR 已加入 `docs/adr/` 索引，新术语已写入 `GLOSSARY.md`。

## Comments

### 2026-12-16 阶段 0 核实记录（工单 `issues/01-verify-pending-gaps.md`）

全部「待核实」项均成立，没有需要删除的缺口。缺口 10 部分成立，范围已收窄。

**缺口 3（悬停分发）：成立。**
- `StateStyle`（`crates/core/src/style/style.rs:90`）在全仓没有任何消费方，`Style` 也没有字段挂载它，它目前是一个死类型。
- 桌面：`Application::handle_platform_event`（`crates/ui/src/application/mod.rs`）只处理 `PointerKind::Down`，`Move`/`Up`/`Scroll` 被直接丢弃；`WinitRunner`（`crates/ui/src/desktop_host/winit_host.rs`）在 `CursorMoved` 时只记录坐标，`MouseInput` 只处理 `Pressed`。
- 终端：`TerminalHost`（`crates/render-terminal/src/host.rs:46`）只接受 `MouseEventKind::Down`。
- 结论：任何宿主都没有悬停、移动、抬起分发。

**缺口 8（无 Kernel 的跨线程唤醒）：成立。**
- `Signal` 基于 `Rc<RefCell<..>>`，是 `!Send`。
- `WinitHost::run` 不暴露 `EventLoopProxy`；`DesktopWakeEvent` 只有 `KernelChanged` 一个变体，`user_event` 只在传入 `KernelSurfaceSync` 时才响应。
- `DesktopApp::flush_external_updates` 只是 UI 线程上的 flush 入口，不解决跨线程唤醒。
- 现有绕行办法：`crates/ui/examples/native-island.rs` 自建 `EventLoop<IslandWakeEvent>` 并手写整个 `ApplicationHandler`（含 GPU 渲染器生命周期）。能用，但不是 API。

**缺口 9（主题）：成立。**
- `crates/` 下搜不到 `theme`、`ThemeMode`、`DesignToken`。ADR-0012 已记录废弃 `ironside-theme` 占位包。ADR-006 没有实现。
- 另外，`semantic_surface` 的配色是 `mapper.rs` 里的常量（如 `FG_MUTED`、`BG_PANEL`），默认映射目前无法换肤。

**缺口 10（中日韩字体回退与 Emoji）：部分成立。**
- 一致的部分：测量（`CosmicTextMeasurer`，`crates/render-gpu/src/text/measurer.rs`）和绘制（`crates/render-gpu/src/text/mod.rs` 的 `prepare_text`）使用相同配置：`Family::SansSerif`、`Shaping::Advanced`、系统字体，加上 cosmic-text 自带的字体回退。所以中英混排在两边走同一条回退路径。
- 仍然存在的问题：
  1. 测量和绘制各持有一个独立的 `FontSystem`。`DesktopApp::new` 内部固定调用 `CosmicTextMeasurer::new()`，应用无法经 `WinitHost` 给测量端注册内置字体；如果只给一端注册字体，两边的结果就会不一致。
  2. 测量用逻辑字号，绘制用物理字号（`font_size * scale`）。hinting 和取整可能带来 1px 级的宽度差，导致换行边界不一致。目前没有测试覆盖。
  3. 彩色 Emoji：`SwashContent::Color` 被压成 alpha 掩码再按文字颜色着色，彩色 Emoji 会画成单色剪影。
  4. `render-gpu` 没有任何中日韩或 Emoji 的测量/绘制一致性测试。

**缺口 11（图标）：成立，并已具体化。**
- 受本次硬性约束（不读取 ADM 代码），没有去核对 `apps/desktop/src/icons`，改为对照通用线框图标集（Lucide、Feather 风格）常用的 SVG 子集。
- 已支持：SVG 导入（`ironside-engine` 的 `svg` feature，`crates/engine/src/vector/svg.rs`）支持 `svg`/`g`/`rect`/`circle`/`line`/`path`/`text`/`title`/`desc`，属性白名单为 `fill`、`fill-opacity`、`stroke`、`stroke-opacity`、`stroke-width`、`font-size` 等；`path` 的 `d` 由 `svgtypes` 解析，命令全覆盖（含弧线）。
- 未支持：`currentColor`（图标跟随文字色或主题色）、`stroke-linecap`/`stroke-linejoin`（线框图标普遍用 `round`）、`polyline`/`polygon`/`ellipse`、`rect` 的 `rx`/`ry`、`transform`、`fill-rule="evenodd"`（光栅化固定为 `Winding`）、`opacity`、`<use>`/`<defs>`。在 `Strict` 策略下这些属性会直接报错；在 `SkipWithWarnings` 策略下会被忽略，图标画错。
- 如需按 ADM 实际图标核对，需要用户提供图标清单或允许读取该目录。

**缺口 14（移动端与鸿蒙）：成立。**
- `AppController::on_touch`（`crates/ui/src/app_controller/input.rs`）只把 `Down` 映射为点击，`Move` 直接返回 `false`。没有多指、手势、惯性滚动。
- 没有安全区域或软键盘高度的 inset API。
- 软键盘只能传入已提交的文本（iOS 用 `UIKeyInput.insertText`），没有组字（marked text）。iOS 壳加载后直接 `becomeFirstResponder`，键盘显隐不跟随焦点。

**抽查其余缺口时的修正：**
- 缺口 1：`crates/core/src/text.rs` 的编辑状态在 `examples/native-island.rs` 里被原生输入框使用，但引擎内的控件没有接入。原描述基本成立。
- 缺口 7：`raw-window-handle` 已经是 `ironside-platform` 的依赖（Native View Island 在用），`WinitHost` 只是没有对外暴露 `Window`。这一项的工作量比预想的小。
- 缺口 3（拖放）：winit 0.30 只提供文件路径（`DroppedFile`/`HoveredFile`/`HoveredFileCancelled`），**不支持拖入 URL 或文本**。从浏览器拖入 URL 需要在 `ironside-platform` 里为每个系统写原生代码（macOS `NSDraggingDestination`、Windows `IDropTarget`、Linux XDND/Wayland）。
- ADR 索引：`docs/adr/` 下没有索引文件，实际的索引在 `apps/web/src/pages/docs/catalog/{zh,en}-reference.ts`。新增 ADR 需要同步这两个文件并跑 web 门禁。

**新发现的缺口：**
- **A. 高频状态推送没有合适的 Kernel 入口。** `KernelApp`（`crates/kernel/src/app.rs`）只能通过 `Action` 改变状态。ADM 每秒推送上千行进度，如果每次都作为 `Action`，就要写入 **Action Log** 并递增 **Revision**，日志会膨胀，审计记录也会被噪声淹没。这与 ADR-0013「Action 是唯一正式入口」相关，见 ADR-0015 待决问题。
- **B. 运行时没有时钟和定时器。** Tooltip 延迟、光标闪烁、过渡动画、惯性滚动、双击判定都需要时间源和到期唤醒，`ironside-engine` 目前没有。见 ADR-0016、ADR-0017。
- **C. 没有指针捕获。** 列宽拖拽、滑块拖动需要在指针离开控件后继续接收移动事件。见 ADR-0016。
- **D. 外部拖入 URL 或文本需要平台原生代码**（见上面对缺口 3 的修正）。

### 2026-12-16 ADR 第一轮评审结论（用户确认）

- **控件库**：新建第 4 层 crate（暂名 `ironside-widgets`，名称待定），`semantic_surface` 从 `ironside-engine` 迁入该 crate（ADR-0015 决策 1）。
- **声明式宏**：要做。实现形式（过程宏或 `macro_rules!`）待定（ADR-0015 待决问题 2）。
- **纯组件界面的 Agent 观测**：要支持。方案是 `WidgetNode` 语义标注 + UI 线程投影 + 内置 `WidgetSurfaceApp`，属于对 ADR-0013 第 2、7 条的修订（ADR-0015 决策 4、7）。
- **高频状态推送**：采用「不审计 Action」（ADR-0015 决策 5）。
- **外部拖放**：首版只支持文件。**阶段 6 验收场景「拖入一个 URL 或文件」改为「拖入文件」**，URL/文本拖放另开工单（ADR-0016）。
- **破坏性变更**：0.5.0 直接改，并加 `#[non_exhaustive]`（ADR-0016）。
- **时钟**：在 ADR-0016 内定义，不单独写 ADR。
- **原生控件岛**：模态覆盖层打开时自动隐藏，非模态覆盖层只隐藏与其相交的原生控件岛（ADR-0017 决策 9）。
- **覆盖层**：限制在所在窗口内（ADR-0017 决策 10）。

### 2026-12-16 缺口 11 补充核实：按 ADM 实际图标核对（用户已允许读取 ADM 图标）

方法：从 ADM 的 `apps/desktop/src/icons/{mod,actions}.rs` 和 `components/scheduler/power_modal.rs` 提取全部 63 个 `rsx!` 内联 `svg`，转成 SVG 文本，用 ironside 真实的导入器 `ironside_engine::vector::parse_svg` 分别以 `Strict` 和 `SkipWithWarnings` 两种策略解析。脚本和临时 crate 放在 `/tmp/adm-icon-check/`，没有写入任何一个仓库。`adm-ui` 和 `apps/mobile` 中没有内联 `svg`。

结果：

| 条件 | 通过 / 总数 |
| --- | --- |
| 原样，`Strict` | 0 / 63 |
| 原样，`SkipWithWarnings` | 0 / 63（全部硬错误：`currentColor` 不是合法颜色） |
| 把 `currentColor` 换成固定色、去掉 `stroke-linecap`/`stroke-linejoin` 后，`Strict` | 22 / 63 |

按影响面排序的缺失能力（括号内为受影响的图标数）：

1. `currentColor`（62）：几乎所有图标都靠它跟随文字颜色和主题。在 `SkipWithWarnings` 下也是硬错误。
2. `stroke-linecap` / `stroke-linejoin`（58）：全部线框图标都用 `round`，光栅化目前固定用 tiny-skia 默认的 butt/miter。
3. `<polyline>`（21）、`<rect rx>`（15）、`<polygon>`（5）、`<ellipse>`（1）。
4. 第 63 个不是图标，而是 `power_modal.rs` 中的环形进度：用到 `class`、`fill="var(--background)"`、`stroke-dasharray`/`stroke-dashoffset` 和 `transform="rotate(...)"`。建议用阶段 3 的环形 `Progress` 控件实现，不扩展 SVG 导入器去支持 CSS 变量。

**ironside 官网图标**（`apps/web/public/icons/`，12 个品牌图标）：`Strict` 下 5 / 12 通过。缺失：`<defs>`/`<use>`/`<symbol>`（cargo）、渐变 `fill="url(#...)"`（file-rust、linux-tux，硬错误）、`<filter>`（linux-tux）、`fill-rule`、`opacity`、`stroke-miterlimit`，以及 `data-*` 属性。这些是官网用的多色品牌图标，不在 ADM 界面需求范围内，列出来仅供参考。

**结论**：要让 ADM 图标全部通过，至少需要：`currentColor`（导入时保留为「继承文字颜色」，绘制时由 **Widget** 的 `color` 决定）、`stroke-linecap`/`stroke-linejoin`、`polyline`/`polygon`/`ellipse`、`rect` 的 `rx`/`ry`。这些放进阶段 5 的图标工单。`currentColor` 需要改动 `ironside-core` 的 `VectorPrimitive` 颜色类型（`Option<Color>` 改为能表达「继承」的枚举），属于破坏性变更，跟 0.5.0 一起做。

### 2026-12-16 新增需求：WebAssembly 支持（用户要求）

用户要求 ironside 支持 wasm，范围是三档全部要做：无头层可编译可运行、浏览器界面、WASI 组件。已安装 `wasm32-unknown-unknown` 目标并实测了全部 crate，结论与方案见 `docs/adr/0018-webassembly-support.md`（状态：提议，待确认）。要点：

- 第 1–3 层、`ironside-protocol`、`ironside-plugins`、`ironside-render-gpu` 在两个 wasm 目标上都能编译；`ironside-render-terminal`（crossterm）和 `ironside-ui` 两个目标都编译失败，`ironside-platform` 在 `wasm32-wasip2` 上编译失败。
- 能编译不等于能运行：`KernelHandle::spawn` 会创建线程，`.wait()` 会阻塞；GPU 初始化用 `pollster::block_on`；浏览器没有系统字体。这三处在浏览器里都会 panic 或卡死。
- 会修订 ADR-0016 的剪贴板（读取改为可延迟）和拖放（文件不再假设有路径）。

### 2026-12-16 ADR-0018 评审结论与交接：实施顺序

**ADR-0018 已批准**，6 个待决问题全部按推荐方案执行。用户补充了定位：**ironside 只负责跨端跨平台，不负责 web 端**；浏览器只是 wasm 必需的一个 **Platform Host**，浏览器相关依赖只在 wasm 目标下、只在必需的模块中引入（ADR-0018 决策 0）。ADR-0013 第 8 条和 ADR-0016 的剪贴板、拖放类型已按 ADR-0018 决策 5 修订。

**阶段 0 完成**：ADR-0015、0016、0017、0018 均已批准并加入 `apps/web` 中英双语 ADR 索引。工单 01–05 为 `done`。按用户要求，本会话只记录工单，实现交给后续 agent。

**工单清单**：`issues/06`–`issues/45`，共 40 个，均为 `ready-for-agent`。06–40 对应 spec 阶段 1–5，41–45 对应 wasm 支持。

**按依赖分层的实施顺序**（同一层内的工单彼此没有依赖，可以并行；每个工单的 `Blocked by:` 是准确的依赖）：

| 层 | 工单 |
| --- | --- |
| 0 | 41 wasm 无头层与门禁（**建议最先做**，之后每个工单都能跑 wasm 门禁）、06 输入事件类型、07 新建 `ironside-widget` 并迁入 `semantic_surface`、18 不审计 Action、42 GPU 异步初始化 |
| 1 | 08 指针生命周期与悬停、09 运行时时钟、11 剪贴板与快捷键表、15 绝对定位与锚定、19 组件语义投影、36 SVG 图标子集、45 WASI 命令组件 |
| 2 | 10 宿主输入映射、20 声明式宏、22 进度控件、30 盒模型视觉与 Grid |
| 3 | 12 文本控件、13 滚动、26 多窗口、31 文本样式与光标、32 过渡动画、40 外部 URL/文本拖放、43 浏览器宿主 |
| 4 | 14 虚拟列表、16 覆盖层栈、27 宿主扩展点、28 跨线程更新、34 富文本与可选中文本、35 GPU 文本一致性、39 移动端输入 |
| 5 | 17 原生控件岛隐藏、21 表单控件、29 桌面集成示例、44 浏览器示例 |
| 6 | 23 选项卡与树、24 数据表格、37 界面测试 Seam 文档 |
| 7 | 25 默认映射改用控件库、38 性能基准 |
| 8 | 33 运行时主题切换 |

阶段 6 验收示例和阶段 7 发布还没有拆工单。前面的工单完成后，再按本 spec 和 ADR-0018 已定事项 5（浏览器上去掉托盘、多窗口、`rfd`、关闭隐藏）拆分。

**给实现者的注意事项**：
- 工单 06、19、36 以及 ADR-0016、0017 中的类型变更都是破坏性的，统一在 0.5.0 中发布。按约束，**修改发布流程或发版前要先问用户**。
- 工单 07 新增 2 个 crate，Workspace 从 11 包变为 13 包。要同步 `.agents/rules/ironside-architecture.md`、ADR-0014 包清单、GLOSSARY、`README*.md`、`apps/web` 双语 crate 清单与可发布包数量，以及 `crates/xtask` 的发版拓扑。
- 只能读取 ADM 的图标（用户已允许），不得读写或依赖 ADM 的其他代码；验收示例只用虚构数据。阶段 0 的图标核对脚本在 `/tmp/adm-icon-check/`，这是临时目录，可能已经被清理。
- `apps/web` 的 `oxlint` 在 HEAD 上就有 4 个 warning（`src/lib/mesh-renderer.ts`、`src/lib/mesh3d.ts`、`src/components/site/cursor.tsx`），不是本次引入的。要不要修，由用户决定。
