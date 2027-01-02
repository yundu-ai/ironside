# Spec: 六端原生能力、字形排版与高刷动效、测试与视觉门禁、高可读 DX 与全球化合规

Status: ready-for-agent

关联决策：ADR-0035、ADR-0036、ADR-0037、ADR-0038、ADR-0039、ADR-0040（与 `.scratch/next-gen-native-six-platform-architecture/spec.md` 覆盖的 ADR-0028–0031 及 `.scratch/native-interaction-rich-widgets-and-dev-dx/spec.md` 覆盖的 ADR-0032–0034 互补正交，共同完成纯原生六端 ADR-0028 至 ADR-0040 全部能力闭环）。术语遵循 `GLOSSARY.md`。

## Problem Statement

在补齐底层渲染线程、软件回退、声明式 ABI、Android/HarmonyOS 上机流水线（ADR-0028–0031）以及手势仲裁、多行文本缓冲、变高虚拟列表与 `is dev` 基础链路（ADR-0032–0034）之后，对照全球头部跨端开源框架（Flutter、React Native、Zed GPUI / `gpui-kit`、Slint、Iced、Dioxus、Linebender Parley/Vello/Masonry、Avalonia、Compose Multiplatform、Tauri v2），Ironside 在走向“六端商用级体验、高口碑开发者生态与全球化合规”的道路上仍有六块关键能力空白：

1. **移动端与鸿蒙缺失核心 OS 能力矩阵与 `Native View Island`**：目前桌面三端已具备文件框、通知、剪贴板、系统偏好与原生视图混排，但 iOS / Android / HarmonyOS 几乎仍是“裸画布”，缺少统一的安全凭据存储、动态权限状态机、生物识别、推送/本地通知、系统分享与文件/相册选择、深链接/通用链接、多模态剪贴板、设备网络电量热节流观测，以及移动端原生视图双向混排通道。
2. **排版几何协议信息过窄与动画步进写死 60Hz**：现有 **TextMeasurer** 仅返回整体 `Size`，迫使 `TextInput`/`CodeEditor` 硬编码 `CHAR_ADVANCE_RATIO = 0.6` 做等宽命中估算，比例字体、中英混排与 Emoji 下光标点击明显错位；彩色 Emoji 缺少独立的 `RGBA8` 图集通道；同时 `transition.rs` 硬编码 `FRAME_STEP = 16ms`，未能自适应 90/120/144/240Hz 动态刷新率与可中断速度继承弹簧物理，亦缺少对 `prefers-reduced-motion` 的全局自动响应。
3. **缺少面向框架与业务开发者的一等无头测试、跨后端视觉黄金矩阵与性能预算门禁**：业务开发者测试页面仍需手工拼接 `Runtime` 与虚拟输入；缺少基于 **SemanticKey** 的统一 `TestHarness`、覆盖 Metal/DX12/Vulkan/Software/Terminal 的多主题/DPI/RTL 视觉黄金矩阵、随机 UI 树与并发内核属性模糊测试，以及与 CI 挂钩的量化性能与包体预算红线。
4. **声明式 API 样板偏重、缺少亚秒热重载、组件陈列馆与 1.0 SemVer 承诺**：`hello-world.rs` 需 50 行且满屏 `Style::empty()` 噪音、尚未直接弹出窗口；高频调优界面仍依赖完整重编译重启，缺少即时设计令牌热载与桌面开发态亚秒级组件代码热补丁；缺少官方交互式组件陈列馆（`ironside-gallery`）、`is new` 六端脚手架以及分档 API 稳定度分级。
5. **缺少一码自适应手机/平板/桌面的多形态导航、企业级重组件与多窗口/矢量打印**：窄屏手机直接渲染桌面横排导航易溢出；缺少多选数据组件、`DockLayout` 可拖拽停靠工作台、可插拔 `SyntaxHighlighter`、AI 原生增量 `StreamingMarkdownView`、桌面多窗口撕离与协同以及基于 `RenderScene` 的矢量 PDF / 原生打印出口。
6. **缺少全链路 RTL 逻辑镜像布局、动态字号/高对比度响应、ICU4X 本地化格式化与自动化无障碍审计**：`Style`/Taffy 以物理 `left`/`right` 为主无法自动镜像阿拉伯语/希伯来语界面；系统 `200%` 动态字号与 Windows `forced-colors` 尚未全局联动；缺少货币/数字/日期/相对时间本地化格式化协议；移动端无障碍仍按全量 JSON 快照推送且缺少 WCAG 2.2 AA 离线合规审计门禁。

