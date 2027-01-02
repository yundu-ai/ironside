# Spec: 移动端系统级交互保真、多行文本与虚拟化列表、旗舰吃狗粮与一体化 `is dev` 六端 DX

Status: ready-for-agent

关联决策：ADR-0032、ADR-0033、ADR-0034（与 `.scratch/next-gen-native-six-platform-architecture/spec.md` 所覆盖的 ADR-0028–0031 互补，共同完成纯原生六端全部 6 大架构差距的规格闭环）。术语遵循 `GLOSSARY.md`。

## Problem Statement

在打通物理 **iPhone 17 Pro** 真机 Metal 渲染（单帧 `62.17 µs`、0 Hitches）以及规划好底层渲染线程、声明式 ABI 与 Android/HarmonyOS 上机流水线（ADR-0028–0031）之后，Ironside 距离“像系统原生 App 一样顺手、能承载大型生产力应用、且开发者一条命令即可六端高效迭代”仍存在三项面向最终用户与开发者的直接体验断层：

1. **移动端系统级交互保真度不足**：在真实触控与中文输入法场景下，缺少系统原生编辑菜单（复制/剪切/粘贴/全选）、选区放大镜与触觉反馈、分平台滚动惯性与橡皮筋阻尼物理，也缺少统一的 **Gesture Arena（手势仲裁器）** 来协调嵌套滚动、系统边缘侧滑返回、下拉刷新、长按选区与点击竞争，容易出现误弹软键盘、整屏误拖与手势打架。
2. **高频核心富交互组件深度薄弱**：当前文本控件仅支持简单单行/多行字符串，缺乏 Unicode 扩展字素簇安全编辑、双向文本（BiDi）视觉光标与选区映射、IME 预编辑隔离层及命令式撤销/重做栈；列表控件缺少万级条目虚拟化、变高前缀和缓存与滚动锚定，且大数据量下全量构建 **Semantic Tree** 与无障碍节点会击穿 120Hz 帧预算。
3. **缺少真实复杂业务吃狗粮与一体化 `is dev` 开发者体验**：目前真机验收仍停留在简单 Todo Demo，无法暴露多页面导航、万级变高列表、多行 IME、异步长任务与后台恢复的真实工程瓶颈；同时开发者在六端间切换联调仍需手工拼接多条平台脚本与设备工具命令，缺少统一的诊断、构建、签名、真机拉起、实时日志流与状态保活重载体验。

## Solution

围绕纯原生六端渲染红线（Windows / macOS / Linux / Android / iOS / HarmonyOS，生产零 WebView / 零 Web DOM），交付一套由三大能力支柱构成的端到端体验与工具链升级：

1. **移动端系统级交互保真度与确定性手势仲裁（ADR-0032）**：
   - 将 iOS/Android/HarmonyOS 软键盘输入收口至真实宿主视图与可编辑语义白名单，补齐预编辑下划线渲染、候选词上屏、键盘深浅色外观联动，并桥接平台原生上下文编辑菜单（iOS `UIEditMenuInteraction`、Android `ActionMode`、HarmonyOS 系统文本菜单）与选区放大镜/触觉反馈；
   - 在核心引擎层落地分平台滚动物理配置文件（`ScrollPhysicsProfile`）与分轴锁定机制，以及无 I/O、可确定性回放的 **Gesture Arena**（支持 `Tap`、`DoubleTap`、`LongPress`、`VerticalDrag`、`HorizontalDrag`、`PinchScale`、嵌套滚动余量移交与系统边缘侧滑返回避让）。
2. **生产级多行文本编辑引擎与万级虚拟化列表（ADR-0033）**：
   - 构建独立的 `TextEditorModel`（分段缓冲/Rope + Unicode UAX #29 扩展字素簇 + UAX #9 BiDi 逻辑/视觉坐标双向映射 + IME 预编辑隔离层 + 合并窗口 Undo/Redo 撤销栈 + **EditLease** 并发协同）；
   - 提供一等公民 `VirtualList` 与 `VirtualGrid`（视口窗口 + 超扫缓冲区 + 定/变高前缀和索引 + 按稳定业务 `ItemKey` 的滚动锚定与局部状态复用），并实现大数据量下的 **Semantic Tree** 与无障碍按需窗口化同步。
