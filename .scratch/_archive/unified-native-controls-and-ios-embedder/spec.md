# Spec: 统一跨端 `.native()` 原生控件规范、工业级模块化 iOS Platform Embedder 与滚动裁剪修复

Status: ready-for-agent

关联决策：ADR-0041（延续 ADR-0011、ADR-0024、ADR-0026、ADR-0030、ADR-0035）。术语遵循 `GLOSSARY.md`（含 **Native Atom**、**Native Control Binding**、**Native View Island**、**Platform Embedder**）。

## Problem Statement

在物理 **iPhone 17 Pro** 上验证旗舰触感应用与多端表单输入时，暴露了三类直接制约 Ironside 成为工业级跨端框架的根本短板：

1. **缺乏桌面与移动统一的原生控件绑定规范**：业务开发者无法通过统一的声明式规范将 `TextInput`、`NumberInput`、`TextArea`、`DatePicker`、`Select`、`Switch` 显式映射为各操作系统的真实原生控件（如 iOS `UITextField`/`UIDatePicker`/`UISwitch`、macOS `NSTextField`/`NSDatePicker`/`NSSwitch`），导致高 OS 耦合表单交互不得不完全依赖自绘模拟，难以获得系统原生键盘类型、密码自动填充、放大镜、系统粘贴提示与 HIG 一致手感。
2. **iOS `Platform Embedder` 过于粗糙且能力单薄**：当前 iOS 宿主将全部职责堆砌在单个千行视图控制器中，缺少工业级模块化分层，且缺失键盘弹出动画曲线逐帧同步、全套键盘类型（数字/密码/邮箱/URL）、iOS **Native View Island** 宿主、Dynamic Type 动态字号缩放、Reduce Motion 减弱动效监听、低内存警告资源回收与动态状态栏样式控制。
3. **真机实测暴露的局部滚动裁剪与自适应布局缺陷**：在物理 iPhone 17 Pro 实测截图中，滚动内容区（`overflow-y: auto`）在向上滚动时会冲入顶部灵动岛安全区且底部溢出的新增卡片穿透绘制在底部 TabBar 之后；同时 Coverflow 侧边露出的卡片在窄宽度下将文字纵向挤压折行、列表行未撑满父宽导致标题与时长紧贴、以及窄屏横向分类胶囊将英文词拆行。

## Solution

围绕纯原生零 WebView 宪法与 **Native Control Binding** 双轨理念，交付三项治本升级：

1. **统一跨端 6 类 `.native()` 原生控件规范与双端真机落地（ADR-0041）**：
   - 在核心协议层定义桌面端与移动端统一的 6 类标准原生控件契约（`TextInput`、`NumberInput`、`TextArea`、`DatePicker`、`Select`、`Switch`），默认保持 **GPU Renderer** 自绘，业务代码显式链式调用 `.native()` 时经由 **Native View Island** 挂载为真实系统原生控件；
   - 由 Rust Taffy 统一计算布局并同步几何/圆角/裁剪，由 Rust `Signal` / **Agent Kernel** 保持唯一状态真源（带修订号回环去重，确保 AI Agent 修改同样实时刷新原生控件），并在自绘浮层覆盖时自动触发遮挡保护；
   - 本阶段在物理 **iOS（UIKit）** 与 **macOS（AppKit）** 完整落地全部 6 类真原生控件并实机验证，Windows 与 Linux 对齐同一协议并通过交叉编译与无头测试。
2. **6+1 模块化工业级 iOS `Platform Embedder` 重构（ADR-0041）**：
   - 彻底拆分单体 iOS 视图控制器为 6 个职责单一、高内聚的专业模块（`MetalHostView`、`KeyboardInsetAnimator`、`PlatformViewHost`、`TextInputBridge`、`AccessibilityBridge`、`SystemCapabilities`）+ 轻量级协调器；
   - 全部新增控制面交互（6 类原生控件同步、键盘类型与曲线参数、Dynamic Type、Reduce Motion、内存警告、状态栏样式）严格经由 Rust 单一真源声明式代码生成绑定（ADR-0030），杜绝手工 C-FFI 膨胀。
3. **修复引擎滚动容器裁剪与旗舰应用真机布局细节**：
   - 确保标记 `overflow-y: auto` / `overflow: clip` 的容器在渲染阶段严格压入几何裁剪矩形，阻止滚动内容穿透顶部安全区或底部 TabBar，并将触摸滚动精确路由至命中滚动容器而非误推全局视口；
   - 修复 Coverflow 侧边卡片防挤压宽度锁定、集合列表行全宽两端对齐与窄屏分类胶囊防单词拆行。