## Solution

在严格守卫纯原生六端零 WebView / 零浏览器 DOM（ADR-0024 / ADR-0026）、16-crate 五层单向依赖、第 4 层零横向依赖以及单文件 `<= 500` 行红线的前提下，交付六大能力支柱：

1. **六端统一 OS 系统能力与移动/鸿蒙 `Native View Island`（ADR-0035）**：
   - 在 `ironside-core` 定义 8 大系统能力纯数据协议、**Capability** 权限标识与确定性内存 Mock（`MemoryOsCapabilities`），全部高敏操作天然融合 **Agent Kernel** 的 Default-Deny **Capability**、**Approval** 与 **Action Log**；桌面三端由 `ironside-platform` 零子进程落地，移动与鸿蒙三端依托 ADR-0030 声明式单一真源绑定打通；
   - 将 **Native View Island** 推广至 iOS / Android / HarmonyOS，提供 **Overlay Host Mode**（含弹窗遮挡与安全区同步契约）与 **Texture-Backed Mode**（复用 ADR-0031 零拷贝外部纹理），并强制执行焦点/IME/**EditLease** 切换与后台生命周期回收不变量。
2. **字形级排版几何、彩色 Emoji 图集与自适应高刷物理动画（ADR-0036）**：
   - 在第 2/3 层升级 `TextLayoutProvider` + 不可变共享 `ShapedParagraph` 协议（含行盒、`hit_test_point`、`caret_rect`、`selection_rects`、`move_vertically` 与 UAX #9 BiDi/富文本多 `TextSpan` 混排），彻底清除 `CHAR_ADVANCE_RATIO = 0.6` 硬编码；在 GPU 与 Software 后端落地 `R8` + `RGBA8` 双通道字形图集支持彩色 Emoji 与低 DPI 1/4px 子像素缓存；
   - 移除 `FRAME_STEP = 16ms` 硬编码，建立基于真实单调纳秒时间戳 `now_ns` 的自适应刷新率动画调度器、速度继承解析弹簧、低开销合成层动画与全局 `prefers-reduced-motion` 自动降级。
3. **无头 UI 端到端测试、跨后端视觉黄金矩阵与性能预算门禁（ADR-0037）**：
   - 提供一等无头 `TestHarness`（按 **SemanticKey**/角色/标签定位、驱动虚拟时钟/IME/剪贴板/OS Mock，并支持交互轨迹录制回放）；
   - 构建跨 Metal/DX12/Vulkan/Software/Terminal 的标准控件视觉黄金矩阵（Exact Match + SSIM/ΔE 双层容差 + 三联 Diff 热力图）；为布局差分、文本/IME、Gesture Arena 与并发内核引入随机属性模糊测试；确立 6 项量化性能与包体预算并接入 CI。
4. **高可读双轨声明式 API、亚秒级热重载、组件陈列馆与 1.0 SemVer（ADR-0038）**：
   - 提供零宏流畅链式 `Styled`/`Interactive` Builder 与紧凑 `ui!` 宏双轨写法，消除 `Style::empty()` 噪音，以 **`<= 25` 行直接弹窗运行的 `hello-world.rs`** 作为可读性黄金标尺；
   - 落地生产零残留的两级开发态热重载：Level 1（50ms 主题令牌/i18n/资产即时热载 + ADR-0034 `Action Log` 状态保活重启）与 Level 2（桌面开发态 `dylib` 组件函数跳表 `< 500ms` 热补丁，类型布局变化自动安全退回 Level 1）；
   - 交付官方交互式组件陈列馆 `ironside-gallery`、`is new` 六端模板脚手架与三档 1.0 SemVer 稳定度契约。