3. **旗舰业务吃狗粮验收门禁与一体化 `is dev` 六端 CLI（ADR-0034）**：
   - 交付覆盖 7 项复杂生产力能力的统一旗舰吃狗粮应用（100% 共享同一 `KernelApp` 与业务视图），取代简单 Todo Demo 成为六大原生平台晋升 `Verified` 的硬门槛；
   - 在 `is` CLI 中统一收口 `is doctor`、`is run`、`is dev`（基于 **Agent Kernel** 确定性 **Action Log** 实现无脚本状态保活重启）与 `is package`，并由发布审计门禁守卫生产零 Web DOM 与零 Debug 残留。

## User Stories

### 移动端系统级交互保真度与手势仲裁（ADR-0032）

1. 作为 iOS 真机用户，当我点击输入框唤起软键盘时，我希望键盘左下角的地球键和听写键在浅色与深色模式下都清晰可见，且能顺畅在中英文及第三方输入法之间切换。
2. 作为移动端中文输入法用户，当我使用拼音输入法连续敲击拼音时，我希望输入框光标处实时显示带下划线的预编辑文字，点击候选词或确认键后文字准确上屏，按完成/回车键能直接提交表单。
3. 作为移动端用户，当我点击列表项、按钮或页面空白处时，我希望软键盘绝不会误弹出；若软键盘处于展开状态，点击非输入区域能立即平滑收起键盘并释放输入焦点。
4. 作为移动端用户，当我在输入框中长按或双击选中文本时，我希望弹出系统原生风格的编辑菜单（复制、剪切、粘贴、全选、撤销），并自动遵循系统语言与系统剪贴板权限提示，而不是简陋的自绘气泡。
5. 作为移动端用户，当我拖动文本选区手柄或长按移动光标时，我希望获得精准跟随光标位置的视觉放大反馈与系统标准触觉反馈，以便快速定位到单个汉字或标点。
6. 作为 iOS / Android / HarmonyOS 用户，当我在仅允许纵向滚动的页面中斜向滑动时，我希望水平轴严格锁死不会把整屏画面拖偏，纵向滑动则呈现符合当前操作系统习惯的惯性减速与越界橡皮筋回弹手感。
7. 作为移动端用户，当页面中存在嵌套滚动区域（例如纵向信息流中嵌有横向卡片轮播，或可折叠头部下方嵌有列表）时，我希望手势仲裁器按起始滑动主导方向自动锁定唯一赢家，且内层滑到顶/底后能无缝把剩余滑动位移移交给外层容器或下拉刷新。
8. 作为全面屏手机用户，当我从屏幕左边缘向右滑动时，我希望手势优先让渡给操作系统的边缘侧滑返回手势，不与应用内部横向滚动或列表项滑动冲突。
9. 作为移动端用户，当我按住某个按钮后手指开始拖拽滚动页面时，我希望手势仲裁器自动取消该按钮的按下高亮与点击触发，避免滚动结束后误触发点击动作。
10. 作为移动端用户，当我切换系统深色/浅色外观时，我希望应用画布、输入控件与当前已弹出的系统软键盘外观同步切换，不出现白底白字或黑底黑图标的视觉错位。

### 多行文本编辑引擎与万级虚拟化列表（ADR-0033）