## User Stories

### 显式 `.native()` 跨端原生控件规范（桌面 + 移动）

1. 作为跨端业务开发者，我希望在编写表单时只需给 `TextInput`、`NumberInput`、`TextArea`、`DatePicker`、`Select` 或 `Switch` 加上 `.native()` 即可自动挂载为对应操作系统的真实原生控件，去掉 `.native()` 则自动走 GPU 自绘，无需修改任何业务逻辑或手写平台代码。
2. 作为 iOS 用户，当我点击一个 `.native()` 的 `TextInput`（如邮箱或密码框）时，我希望系统直接唤起真正的 `UITextField` 及其对应的 `.emailAddress` / 密码安全输入键盘、原生放大镜、地球键、语音听写、系统粘贴提示与密码自动填充，体验与系统自带 App 无差别。
3. 作为 iOS 用户，当我点击 `.native()` 的 `NumberInput` 时，我希望自动弹出原生数字/小数键盘（`.decimalPad` / `.numberPad`），且输入的数值遵循统一的 `min`、`max`、`step` 与小数位约束。
4. 作为 iOS / macOS 用户，当我交互 `.native()` 的 `DatePicker`、`Select` 或 `Switch` 时，我希望分别看到并操作真实的 `UIDatePicker`/`NSDatePicker`、`UIButton+UIMenu`/`NSPopUpButton` 与 `UISwitch`/`NSSwitch`，外观严格遵循当地 OS HIG 并同步应用品牌主色与深浅色主题。
5. 作为人机协同用户，当 AI Agent 通过 MCP 或后台 **Action** 修改了某个 `.native()` 控件对应的业务状态时，我希望屏幕上的原生 `UITextField` 或 `UISwitch` 立即同步显示新值，同时我在原生输入框打字时绝不因回环同步导致光标乱跳或吞字。
6. 作为桌面与移动端用户，当应用弹出自绘模态对话框、下拉菜单或 **Approval** 审批横幅覆盖到某个 `.native()` 原生控件上方时，我希望底层原生控件自动触发遮挡保护（隐藏或快照占位），绝不出现原生控件穿透盖住弹窗的视觉穿帮。
7. 作为桌面三端开发者，我希望 Windows 与 Linux 共享完全一致的 6 类原生控件协议与构建验证，不会因为先在 macOS 与 iOS 实机落地而导致跨平台 API 分裂或交叉编译失败。

### 工业级 6+1 模块化 iOS `Platform Embedder`

8. 作为框架维护者，我希望 iOS **Platform Embedder** 按职责清晰拆分为 `MetalHostView`、`KeyboardInsetAnimator`、`PlatformViewHost`、`TextInputBridge`、`AccessibilityBridge`、`SystemCapabilities` 与薄协调器，每个模块高内聚、可独立阅读与演进，彻底告别千行上帝类。
9. 作为 iOS 用户，当软键盘弹起或收起时，我希望页面避让动画严格跟随 iOS 系统键盘的真实动画曲线与时长逐帧平滑推进，而不是生硬瞬移跳动。
10. 作为使用自绘（非 `.native()`）文本输入框的 iOS 用户，我希望 `TextInputBridge` 同样支持按控件声明切换标准/数字/邮箱/URL/密码键盘类型与 Return 键标签，并完整保留中文候选词上屏、地球键外观与原生编辑菜单。
11. 作为视力偏好大字体的 iOS 用户，当我在系统设置调整辅助功能字号（Dynamic Type）时，我希望 **Platform Embedder** 实时将系统字号缩放倍率同步到引擎，使文本清晰缩放不截断。
12. 作为晕动症或省电偏好用户，当我在系统开启“减弱动态效果（Reduce Motion）”时，我希望 **Platform Embedder** 实时通知引擎自动收敛/简化大幅弹簧位移动画，尊重系统无障碍偏好。
13. 作为长时间使用应用的 iOS 用户，当系统发出低内存警告（`didReceiveMemoryWarning`）时，我希望 `MetalHostView` 通知引擎主动释放可重建的字形图集与离屏缓存，避免被系统后台强杀。
14. 作为使用亮色与暗色页面切换的 iOS 用户，我希望状态栏文字与图标颜色（浅色/深色）随当前页面顶部背景动态同步，始终保持高对比度清晰可读。
15. 作为跨语言 ABI 维护者，我希望本次重构新增的全部控制面接口全部通过 Rust 单一真源自动生成 Swift 绑定，零新增手工 C-FFI 胶水函数，并由 CI 强制校验零漂移。