5. **自适应多形态导航、企业级重组件与多窗口/矢量打印（ADR-0039）**：
   - 引入四档 `ViewportClass`（Compact / Medium / Expanded / Large）与 `InputModality`（Touch / Pointer / Keyboard）环境感知，提供 `AdaptiveScaffold` 与 `AdaptiveSheet` 实现手机/平板/桌面自动适配；
   - 补齐企业级重组件：统一多选 `SelectionModel` 与固定列双轴虚拟化表格/树、可拖拽重排与序列化持久化的 `DockLayout` 分栏停靠工作台、可插拔 `SyntaxHighlighter` trait（零核心重依赖支持外部 `tree-sitter`/`syntect`）、AI 原生增量 `StreamingMarkdownView`；
   - 完善桌面多窗口角色（`Main`/`Document`/`UtilityPanel`/`ModalChild`/`Popup`）协同与面板撕离，并基于统一 `RenderScene` 提供可选矢量 PDF 导出与原生打印接缝（`ironside-render-pdf`）。
6. **全六端 RTL 逻辑镜像布局、动态字号/无障碍合规与 ICU4X 本地化格式（ADR-0040）**：
   - 在 `Style` 与 Taffy 同步层落地逻辑方向原语（`start`/`end`、`LayoutDirection`），联动方向性图标翻转与键盘/手势镜像；
   - 打通六端 `AccessibilityPreferences`（`0.8×–2.0×` 动态字号、高对比度/`forced-colors`、减弱透明、`screen_reader_active` 门控）；提供零依赖核心 `LocaleFormatter` 协议与可选语种裁剪版纯 Rust **ICU4X** 扩展；
   - 将移动端无障碍升级为增量 `A11yTreePatch`、透传 `SemanticKey` 至各端原生 ID、支持 `LiveRegion` 语音播报，并在 `TreeDoctor` 与 `TestHarness` 中内置 WCAG 2.2 AA 自动化合规审计。

## User Stories

### 六端统一 OS 能力与移动/鸿蒙 `Native View Island`（ADR-0035）

1. 作为跨端业务开发者，我希望调用同一套 Rust 接口即可在 Windows / macOS / Linux / iOS / Android / HarmonyOS 上读写系统安全凭据（Keychain / Keystore / HUKS / DPAPI / Secret Service）、请求动态权限、触发 FaceID/指纹生物识别、弹出系统文件/相册选择与系统分享、接收深链接与本地通知，无需在六端重复编写平台分支。
2. 作为安全与合规负责人，我希望所有高敏 OS 能力调用（读取凭据、请求敏感权限、访问剪贴板图像、系统分享）默认受 **Capability**（Default-Deny）约束，AI Agent 发起高风险系统调用时自动触发 **Approval** 审批并留痕于 **Action Log**。
3. 作为移动端开发者，我希望通过 **Native View Island** 在 Ironside 界面中嵌入平台原生地图、相机取景或合规视图；当 Ironside 弹出模态对话框或 **Approval** 审批弹窗时，原生视图自动按契约避让或走外部硬件纹理合成，绝不穿透遮挡弹窗；点击岛内/岛外时焦点与 **EditLease** 自动干净切换。

### 字形级排版几何、彩色 Emoji 与自适应高刷物理动画（ADR-0036）

4. 作为使用比例字体、中英混排和 Emoji 的用户，当我在 `TextInput`、`CodeEditor` 或 `SelectableText` 中点击任意字符边缘或拖拽选区、按上下方向键跨行移动时，我希望光标落点与选区高亮严格贴合真实字形位置（误差 `<= 1.0 lp`），绝不出现等宽估算错位。
5. 作为桌面与移动端用户，当界面中包含彩色 Emoji（如表情、国旗、肤色组合）与多样式混排富文本时，我希望彩色 Emoji 呈现原本色彩而非单色灰度块，且低 DPI 桌面屏文字边缘清晰锐利。
6. 作为 120Hz ProMotion 手机或 144Hz/240Hz 桌面高刷屏用户，我希望所有悬停过渡、抽屉弹出、布局重排与弹簧物理动画按真实显示器刷新率丝滑采样，手势中途打断动画时无缝继承当前速度无跳变，静止时彻底零帧空转。
7. 作为开启系统“减弱动态效果”的用户，我希望应用自动将位移动画与弹簧震荡降级为极短淡入淡出或零时长切换，不引发视觉眩晕。