11. 作为跨端文本编辑用户，当我在多行编辑器中输入包含复合 Emoji（如家庭 Emoji、带肤色修饰符表情、国旗）或组合音标的文本并按左右方向键或退格键时，我希望光标始终按完整扩展字素簇移动和删除，绝不出现乱码或半个 Emoji 残留。
12. 作为多语言用户，当我在同一段落中混排中文、英文与阿拉伯语/希伯来语（RTL）并拖动选区时，我希望光标坐标与选区高亮矩形严格对应视觉排版位置，不出现选区错位或跳动。
13. 作为长文或代码编辑用户，当我在包含数万字符的多行文本框中连续键入、复制大段内容或快速换行时，我希望编辑操作无明显卡顿，且不会因整段字符串重复分配造成掉帧。
14. 作为文档编辑用户，当我连续输入多个词组后按下撤销（`Cmd/Ctrl+Z` 或系统撤销）与重做（`Cmd/Ctrl+Shift+Z`）时，我希望按自然的编辑事务粒度回退和恢复内容，且中文输入法尚未上屏的预编辑拼音不会污染正式撤销历史。
15. 作为人机协同应用用户，当 AI Agent 通过 **Agent Kernel** 修改某个文档区域而我正在另一处键入时，我希望通过 **EditLease** 机制清晰仲裁编辑权，避免 AI 写入突然覆盖我的未提交输入或导致光标乱跳。
16. 作为处理海量数据的桌面与移动端用户，当我打开包含 100,000 条变高记录的日志流、聊天记录或下载队列并快速惯性滑动时，我希望列表只实例化可视窗口及缓冲区内的少量条目，在 120Hz 屏幕上保持丝滑无掉帧且内存占用稳定。
17. 作为聊天或任务流用户，当我正在浏览列表中间位置而顶部动态插入历史消息或新任务时，我希望列表通过滚动锚定自动补偿偏移，使我当前正在阅读的条目在屏幕上纹丝不动。
18. 作为在万级列表中勾选或展开局部条目的用户，当我上下大幅滚动后再滚回原条目时，我希望该条目的局部 UI 状态按稳定业务键正确保持，不会因为视图回收而串台到其他条目上。
19. 作为使用 VoiceOver、TalkBack 或桌面读屏器的视障用户，当我浏览包含 10,000 条目的虚拟化列表时，我希望读屏器响应迅速不卡死，且能顺畅翻页并自动滚屏加载下一批条目。
20. 作为通过 MCP 连接应用的 AI Agent，当我查询万级列表的 **Semantic Tree** 时，我希望获得总条目数、当前可视区间以及分页/定位语义 `Action`（如 `ScrollToIndex`），而不是一次性拉回十万节点导致上下文溢出。

### 旗舰吃狗粮复杂业务应用与一体化 `is dev` 六端 DX（ADR-0034）

21. 作为框架架构师与质量负责人，我希望所有六大原生平台晋升 `Verified` 时必须跑通同一个真实复杂的旗舰吃狗粮业务应用（涵盖多页面自适应导航、万级变高虚拟化列表、多行中英混排编辑、异步长任务流式进度、人机 **Approval** 审批流、亮暗主题与多语言复数切换、后台恢复与 MCP 实时挂载），彻底杜绝仅用玩具 Demo 掩盖真机问题。
22. 作为跨端业务开发者，我希望在切换任意目标平台前只需运行一条 `is doctor --target <platform>` 命令，就能一次性检查 Rust 目标工具链、Xcode/Android NDK/HarmonyOS SDK、本地签名配置与已连接真机状态，并得到可直接复制执行的修复建议。
23. 作为 iOS / Android / HarmonyOS 开发者，我希望只需运行一条 `is run --target <ios|android|harmonyos> [--device <id>]` 命令，就能自动完成零 `winit`/零 Web DOM 增量编译、本地未跟踪签名配置加载、原生产物打包、真机/模拟器安装拉起与实时日志流输出，无需手工拼装四五条平台命令。
24. 作为日常高频迭代 UI 的开发者，我希望使用 `is dev --target <platform>` 监听源码变更并自动增量重编重启；同时借助 **Agent Kernel** 的确定性 **Action Log** 与快照能力，重启后自动恢复我之前的页面路由、列表滚动位置与表单草稿，在不引入 JS/Web 热更新的前提下获得近似热重载的效率。
25. 作为调试人员，我希望在 `is dev` 运行期间自动暴露本地 Debug Mode 端点，能够直接用 `is attach` 或 MCP 检查 **Semantic Tree**、查看帧耗时并截取只读帧画面。
26. 作为发版与安全负责人，我希望 `is package --target <platform>` 与 `--release` 构建自动剥离全部开发态状态保活与调试钩子，强制通过零 WebView、零 Web DOM 与零 Debug 残留审计，且本地个人签名配置绝不被意外提交进 Git 仓库。