### 真机滚动裁剪与旗舰应用视觉质量修复

16. 作为 iPhone 17 Pro 用户，当我在首页点击 `+` 展开 `New session` 卡片并上下滚动页面时，我希望内容严格在顶部灵动岛安全区下方与底部 TabBar 上方之间裁剪滚动，既不冲进灵动岛也不穿透绘制到 TabBar 后面。
17. 作为 iPhone 17 Pro 用户，当我在 `My shelf` 查看 Coverflow 卡片轮播时，我希望左右露出边缘的相邻卡片保持完整排版宽度被视口自然裁切，绝不把卡片内部文字纵向挤压拆成单字母折行。
18. 作为 iPhone 17 Pro 用户，我希望 `In this collection` 列表行的标题与右侧时长自然两端对齐，且 `New session` 中的分类胶囊在窄屏上完整排版不把英文单词拆行。

## Implementation Decisions

### 1. 统一 6 类原生控件规范与显式 `.native()` 双轨契约

- **协议层设计（第 2 层 `ironside-core`）**：
  - 定义跨平台统一的原生控件种类与强类型属性描述符（覆盖 `TextInput`、`NumberInput`、`TextArea`、`DatePicker`、`Select`、`Switch` 六类，含键盘类型枚举、回车键类型枚举、日期呈现模式、数值范围步进与主题主色）；
  - 定义双向事件回流载荷（文本变更、提交、数值变更、日期选择、选项切换、开关切换、聚焦/失焦）及单调修订号（`sync_revision`）用于宿主回环去重（Echo Suppression）。
- **控件层 API（第 4 层 `ironside-widget`）**：
  - 现有标准控件（`TextInput`、`NumberInput`、`DatePicker`、`Select`、`Switch` 等）统一暴露显式 `.native()` 链式开关（默认 `false` 走 GPU 自绘）；
  - 当开启 `.native()` 时，布局仍由 Taffy 正常参与测量，构建阶段生成带稳定 `IslandId` 的 **Native View Island** 描述并接入上层浮层遮挡检测；当任意活跃浮层与该 `IslandId` 包围盒相交时，自动下发遮挡状态。
- **平台宿主映射（第 4/5 层 `ironside-platform`、`ironside-ui`、`platform-shells/ios`）**：
  - **macOS**：扩展现有 AppKit 原生岛宿主，完整支持 6 类真实 AppKit 控件（`NSTextField`/`NSSecureTextField`、`NSTextField+NSStepper`、`NSTextView`、`NSDatePicker`、`NSPopUpButton`、`NSSwitch`）及其 Delegate 事件回流；
  - **iOS**：由新拆分的 `PlatformViewHost` 模块承载 6 类真实 UIKit 控件（`UITextField`、`UITextField(.decimalPad/.numberPad)`、`UITextView`、`UIDatePicker`、`UIButton+UIMenu`、`UISwitch`），同步逻辑坐标、圆角裁剪、深浅色与遮挡隐藏；
  - **Windows / Linux**：对齐同一 6 类协议契约与平台适配接口，保持条件编译与交叉 Clippy 零警告、无头单测全绿。

### 2. 工业级 6+1 模块化 iOS `Platform Embedder` 与声明式控制面

- **模块边界**：
  - 彻底拆分原单体视图控制器为 6 个专业模块 + 1 个薄协调器，每模块职责单一且受行数约束；
  - `KeyboardInsetAnimator` 通过读取系统键盘通知的起止帧、持续时间与缓动曲线，利用 `CADisplayLink` 在动画窗口内逐帧插值上报平滑高度，替代一次性瞬移；
  - `SystemCapabilities` 监听系统 `UIContentSizeCategory.didChangeNotification`（Dynamic Type 倍率）、`UIAccessibility.reduceMotionStatusDidChangeNotification`（Reduce Motion 开关）、`UIApplication.didReceiveMemoryWarningNotification`（通知引擎清理可重建缓存）与界面风格/状态栏外观联动；
  - 全部新增控制面命令与事件通过 Rust 单一真源 ABI 清单扩展并由 `xtask bindgen` 自动生成 Swift 绑定，严禁在 C 头文件中继续手工堆砌控制面函数。