### 无头 UI 端到端测试、视觉黄金回归与性能预算门禁（ADR-0037）

8. 作为应用与控件开发者，我希望使用统一的 `TestHarness` 在无头模式下按 **SemanticKey** 或无障碍角色查找节点、模拟点击/输入/中文 IME 组合/拖拽/快捷键、推进虚拟时钟并同时断言 **Agent Kernel** 状态、布局几何与渲染像素，不再手工拼装底层引擎结构。
9. 作为框架维护者，我希望每次 PR 改动渲染器、样式或控件后，跨 Metal / DX12 / Vulkan / Software / Terminal 的视觉黄金回归（涵盖亮暗主题、1×/2× DPI、LTR/RTL、中文与 Emoji）能自动拦截像素级回归并生成对比热力图。
10. 作为架构与性能负责人，我希望随机化 UI 树、随机文本/IME、随机手势与并发 **Agent Kernel** 属性测试能提前挖出 panic、NaN 布局与状态不一致缺陷，且 6 项核心性能与静态库体积指标受量化预算门禁守卫。

### 高可读声明式 API、亚秒热重载、组件陈列馆与 1.0 SemVer（ADR-0038）

11. 作为首次接触 Ironside 的 Rust 开发者，我希望用不到 25 行干净易读的链式代码（无需满屏 `Style::empty()` 和繁琐 `.clone()`）运行 `cargo run --example hello-world` 直接弹出一个支持亮暗主题的可交互原生窗口。
12. 作为高频打磨界面的工程师，我希望修改主题令牌、文案或图标资产后 50ms 内界面无重启实时更新；在桌面开发态使用 `is dev --hotpatch` 修改组件布局或样式代码后，`< 500ms` 内原位刷新视图且保留当前页面与 **Agent Kernel** 状态，类型不兼容时自动安全回退至状态保活重启，且 `--release` 产物彻底零残留。
13. 作为评估或选用 Ironside 的团队负责人，我希望通过 `is new my-app --template six-platform` 一键生成规范工程，打开官方 `ironside-gallery` 交互式体验全部控件在亮暗/RTL/大字模式下的真实表现，并清晰查阅哪些 crate 属于首批 1.0 SemVer 稳定承诺范围。

### 自适应多形态导航、企业级重组件与多窗口/矢量打印（ADR-0039）

14. 作为一码六端业务开发者，我希望使用 `AdaptiveScaffold` 与 `AdaptiveSheet` 声明一次导航与弹窗，就能在手机（底部导航栏 + 堆栈 + 底部抽屉 + 44pt 触控热区）、平板（侧边导航轨 + 两栏主从）和桌面（完整侧边栏 + 模态/锚定弹层）自动呈现符合平台习惯的形态。
15. 作为构建桌面生产力与协作软件的开发者，我希望开箱即用支持 Shift/Cmd 多选与固定列双轴虚拟化的 `DataTable`/`TreeView`、可拖拽重排与布局序列化的 `DockLayout` 工作台、可外接 `tree-sitter`/`syntect` 的 `SyntaxHighlighter` 接缝，以及能流畅流式渲染 AI 回复并内嵌 **Approval** 交互卡片的 `StreamingMarkdownView`。
16. 作为商业桌面应用用户，我希望把工作台里的面板拖出成为独立操作系统窗口（跨窗共享实时状态与主题），并能将当前报表或文档清晰导出为可检索矢量 PDF 或直接调用系统原生打印对话框打印。

### 全六端 RTL 逻辑镜像布局、动态字号/无障碍合规与 ICU4X 本地化格式（ADR-0040）

17. 作为阿拉伯语或希伯来语等 RTL 语言用户，当我切换语言后，我希望整套界面的内边距、对齐、横向排列、方向性箭头图标、左右方向键和边缘侧滑返回手势全部自动水平镜像，而代码行号与媒体进度条等物理方向元素保持原向。
18. 作为视力障碍或开启系统大字模式（`200%`）与高对比度（Windows `forced-colors`）的用户，我希望界面字号与控件高度自适应撑开零文字截断、焦点外框清晰醒目、毛玻璃在减弱透明模式下自动降为高对比实色底，且 Toast/错误提示/审批通知能经系统读屏器主动语音播报。
19. 作为面向海外发行的商业开发者，我希望用统一的 `LocaleFormatter`（可选启用裁剪版纯 Rust ICU4X）按地区准确格式化金额、千分位、百分比与相对时间，并在 CI 中由离线无障碍审计器自动检查 WCAG 2.2 AA 对比度、无标签图标按钮、触控热区尺寸与模态焦点陷阱。