## Implementation Decisions

### 1. 移动端交互保真度与手势仲裁器（ADR-0032）

- **模块归属与单向依赖**：
  - 确定性 **Gesture Arena** 状态机与分平台 `ScrollPhysicsProfile` 落地于第 3 层引擎 crate（`ironside-engine`），完全无 I/O、无平台句柄依赖，输入仅为逻辑指针事件序列与单调时间戳 `now_ms`。
  - 文本焦点白名单判定与只读双向 `ImeSnapshot` 继续收口于引擎与应用控制器层（`ironside-engine` / `ironside-ui`），确保仅当焦点命中具备可编辑语义（`TextInput` / `TextArea`）的节点或其语义祖先时才暴露 `soft_keyboard_visible = true`。
  - 三端薄壳（iOS Swift / Android Kotlin / HarmonyOS ArkTS）负责：独立视图级输入响应者（iOS 独立透明穿透 `UIView` 承担 `UITextInput` 与 `textInputView`）、键盘外观随系统深浅色联动与刷新、预编辑与候选词上屏语义、以及平台原生上下文编辑菜单（`UIEditMenuInteraction` / `ActionMode` / 鸿蒙文本菜单）与触觉反馈桥接。
- **手势仲裁器协议契约**：
  - 每个指针序列由唯一 `PointerId` 追踪；命中路径上由内到外注册的识别器在 Arena 中处于 `Possible` → `Accepted` / `Rejected` 状态机。
  - 一旦某识别器跨越平台阈值（如拖拽超过 Touch Slop、长按达到阈值或双指间距变化超过缩放阈值）即获胜并广播取消其余竞争者（同步清除按压态）。
  - 嵌套滚动采用 `ScrollDeltaConsumption` 协议：内层返回已消费位移与剩余位移，剩余位移沿命中链向上移交给外层同轴容器或下拉刷新识别器；边缘安全带（默认 20pt）内的水平起始滑动向宿主报告让渡给系统侧滑返回。
  - 非可滚动轴（`Overflow::Clip` / `Overflow::Hidden`）在输入分发与物理累加两处同时锁死，杜绝跨轴泄漏。

### 2. 多行文本编辑引擎与万级虚拟化列表（ADR-0033）

- **文本编辑内核分层**：
  - 纯数据编辑模型 `TextEditorModel` 位于无渲染依赖层（`ironside-core` / `ironside-engine`），封装分段文本缓冲（短文本内联、长文档分段/Rope 避免 $O(n)$ 拷贝）、基于 UAX #29 的扩展字素簇边界导航、独立 `PreeditOverlay`（不写入正式文档与撤销栈）与合并窗口式 `UndoStack`（支持事务合并、上限裁剪与显式 Checkpoint）。
  - 视觉排版与坐标映射复用第 4 层排版引擎（`cosmic-text` 的 `LayoutRun` / UAX #9 BiDi 信息），对外提供双向接口：逻辑字节偏移 → 视觉光标/选区矩形集合（`caret_rect`、`selection_rects`），以及点击坐标 `(x, y)` → 最近字素簇逻辑偏移。
  - 高级文本组件（`TextInput` / `TextArea` / `RichTextEditor`）位于 `ironside-widget`，统一通过 **EditLease** 与 **Agent Kernel** 的文本编辑 `Action` 协作，防止人机并发写冲突。