### 3. 滚动容器严格裁剪与真机布局修正

- **引擎与渲染裁剪不变量**：
  - 任何声明 `overflow-y: auto` / `overflow-x: auto` / `overflow: clip` 的容器在场景构建阶段必须压入精确视口裁剪边界，确保子元素绝不绘制到容器包围盒之外（根治穿透 TabBar 与冲进顶部安全区问题）；
  - 移动端触摸滚动优先命中光标下方最内层可滚动容器并消费其局部滚动偏移，仅当所有内层容器均不可滚动或触达边界时才允许外层处理橡皮筋越界，禁止将局部滚动误施加到根级安全区偏移上。
- **旗舰应用视图修正**：
  - Coverflow 侧边卡片锁定最小宽度与不可收缩，交由父级 `overflow: clip` 自然裁切边缘；
  - 集合列表行设为父宽 100% 两端对齐；
  - 分类选择胶囊采用紧凑内边距与自动折行行容器，确保英文单词不被拆断。

## Testing Decisions

### 最高层级测试接缝（Testing Seams）

1. **控件规范与双向同步无头接缝（`Runtime` + `MockNativeViewHost`）**：
   - 在无头环境下构建开启 `.native()` 与未开启 `.native()` 的 6 类标准控件，验证：未开启时输出纯 GPU 绘制指令、开启时向 `MockNativeViewHost` 同步精确挂载/几何/属性命令；注入模拟原生控件用户输入事件后断言 Rust `Signal` 与 **Agent Kernel** 同步更新；再从 Rust / Agent 侧修改值并验证修订号去重不引发回环抖动；弹出浮层时验证遮挡隐藏命令触发。
2. **滚动裁剪与安全区不变量接缝（`Runtime` + `SceneBuilder` + `AppController`）**：
   - 构造带顶部 Safe Area + `flex_grow: 1, min_height: 0, overflow_y: auto` 主滚动区 + 底部固定 TabBar 的布局，注入纵向触控滚动并断言：`RenderScene` 中主滚动区子项严格包裹在裁剪区间内、顶部安全区与底部 TabBar 坐标纹丝不动且不被覆盖。
3. **声明式 ABI 零漂移与 iOS Embedder 编译器接缝（`xtask bindgen --check` + 真实 iPhoneOS SDK `swiftc` + macOS AppKit 单测）**：
   - 验证 Rust 单一真源控制面变更与生成 Swift 绑定零漂移；验证拆解后的 6+1 iOS Embedder 全部模块通过真实 `iphoneos` SDK 编译与物理 iPhone 17 Pro 编签安装；验证 macOS AppKit 6 类原生控件创建/更新/销毁单测通过，以及 Linux/Windows 交叉 Clippy 全绿。

### 好测试的标准与既有先例

- **好测试原则**：只测试外部契约行为（挂载命令、事件回流、遮挡切换、裁剪边界、ABI 零漂移与编译通过），不绑死内部私有视图结构。
- **既有测试先例**：延续仓库现有的 `native_view_island`、`native_island_overlay_hide`、`scene_builder`、`mobile_safe_area_and_ffi` 与 `xtask/bindgen/tests`。

## Out of Scope

- 不在本阶段做 Android（Kotlin/JNI）与 HarmonyOS（ArkTS/N-API）的原生控件宿主实机实现（保持协议统一预留，按用户要求暂缓）。
- 不引入任何 WebView、HTML/CSS/DOM 运行时或第三方跨平台封装层（严守 ADR-0024 / ADR-0026 红线）。
- 不使用 Rust `objc2-ui-kit` 重写 iOS Embedder（按 ADR-0041 保持模块化 Swift 作为框架黑盒底座）。

## Further Notes

- 实施完成后，建议在旗舰吃狗粮应用 **Daypulse** 的 `New session` 表单中直接使用 `.native()` 版的 `TextInput`、`NumberInput`、`DatePicker`、`Select` 与 `Switch`，直接在物理 iPhone 17 Pro 与 macOS 上做真机双端实测验收。
- 实施全过程严格遵守 16-crate 五层单向依赖、第 4 层零横向依赖、所有 Rust 生产源文件 `<= 500` 行与 iOS Embedder 单文件 `<= 350` 行红线。