## Implementation Decisions

### 1. 六端统一 OS 能力与移动/鸿蒙 `Native View Island`（ADR-0035）

- **协议与治理分层**：
  - 在 `ironside-core` 新增无平台依赖的 `os_capabilities` 纯协议子模块（各单文件 `<= 500` 行），定义 8 大能力请求/响应 DTO、明确错误码（`Denied`/`Restricted`/`PermanentlyDenied`/`Cancelled`/`Unavailable`/`Unsupported`）、`Capability` 命名空间常量与 `OsCapabilityHost` trait，同时提供全确定性 `MemoryOsCapabilities` 内存实现。
  - 在 `ironside-kernel` 扩展策略校验钩子，使任何经由 **Action** 调用的 OS 能力均受 Default-Deny `Capability` 评估、高敏触发 **Approval** 并写入 **Action Log**。
- **平台实现边界**：
  - 桌面三端在 `ironside-platform` 按平台特性门控提供零子进程原生实现（Keychain / DPAPI / Secret Service D-Bus、WinRT / XDG Portal / AppKit 等）。
  - iOS / Android / HarmonyOS 三端仅通过 ADR-0030 声明式单一真源绑定层暴露，严禁向 `ironside_jni.c` / `ironside_napi.c` 追加新的手工 C 胶水。
- **移动端 `Native View Island`**：
  - 复用 `ironside-core` 的 `NativeIslandSpec` / `NativeIslandEvent` 协议并补充 `CompositionMode::{OverlayHost, TextureBacked}` 与 `OcclusionRect` 遮挡通知；
  - iOS（容器 `UIView`）、Android（`FrameLayout`/`SurfaceControl`）与 HarmonyOS（ArkUI `Stack`+`NodeContainer`）优先交付 `OverlayHost` 模式并实现浮层开启时的遮挡避让契约，同时对接 ADR-0031 外部硬件纹理通道支撑 `TextureBacked` 模式；焦点进入/离开岛区严格同步释放/恢复 **EditLease** 与软键盘。

### 2. 字形级排版几何、彩色 Emoji 与自适应高刷动画（ADR-0036）

- **排版协议升级**：
  - 在 `ironside-core::text` 新增 `ParagraphSpec`、`InlineBox`、`LineMetrics`、`Affinity`、`TextHitResult`、`ShapedParagraph` trait 与 `TextLayoutProvider` trait，保留既有 `TextMeasurer` 兼容委托；
  - `ironside-render-gpu` 基于 `cosmic-text` + `SharedFontRegistry`（含 iOS `apple_raster` 与 ADR-0028 Android/OHOS 字体发现）实现 `ShapedParagraph`，按段落缓存避免逐字重排；`ironside-render-terminal` 提供确定性字素簇等宽实现；预留后续无缝评估/接入 Linebender `parley`/`fontique` 的纯 trait 隔离层；
  - `TextInput`、`CodeEditor`、`SelectableText`、`MarkdownView` 与 `ImeCollector` 全部迁移至 `ShapedParagraph`，彻底删除 `CHAR_ADVANCE_RATIO`。
- **双格式字形图集与高刷物理引擎**：
  - `crates/render-gpu/src/text/atlas.rs` 与 `crates/render-software` 物理拆分 `R8Unorm` 灰度遮罩图集与 `Rgba8UnormSrgb` 彩色 Emoji 图集，着色器新增彩色字形直采分支；在 `< 2.0×` DPI 下启用 1/4px 水平子像素量化缓存。
  - `crates/engine/src/runtime/transition.rs` 移除 `FRAME_STEP = 16ms`，升级为接收单调纳秒时钟 `now_ns: u64` 的 `AnimationEngine`：支持解析弹簧（保留中断初速度）、贝塞尔曲线、关键帧、交错序列、跳过重排的合成层属性动画与 `prefers-reduced-motion` 全局自动降级，静止时 `next_deadline_ms()` 返回 `None`。