- **虚拟化容器架构**：
  - `VirtualList` 与 `VirtualGrid` 落地于 `ironside-widget` 并由 `ironside-engine` 提供布局与视口锚定支持。
  - 索引数据结构：定高模式采用 $O(1)$ 乘法偏移；变高模式采用估算高度 + 实测高度的前缀和树（Fenwick Tree），支持 $O(\log N)$ 前缀查询、高度更新与二分查找首可见项。
  - 滚动锚定（Scroll Anchoring）：每帧布局前记录当前视口首个可见条目的稳定业务 `ItemKey` 及其相对视口顶部的像素偏移；数据变更重建后若该 `ItemKey` 仍存在，自动计算新位置差值并原子修正 `scroll_offset`。
  - 局部状态绑定：子项在 `LocalStateStore` 中的状态严格按 `(ContainerWidgetId, ItemKey)` 索引，离开超扫缓冲区后按 LRU 策略受控回收。
  - 语义树与无障碍窗口化：虚拟化容器在 **Semantic Tree** 暴露 `total_count`、`visible_start`、`visible_end` 与 `ScrollToIndex`/`ScrollBy` 语义 `Action`；实时无障碍同步仅输出可视区条目及前后边界哨兵节点。

### 3. 旗舰吃狗粮业务应用与一体化 `is dev` 六端 DX（ADR-0034）

- **旗舰吃狗粮应用契约**：
  - 建立单一跨端旗舰示例工作台，业务逻辑全部沉淀在无 UI 的 `KernelApp` 中，桌面三端、移动两端、HarmonyOS 与 Terminal TUI 共享同一套视图与状态逻辑。
  - 内置 7 项可自动化与人工双重验证的业务场景：响应式多栏/底部导航切换、10,000+ 变高虚拟化任务/日志列表（含实时过滤与顶部动态插值锚定）、多行中英/Emoji 文本备注编辑器（含 Undo/Redo 与 IME 预编辑）、异步后台流式进度任务、受控 **Approval** 审批流、运行时亮暗主题与 CLDR 多语言复数切换、以及本地 Debug Mode / MCP 挂载。
  - 更新平台能力矩阵晋升规范：任何原生平台标记或升级为 `Verified` 必须附带该旗舰吃狗粮应用的真实硬件/宿主端到端验收证据。
- **一体化 `is` CLI 编排层**：
  - 在 `crates/cli` 中新增模块化六端开发编排子系统（遵守 500 行单文件红线），统一暴露 `is doctor`、`is run`、`is dev`、`is package` 四个一级子命令。
  - 平台驱动采用 trait 抽象（`TargetToolchainAdapter`），分别封装桌面三端、iOS（Xcode/`xcodebuild`/`devicectl`）、Android（NDK/Gradle/`adb`）与 HarmonyOS（OHOS NDK/`hvigorw`/`hdc`）的探测、增量构建、签名配置读取、设备部署与日志流接管，保证编排逻辑可在无真机环境下通过 Mock 适配器完整单元测试。
  - **State-Preserving Dev Reload**：仅在开发态特征启用；文件监听触发最小增量重编前，通过本地 Debug Mode 通道或受控退出钩子导出当前 `AgentKernel` 的最新快照与关键视图状态（路由、滚动偏移、草稿文本）到临时会话文件，新进程启动后自动恢复现场；`--release` 构建编译期彻底剔除该逻辑，并由 `ironside-xtask` 零残留门禁强制校验。

## Testing Decisions

### 最高层级测试接缝（Testing Seams）

为避免测试与内部实现细节耦合，本规格在三个最高层级接缝上建立黑盒验证：

1. **交互与组件行为接缝（`Runtime` / `AppController` 无头输入回放接缝）**：
   - 直接向引擎/控制器注入带时间戳的指针序列、多指触控、IME 预编辑/上屏/选区命令、键盘快捷键与数据集合变更，通过公开查询接口断言最终状态（聚焦控件、软键盘可见性、手势胜出结果、滚动偏移、锚定后可视条目、文本内容、光标/选区几何、撤销栈状态与 **Semantic Tree** 窗口化输出）。
2. **旗舰吃狗粮端到端接缝（`KernelApp` + MCP / Debug Mode 协议接缝）**：
   - 在无头与真机/桌面宿主中加载旗舰吃狗粮应用，通过标准 `Action` 与 MCP `2026-07-28` 协议验证 10,000+ 列表分页定位、多行文本 **EditLease** 协同、**Approval** 拦截与放行、主题/语言切换与帧渲染稳定性。