### 3. 无头测试框架、跨后端视觉黄金矩阵与性能预算（ADR-0037）

- **无头测试工具箱**：
  - 在第 5 层或独立测试工具 crate（`ironside-testing`，仅作 `dev-dependencies` 使用，零生产依赖渗透）封装 `TestHarness`，串联 `Runtime`、`LayoutTree`、`SceneBuilder`、可选 `AgentKernel`、虚拟时钟、虚拟 IME、`MemoryClipboard` 与 `MemoryOsCapabilities`。
  - 提供语义定位 API（`by_key` / `by_role` / `by_label`）、输入模拟 API、轨迹录制/回放 JSON 格式与像素帧缓冲导出。
- **视觉黄金与模糊/性能门禁**：
  - 统一跨后端像素对比器：软件与终端后端 Exact Match；跨 GPU 驱动（Metal / DX12 / Vulkan / lavapipe）结合 ΔE 通道容差 + 差异像素占比 + SSIM，并内嵌测试专用开源字体消除宿主机字体漂移；失败自动输出 `expected` / `actual` / `diff_heatmap` 三联图。
  - 基于确定性种子为布局差分、文本编辑/IME、Gesture Arena 与并发 `AgentKernel` 建立属性模糊测试套件。
  - 补齐 6 项性能与体积基准（万级变高列表 CPU `<= 4.0ms`、单 `Signal` 局部重算 `<= 50µs`、静态 5 秒 `0` 帧提交、冷启动/GPU 采样脚本、arm64 静态库体积追踪）并接入 `xtask` / CI。

### 4. 高可读 API、两级热重载、陈列馆与 SemVer 分档（ADR-0038）

- **声明式人体工学**：
  - 在 `ironside-widget` 新增 `Styled` / `Interactive` 流畅链式 trait 与轻量布局函数（`col()`、`row()`、`stack()`、`text()`、`button()`、`spacer()`），默认直连 `ThemeTokens`；升级 `ui!` 宏支持紧凑内联简写与精准 spanned 报错；优化响应式句柄 `Copy` 或轻捕获人体工学以削减 `.clone()` 样板。
  - 重构 `crates/ui/examples/hello-world.rs` 为 `<= 25` 行可弹窗交互应用。
- **两级热重载与工具链**：
  - Level 1：在 `crates/ui` / `crates/cli` 开发态支持监听主题令牌 JSON/TOML、i18n 词条与图标资产并在 `<= 50ms` 内通过响应式 `Signal` 原位刷新；代码改动复用 ADR-0034 的 `Action Log` 状态保活重启。
  - Level 2（仅桌面开发态 `--features hot-reload`，默认关闭）：采用薄视图 `cdylib` + `HotPatchTable` 函数指针跳表与类型布局指纹校验，`< 500ms` 原位热替换 `Component::build` 并保留 `LocalStateStore`/`Scope`/`AgentKernel`；检测布局指纹变化时自动安全退回 Level 1；`xtask` 强制校验 Release 产物零 `hot-reload` 符号残留。
  - 在 `crates/cli` 新增 `is new <name> --template <minimal|desktop-agent|six-platform>`；新建官方 `ironside-gallery` 示例/应用覆盖全部标准控件与状态检视；在工作区文档与 crate 根注释中确立 Tier 1 / Tier 2 / Tier 3 三档 1.0 SemVer 稳定度分级。

### 5. 自适应多形态、企业重组件与多窗口/矢量打印（ADR-0039）

- **自适应环境与高层导航**：
  - 在 `ironside-core` / `ironside-engine` 维护 `ViewportClass`（`<600` / `600..840` / `840..1280` / `>=1280 lp`）与 `InputModality`（`Touch`/`Pointer`/`Keyboard`）只读环境信号，`Touch` 模态下强制交互热区 `>= 44×44 lp`。
  - 在 `ironside-widget` 落地 `AdaptiveScaffold`（BottomBar / NavigationRail / Sidebar 自动切换）与 `AdaptiveSheet`（Dialog/Popover ↔ 可拖拽 BottomSheet）。
- **企业重组件与多窗口/打印**：
  - 统一 `SelectionModel`（单选/Shift区间/Cmd离散/全选/拖拽重排）接入 `VirtualList`、`DataTable`（含固定列与双轴虚拟化）与 `TreeView`。
  - 在 `ironside-widget` 实现可序列化树形 `DockLayout`（嵌套分割 + TabGroup 拖拽停靠 + 面板折叠最大化 + 完整语义 **Action**）；定义轻量 `SyntaxHighlighter` trait 接缝（零重默认实现，可选扩展对接 `tree-sitter`/`syntect`）；实现增量解析、支持内联 `Component` 插槽（如 **Approval** 卡片）的 `StreamingMarkdownView`。
  - 在 `crates/ui` / `crates/platform` 完善 `WindowRole` 多窗口协调、共享 `AgentKernel` 订阅与面板撕离成独立原生窗口（Wayland 显式声明降级策略）；新增可选第 4 层 `ironside-render-pdf` 消费分页 `RenderScene` 输出可检索矢量 PDF 并桥接各端原生打印。

### 6. 全六端 RTL 逻辑镜像、动态字号、ICU4X 与无障碍合规（ADR-0040）

- **RTL 逻辑方向与偏好联动**：
  - 在 `ironside-core::style` 与 `ironside-engine::layout` 新增逻辑方向属性（`padding_start/end`、`margin_start/end`、`inset_start/end`、`border_start/end`、`TextAlign::{Start, End}`、`LayoutDirection::{Ltr, Rtl, Inherit}`），Taffy 同步自动解析镜像；方向性图标支持 `mirror_in_rtl`，键盘方向与手势自动镜像。
  - 扩展六端统一的 `AccessibilityPreferences`（`font_scale` `0.8×–2.0×`、`high_contrast`、`forced_colors`、`reduced_motion`、`reduced_transparency`、`screen_reader_active`），由六端原生零子进程 API 实时注入驱动全局主题与排版重排。
- **ICU4X 与增量无障碍合规**：
  - 在 `ironside-core::i18n` 定义零重依赖 `LocaleFormatter` trait 及内置轻量默认实现；提供可选按语种裁剪的纯 Rust **ICU4X** 扩展特性/crate。
  - 移动端与鸿蒙无障碍升级为按脏节点推送的增量 `A11yTreePatch`（受 `screen_reader_active` 门控）；全六端将 **SemanticKey** 透传至原生无障碍/测试 ID；支持 `LiveRegion::{Polite, Assertive}` 语音播报；在 `TreeDoctor` 与 `TestHarness` 中内置 WCAG 2.2 AA 离线合规审计（对比度、无标签可聚焦控件、Touch 最小热区、模态焦点陷阱）。

## Testing Decisions

### 最高层级测试接缝（Testing Seams）

1. **无头 UI 语义交互与排版接缝（`TestHarness` + `ShapedParagraph` + `AnimationEngine`）**：
   - 给定多语种/比例字体/Emoji 文本与动态刷新率时钟，通过黑盒输入事件断言光标点击误差 `<= 1.0 lp`、BiDi 选区矩形精确性、速度继承弹簧轨迹、`prefers-reduced-motion` 降级与零空转 deadline。