3. **跨端 CLI 编排接缝（`is` CLI + `TargetToolchainAdapter` 抽象接缝）**：
   - 通过可注入的 Mock 工具链适配器在全平台 CI 上测试 `is doctor` 诊断报告、`is run` 命令编排与签名隔离检查、`is dev` 变更防抖与 **Action Log** 状态保活恢复、以及 `is package` 零 Web DOM / 零 Debug 残留守卫。

### 好测试的标准与覆盖模块

- **好测试原则**：只验证外部可观测行为（给定输入事件/命令 → 产出正确状态、几何、语义树或构建计划），不锁死内部私有字段或中间缓存布局。
- **重点测试模块**：
  - `ironside-engine`：手势仲裁竞争矩阵（点击 vs 拖拽、长按 vs 滚动、同轴嵌套滚动余量移交、正交方向锁死、边缘侧滑让渡）、三端 `ScrollPhysicsProfile` 减速与橡皮筋回弹确定性回放、轴向锁死回归测试。
  - `ironside-core` / `ironside-engine` / `ironside-widget`：`TextEditorModel` 字素簇（ZWJ Emoji/组合音标）与 BiDi 混排编辑测试、IME 预编辑隔离与撤销栈合并测试、`VirtualList`/`VirtualGrid` 100,000 条变高前缀和精度、顶部插入滚动锚定稳定性、以及窗口化 **Semantic Tree** / 无障碍输出测试。
  - `ironside-ui` / `platform-shells`：三端软键盘焦点白名单、预编辑与候选词上屏、原生编辑菜单动作回流与宿主 ABI 静态/编译器类型检查。
  - `ironside-cli` / `ironside-xtask`：`is doctor`/`run`/`dev`/`package` 编排单测、状态保活快照往返恢复测试、Release 零开发钩子与零 Web DOM 双守卫测试。
- **既有测试先例**：延续仓库现有的 `mobile_input_gaps`、`scene_culling`、`retained_component_state`、`runtime/ime/tests`、`devtools_e2e` 与 `xtask/release/tests` 风格，全部在标准 `cargo test --workspace --locked` 下可确定性离线运行。

## Out of Scope

- 不包含底层独立渲染线程、持久化 GPU 管线缓存、纯 CPU **Software Renderer** 与帧间脏矩形差分（已由 `.scratch/next-gen-native-six-platform-architecture/spec.md` 覆盖，对应 ADR-0029）。
- 不包含声明式跨语言 ABI 代码生成迁移与 `uniffi`/`ohos-rs` 改造（已由上述 Spec 覆盖，对应 ADR-0030）。
- 不包含 Android / HarmonyOS 底层图形表面初始化与系统字体发现流水线（已由上述 Spec 覆盖，对应 ADR-0028），以及硬件零拷贝媒体与桌面自动更新（ADR-0031）。
- 不支持任何形式的生产 Web 浏览器端、WebView 渲染或基于 JS/Lua/Rhai 的动态脚本热更新运行时（严守 ADR-0024 / ADR-0026 红线）。
- 不实现类 Microsoft Word 的复杂富文本文档排版（如表格嵌套、图文环绕、页眉页脚与打印分页）；本规格的文本编辑聚焦于生产力应用级多行纯文本/代码/基础样式编辑。

## Further Notes

- 与 `.scratch/next-gen-native-six-platform-architecture/spec.md`（ADR-0028–0031）合并来看，Ironside 针对纯原生六端的全部下一代演进需求（ADR-0028 至 ADR-0034）现已 100% 完成规格覆盖，彼此职责正交、无重复工单。
- 实施时严格遵循五层 16-crate 单向依赖、第 4 层零横向依赖、所有手写 Rust 源文件 `<= 500` 行与全工作区跨平台 Clippy 零警告红线。
- 推荐执行顺序：先落地本 Spec 中的移动端交互保真 + 手势仲裁 + 多行文本 + 虚拟化列表（可立即在已连接的物理 iPhone 17 Pro 上实机验收），再推进旗舰吃狗粮应用与 `is dev` 工具链，并与 `next-gen-native-six-platform-architecture` 的渲染线程与跨端上机工单协同合拢。