2. **跨端系统能力与治理接缝（`AgentKernel` + `MemoryOsCapabilities` + `NativeIsland` 协议）**：
   - 通过标准 **Action** 验证 8 大 OS 能力的 Default-Deny **Capability** 拒绝、高敏 **Approval** 挂起与放行、**Action Log** 审计完整度，以及移动 **Native View Island** 弹窗遮挡避让与焦点/**EditLease** 切换状态机。
3. **跨后端视觉、合规与性能接缝（Visual Golden Suite + WCAG Auditor + Criterion/Size Gate）**：
   - 对标准控件、`ironside-gallery` 核心页面、矢量 PDF 导出与 RTL/`2.0×` 大字模式运行跨后端黄金比对、随机属性测试、WCAG 2.2 AA 合规检查与 6 项量化性能/包体预算校验。
4. **开发态 DX 与零残留审计接缝（`is new` / `is dev --hotpatch` / `xtask` 扫描）**：
   - 验证脚手架模板可编通、Level 1/Level 2 热重载状态保持与 ABI 变更安全回退，以及 Release 构建零 `hot-reload` / 零 Debug / 零 Web DOM 残留。

### 好测试的标准与覆盖模块

- **好测试原则**：围绕外部可观测语义契约、几何不变量、像素容差与性能预算断言，不耦合私有数据结构布局；全量核心测试在标准 `cargo test --workspace --locked` 与无头 CI 环境下可 100% 确定性运行。
- **重点覆盖模块**：
  - `ironside-core`：`TextLayoutProvider` / `ShapedParagraph` 契约、`os_capabilities` DTO 与 `MemoryOsCapabilities`、`Style` 逻辑方向解析、`ViewportClass`、`LocaleFormatter`、`AccessibilityPreferences`。
  - `ironside-engine`：`AnimationEngine` 动态刷新率与速度继承弹簧、Taffy RTL 逻辑方向映射、多窗口焦点与 `InputModality` 状态同步。
  - `ironside-render-gpu` & `ironside-render-software` & `ironside-render-terminal`：`ShapedParagraph` 命中/选区精度、双格式 `R8`/`RGBA8` 彩色 Emoji 图集、子像素量化与跨后端视觉黄金矩阵。
  - `ironside-widget` & `ironside-widget-macros`：链式 Builder 与 `ui!` 宏、无 `CHAR_ADVANCE_RATIO` 断言、`AdaptiveScaffold`/`AdaptiveSheet`、多选 `SelectionModel`、`DockLayout`、`StreamingMarkdownView`、`SyntaxHighlighter`、`RTL` 与 `2.0×` 动态字号防裁切测试。
  - `ironside-testing` / `ironside-devtools` / `ironside-cli` / `ironside-xtask`：`TestHarness`、属性模糊测试、WCAG 2.2 AA 审计器、Level 1/Level 2 热重载、`is new` 脚手架、`ironside-gallery` 冒烟与 Release 零残留扫描。

## Out of Scope

- 不重复覆盖已在 `.scratch/next-gen-native-six-platform-architecture/spec.md` 中拆解的底层渲染线程、GPU `PipelineCache`、纯 CPU `SoftwareRenderer` 初始搭建、`uniffi`/`ohos-rs` ABI 基础设施、零拷贝硬件视频管线、桌面安全自动更新与 Android/HarmonyOS 基础真机流水线（ADR-0028–0031）。
- 不重复覆盖已在 `.scratch/native-interaction-rich-widgets-and-dev-dx/spec.md` 中拆解的 Gesture Arena、移动端原生编辑菜单、多行 `TextEditorModel` 基础缓冲/字素/Undo、变高 `VirtualList` 初始实现、旗舰吃狗粮应用与 `is doctor`/`is run`/`is dev` 基础状态保活重启（ADR-0032–0034）。
- 不支持任何形式的生产环境 Web 浏览器端渲染、WebView 核心控件或基于 JS/Lua/Rhai 的运行期脚本热更新（严守 ADR-0024 / ADR-0026 宪法红线）。
- 本阶段不建设独立专属非 Rust UI 语言（如 `.slint`/QML）编译器或跨语言 C++/Python 完整外部 SDK（保留在 ADR-0038 远景与 ADR-0026 编译期前端规划中，待 Rust 1.0 API 冻结后再立项）。

## Further Notes

- 与仓库已有两份 Spec 合并后，Ironside 从 **ADR-0028 至 ADR-0040** 共 13 项下一代跨端核心决策已全部拥有对应的规格文档与原子工单，彼此职责清晰、零重叠。
- 全部工单拆解存放在 `.scratch/cross-platform-parity-and-ecosystem-excellence/issues/01-*.md` 至 `18-*.md`，严格遵守五层单向依赖、第 4 层零横向依赖、单文件 `<= 500` 行与跨平台 Clippy 零警告红线。
- 当前无阻塞的前沿起跑线共 4 条（可独立并行启动）：**Ticket 01（字形级排版几何协议与清除等宽估算）**、**Ticket 03（自适应高刷物理动画与减弱动效降级）**、**Ticket 07（8 大 OS 能力协议、治理融合与桌面安全闭环）** 与 **Ticket 11（逻辑方向 `start`/`end` 与全链路 RTL 自动镜像）**。
