# Spec: 纯原生六端生产边界、零 Web DOM 门禁、桌面原生服务与移动/鸿蒙真机闭环

Status: ready-for-agent

关联决策：ADR-0024、ADR-0025、ADR-0026、ADR-0027（修订 ADR-0011、ADR-0013、ADR-0016、ADR-0018、ADR-0023）。术语遵循 `GLOSSARY.md` 与 ADR-0026（增补 **Native Atom**）。

## Problem Statement

Ironside 已通过 ADR-0024 至 ADR-0027 正式确立纯原生六大目标平台（桌面 **Windows / macOS / Linux** + 移动与全场景 **Android / iOS / HarmonyOS**，并保留无头 **Agent Kernel** 与 **Terminal Renderer**）的战略宪法，明确不支持 Web 浏览器端生产交付，严禁生产构建残留任何浏览器 DOM 或 WebView 主渲染依赖。然而当前仓库在跨端落地上仍存在五类直接阻碍六端进入商用生产水位的问题：

1. **浏览器宿主代码与依赖尚未与生产构建彻底隔离**：历史遗留的浏览器宿主、窗口控制桩与 `web-sys` / `wasm-bindgen` / `js-sys` 依赖仍暴露在默认架构模块面上，缺少类似 `ironside-debug` 零残留门禁的自动化校验，无法在打包发布阶段硬性证明六大原生平台上线产物零 Web DOM、零 WebView 残留；术语表与能力矩阵也尚未对齐新边界。
2. **桌面三端操作系统原生集成存在主线程崩溃隐患、子进程违规与平台断层**：异步文件对话框通过后台线程直接调用同步对话框接口，在 macOS 上违反 AppKit 主线程红线存在崩溃与死锁风险；桌面通知三端全靠启动外部命令行子进程（在 macOS App Sandbox 下失效、Windows 启动缓慢且无点击回调）；系统视觉与无障碍偏好探测在 macOS 上反复拉起子进程、在 Windows 上返回静态默认值、在 Linux 上未接入 XDG Desktop Portal；Linux 缺失系统托盘与原生菜单；桌面剪贴板仅支持纯文本，外部拖放缺少 URL/文本双向能力；**Native View Island** 仅局限于单一文本输入框轮询，缺少自定义原生视图与事件驱动同步。
3. **移动与鸿蒙三端离线检查已漏放 ABI 签名漂移，且缺少生产级双向 IME 同步**：现有离线检查脚本仅做静态符号名匹配而未调用目标编译器，已导致 iOS 原生壳调用通用应用注册入口的参数数量与 Rust C-FFI 声明发生漂移；Android 与 HarmonyOS 壳仍写死演示 Todo 工厂；iOS 的 `UITextInput` 光标与选区矩形硬编码为固定占位值，Android 的 `InputConnection` 缺失光标上下文读取，导致主流中文输入法候选框定位、联想词与选区编辑失效；三端尚未建立可验证的真机与模拟器运行验收链路。
4. **原生 GPU 跨驱动 CI 覆盖不全且国际化复数规则残缺**：CI 仅在 Linux 软件 Vulkan 驱动上执行 GPU 像素测试，macOS（Metal）与 Windows（DX12）原生 Runner 未运行 GPU 渲染器集成测试，存在驱动级回归盲区；核心国际化模块仅支持英文三档复数，阿拉伯语、俄语、波兰语等多复数形态语言翻译错误。
5. **应用打包工具链仍停留在目录清单模板阶段**：桌面三端仅生成基础元数据文件与提示步骤，缺少图标转换、代码签名/公证挂接与真实可分发安装包；移动与鸿蒙三端缺少面向真机与模拟器的一键产物构建与验收闭环。

## Solution

围绕纯原生六端宪法，交付一套覆盖「边界隔离与门禁 → 桌面 OS 服务原生化 → 移动/鸿蒙 ABI 单源与真机/模拟器闭环 → 原生驱动 CI、CLDR 国际化与真实可分发打包」的完整生产闭环：

1. **生产零 Web DOM / 零 WebView 硬隔离与发布门禁**：将所有浏览器调试宿主与 DOM 绑定收口至默认关闭的显式开发调试特性；在发布与打包 CLI 及 CI 中加入强制审计门禁，验证六大原生平台生产依赖树与打包产物彻底零 `web-sys` / `wasm-bindgen` / `js-sys` / `WebHost` / WebView 依赖及零前端运行期静态文件；同步更新术语表（增补 **Native Atom**、修订 **Platform Host**）、能力矩阵与架构文档。
2. **桌面三端 OS 原生服务去子进程化与能力补齐**：将桌面异步文件对话框迁移至主线程安全异步调用；三端通知全面替换为原生操作系统 API（支持沙盒合规与点击回调）；系统视觉/无障碍偏好改接三端原生接口与动态变化订阅；补齐 Linux 托盘与原生菜单、多模态 **Clipboard**（图片/HTML/文件列表）、三端 URL/文本拖放与拖出源，以及 **Native View Island** 的自定义原生原子视图与事件驱动委托回调。
3. **移动与鸿蒙三端 ABI 单源校验、双向 IME 协议与真机/模拟器验收闭环**：统一 Rust `extern "C"`、C 头文件与三端原生壳的通用业务注册入口签名，接入真实目标编译器校验替代纯正则脚本；扩展 **AppController** 与 C-FFI 双向 **IME** 状态查询接口（真实 `caret_rect`、`selection_rects` 与光标上下文文本），让 iOS、Android、HarmonyOS 壳完整承接中文输入法定位与联想；落地 iOS（120Hz ProMotion + Metal sRGB + `XCFramework` + Xcode 真机/模拟器运行）与 Android（NDK + Gradle + 模拟器运行）端到端验收闭环。
4. **跨驱动 GPU CI、CLDR 国际化与真实可分发打包流水线**：在 macOS Metal 与 Windows DX12 CI Runner 强制运行 **GPU Renderer** 测试并建立像素黄金基线；将核心国际化升级为完整 Unicode CLDR 6 档复数分类；升级打包工具链产出六大原生平台真实可分发产物（macOS `.app`/`.dmg`、Windows `.msi`/安装器、Linux `.AppImage`/`.deb`、iOS `XCFramework`、Android `AAR`/`APK`、HarmonyOS `HAR`/`HAP`）。

## User Stories

### 六端纯原生边界与零 Web DOM 门禁

1. 作为 Ironside 架构维护者，我希望默认特性下编译任何桌面、移动或鸿蒙生产目标时依赖树中彻底不包含 `web-sys`、`wasm-bindgen`、`js-sys`、`WebHost` 或任何 WebView 绑定，以便保证生产产物 100% 为纯原生渲染程序。
2. 作为发布工程师，我希望在执行打包与发布门禁检查时自动扫描六大原生平台生产依赖图与输出安装包目录，以便一旦出现浏览器 DOM 依赖或前端运行期胶水文件立即阻断构建。
3. 作为框架开发者，我希望在显式开启专用开发调试特性时仍可借助浏览器端 WASM 辅助离线调试或查看 **Inspector** 诊断，同时确保该特性默认关闭且无法被误编入生产发行包，以便兼顾本地调试效率与上线红线。
4. 作为插件与无头服务开发者，我希望无头 `wasm32-wasip2` 沙盒插件运行时与无头 **Agent Kernel** 测试链路继续独立可用且零浏览器 DOM 依赖，以便安全隔离第三方插件。
5. 作为外部技术评估者与贡献者，我希望术语表、能力矩阵与架构文档明确定义 **Native Atom** 与六大原生平台边界并清晰标注不支持生产 Web 浏览器端，以便获得单一可信的技术真相源。

### 桌面三端 OS 原生服务与系统集成

6. 作为 macOS 桌面应用用户，当我在窗口中点击“打开文件”或“保存文件”按钮触发异步文件对话框时，我希望原生面板在主线程以 Sheet 或窗口模态平滑弹出且不阻塞画面渲染、不触发 AppKit 线程异常崩溃，以便安全可靠地读写本地文件。
7. 作为 Windows 与 Linux 桌面应用用户，当我调用异步文件或目录选择对话框时，我希望原生系统选择器立即响应且界面持续保持可交互重绘，以便获得与其他原生应用一致的文件操作体验。
8. 作为上架 macOS App Sandbox 的应用开发者，当我发送系统桌面通知时，我希望通知直接通过系统原生通知框架投递而非拉起外部脚本子进程，并能接收用户点击通知的激活回调，以便顺利通过商店审核并响应用户操作。
9. 作为 Windows 与 Linux 桌面应用开发者，我希望发送桌面通知直接调用 WinRT 原生 Toast 或 Linux D-Bus 通知服务而非启动命令行子进程，以便消除冷启动延迟、避免安全软件告警并支持点击事件回流。
10. 作为关注无障碍与视觉一致性的桌面用户，当我在 macOS、Windows 或 Linux 系统中实时切换深色模式、高对比度或减弱动态效果时，我希望运行中的应用通过原生系统 API 收到即时通知并自动同步视觉与动画策略，而无需重启应用或依赖环境变量。
11. 作为 Linux 桌面用户，我希望 Ironside 应用在 Linux 环境下同样拥有原生系统托盘图标与菜单交互能力，以便与 macOS 和 Windows 获得对等的常驻后台控制体验。
12. 作为桌面生产力应用用户，我希望通过 **Clipboard** 复制与粘贴图片、富文本 HTML 以及文件列表（不仅限纯文本），以便在 Ironside 应用与浏览器、聊天软件和系统文件管理器之间自由流转内容。
13. 作为桌面应用用户，我希望不仅能把本地文件拖入 Ironside 窗口，也能从浏览器直接拖入 URL 与选中文本，并支持从 Ironside 应用向外拖出文件或文本至其他原生程序，以便完成端到端的桌面跨应用工作流。
14. 作为需要嵌入平台原生控件的桌面应用开发者，我希望 **Native View Island** 支持在桌面三端挂载受控的自定义原生原子视图，且 macOS 原生输入框通过系统事件委托而非每帧轮询回传文本和焦点变化，以便实现低延迟、高扩展性的原生混合渲染。
15. 作为在 Linux Wayland 环境下运行的应用开发者，我希望在不支持外部子窗口嵌套的会话下获得结构化、显式的降级回馈而非静默失败或崩溃，以便业务层平稳切换至自绘回退控件。

### 移动与鸿蒙三端 ABI 单源、双向 IME 与真机/模拟器闭环

16. 作为维护跨语言桥接的框架工程师，我希望 Rust `extern "C"` 导出函数、C 桥接头文件以及 iOS/Android/HarmonyOS 三端壳的调用签名受编译期强校验保护，以便任何参数数量或类型漂移在 CI 阶段立刻编译报错而非被正则脚本漏放。
17. 作为接入 Ironside 移动端与鸿蒙的业务开发者，我希望 iOS、Android、HarmonyOS 三端宿主启动时统一优先加载应用注册的通用业务工厂，仅在未注册时回退演示应用，以便零改壳代码挂载真实业务 **KernelApp** 与根 **Component**。
18. 作为 iOS 端中文输入法用户，当我在输入框中拼写拼音、长按移动光标或划选文本时，我希望系统输入法候选栏、放大镜与选择手柄精准锚定在当前真实 **Computed Geometry** 光标与选区位置，而非固定飘在屏幕左上角。
19. 作为 Android 端使用 Gboard、搜狗或系统键盘的中文用户，当我在输入框中连续输入、滑行纠错或删除选区时，我希望输入法能通过 `InputConnection` 实时读取光标前后上下文与当前选中文本，以便正常触发词组联想与精准文本替换。
20. 作为 HarmonyOS 端用户，当我在 **AppController** 托管界面中拉起软键盘输入中文或应用切后台恢复时，我希望输入法收到真实光标锚点并在 `XComponent` 表面重建后恢复画面与输入状态，以便获得稳定的鸿蒙原生体验。
21. 作为 iOS 120Hz ProMotion 设备（如 iPhone 17 Pro）用户，我希望滑动列表与播放过渡动画时应用稳定以 120Hz Metal 线性 sRGB 管线渲染且自动适配灵动岛与底部四向安全区，静态界面时暂停空转帧回调以节省电量，切后台及锁屏恢复零崩溃。
22. 作为 iOS 与 Android 应用开发者，我希望通过一键构建脚本产出零 `winit`、零 Web DOM 依赖的原生静态库/`XCFramework` 与 `AAR`/`APK`，并能在 iOS 模拟器/真机与 Android 模拟器上直接安装运行验证首帧渲染、触控命中、软键盘避让、IME 输入、无障碍遍历与后台恢复，以便推动移动平台实证晋升为 `Verified`。
23. 作为移动端屏幕阅读器（VoiceOver / TalkBack）用户，我希望在真机或模拟器上开启无障碍后可以顺畅遍历 **Semantic Tree** 投影节点并触发点击与输入操作，且操作经由 **Agent Kernel** 留下完整审计记录。

### 原生驱动 CI、国际化与真实可分发打包

24. 作为图形渲染工程师，我希望 CI 在 macOS（Metal）与 Windows（DX12）原生 Runner 上自动执行 **GPU Renderer** 像素测试并与既有基线对齐，以便第一时间捕获平台图形驱动特有的色彩、圆角裁剪、模糊或图集回归。
25. 作为面向全球用户的多语言应用开发者，我希望核心国际化库严格按照 Unicode CLDR 6 档复数规则（`Zero`/`One`/`Two`/`Few`/`Many`/`Other`）按语言标签解析复数模板，以便阿拉伯语、俄语、波兰语、法语、中文和英语都能正确显示数量文案。
26. 作为应用发布者，我希望通过统一打包 CLI 直接产出带应用图标、URL Scheme 注册与代码签名/公证挂接的 macOS `.app`/`.dmg`、Windows `.msi`（含开始菜单快捷方式与卸载注册）以及 Linux `.AppImage`/`.deb` 可分发安装包，而不仅是一份待手工执行的步骤说明文本。
27. 作为跨端工程管理者，我希望在每项能力真正跑通目标平台编译器、真机/模拟器运行验收与零 Web DOM 发布门禁后再更新根目录能力矩阵的状态档位，以便团队与外部用户始终看到真实可复现的跨平台成熟度。

## Implementation Decisions

### 1. 生产零 Web DOM 隔离与发布审计门禁（落实 ADR-0024 / ADR-0026）

- **调试特性显式收口**：在 `ironside-platform` 与 `ironside-ui` 中新增默认关闭的显式调试隔离特性（例如 `wasm-debug-host`），将既有浏览器 `<canvas>` 宿主、浏览器剪贴板/拖放适配器与浏览器窗口控制桩以及 `web-sys` / `wasm-bindgen` / `wasm-bindgen-futures` / `js-sys` 条件依赖全部移入该特性门控之下；默认特性与全部六大原生平台特性组合均彻底剥离这些依赖与符号。
- **扩展 `ironside-xtask` 零残留门禁**：在既有 `ironside-debug` 零残留校验旁新增「生产零 Web DOM / 零 WebView 审计门禁」，对六大原生平台生产构建执行两项硬校验：
  1. 依赖图审计：通过 Cargo 依赖树断言默认特性与移动/鸿蒙最小特性中不存在 `web-sys`、`wasm-bindgen`、`wasm-bindgen-futures`、`js-sys`、`wry`、`webkit2gtk`、`webview2-com` 等浏览器或 WebView 依赖；
  2. 打包产物审计：扫描输出应用包与安装包目录，拒绝包含运行期 `.html`、`.css`、`.js`、`.wasm` 浏览器承载文件。
- **无头 WASI 保持解耦**：`wasm32-wasip2` 的 Tier A 无头 crate 测试与 `ironside-plugins` 的 Wasmtime 沙盒继续作为纯无头零 DOM 能力保留，在 CI 作业命名与文档中与浏览器调试明确区分。
- **文档与术语单源对齐**：同步更新根目录 `GLOSSARY.md`（增补 **Native Atom** 定义、修订 **Platform Host** 移除生产浏览器表述）、`FEATURE_MATRIX.md`、架构规则文档及中英文 README，确保全仓口径与 ADR-0024 / ADR-0026 严格一致。

### 2. 桌面三端 OS 原生服务去子进程化与主线程合规（落实 ADR-0027 决策 1 & 3）

- **主线程安全异步文件对话框**：重构 `ironside-platform` 桌面服务模块的异步打开/保存/选目录接口，移除在后台操作系统线程中调用同步对话框的做法；改用主线程安全异步原生调度路径（经由异步对话框协议配合平台主队列/父窗口模态绑定与结果通道回传），确保 macOS AppKit 主线程不违规且不阻塞 **WinitHost** 渲染循环。
- **零子进程原生桌面通知**：替换 `ironside-platform` 通知子模块的外部命令行子进程实现，改为各桌面端原生接口封装并扩展通知点击激活事件回调契约：
  - macOS：原生 `UNUserNotificationCenter` 绑定（无 App Bundle 身份或无头测试环境下返回显式结构化错误或可测降级）；
  - Windows：原生 WinRT Toast 通知接口绑定（支持应用 AUMID 与点击激活事件）；
  - Linux：纯 Rust D-Bus 客户端直连 `org.freedesktop.Notifications`（无会话总线时返回显式错误）。
- **原生系统视觉与无障碍偏好探测及监听**：重构偏好探测模块，彻底移除 macOS 命令行子进程与 Windows/Linux 静态占位实现：
  - macOS：直接查询 AppKit / `NSWorkspace` 原生属性，并在桌面宿主接入外观与辅助显示偏好变更监听；
  - Windows：查询 `SPI_GETHIGHCONTRAST`、`SPI_GETCLIENTAREAANIMATION` 与系统主题设置，并在窗口消息循环监听 `WM_SETTINGCHANGE` 实时同步；
  - Linux：经由 D-Bus 接入 FreeDesktop XDG Desktop Portal 设置接口并订阅变更信号。
- **Linux 托盘/菜单对等与多模态剪贴板/拖放**：
  - 解除 `ironside-platform` 对托盘与原生菜单仅限 macOS/Windows 的条件编译限制，为 Linux 补齐 StatusNotifierItem / 原生菜单接入并统一事件派发至主事件循环；
  - 扩展 `ironside-core` 的 **Clipboard** 协议与桌面实现，在保留既有纯文本接口向后兼容的前提下，新增可选图片（RGBA8/PNG）、HTML 与文件列表读写接口；
  - 扩展桌面 **Platform Host** 拖放支持，补齐外部 URL 与文本拖入解析及应用向外发起拖放源的受控平台抽象。
- **`Native View Island` 扩展与委托驱动**：在 `NativeViewHost` 协议上落实三端受控自定义原生原子视图挂载（`create_custom_view`），将 macOS 原生文本框的状态同步从帧级轮询升级为事件驱动委托回调；保留 Wayland 下显式结构化降级契约与模态覆盖层自动隐藏不变量。

### 3. 移动与鸿蒙三端 ABI 单源校验、双向 IME 协议与真机/模拟器闭环（落实 ADR-0025 / ADR-0027 决策 2）

- **通用业务工厂 ABI 统一**：明确区分零参默认注册入口与命名注册入口（同时保持向后兼容与精确签名匹配），同步对齐 Rust `extern "C"` 导出、C 桥接头文件以及 iOS / Android / HarmonyOS 三端原生壳实现；三端壳启动逻辑统一改为优先调用通用业务注册入口、未注册时回退演示应用。
- **编译器级 ABI 校验替代纯正则脚本**：升级移动环境与契约校验脚本及 CI 门禁，除保留符号集合完整性检查外，要求使用真实 C/Swift/Kotlin 编译器对桥接头文件与原生壳进行编译级类型检查（iOS 在 macOS CI Runner 上执行 `aarch64-apple-ios-sim` 静态库交叉编译与 Swift 原生壳编译；Android 引入 NDK/Gradle 编译校验链路；HarmonyOS 明确工具链就绪条件并校验 N-API C 绑定签名）。
- **双向 **IME** 状态与几何查询协议**：
  - 在 `ironside-engine` 运行时与 `ironside-ui` **AppController** 中暴露当前聚焦文本编辑器的只读 IME 状态快照：光标在视口逻辑坐标系下的精确矩形（已计入滚动偏移、四向安全区与软键盘避让 `viewport_offset`）、选区矩形列表，以及光标前后指定长度的 UTF-8/UTF-16 文本上下文与选中文本；
  - 在 C-FFI 桥接层新增对应查询导出函数并同步更新头文件、JNI 与 N-API 封装；
  - iOS 原生壳将 `UITextInput` 的 `caretRect`、`firstRect`、`selectionRects` 与文本位置查询全面接入真实 FFI 查询结果，同时改用现代窗口场景屏幕缩放因子，并按 ADR-0025 补齐 120Hz ProMotion `CAFrameRateRange`、Metal `.bgra8Unorm_srgb`、`framebufferOnly = false` 及独立可运行真机/模拟器 App 工程与一键 `XCFramework` 构建脚本；
  - Android 原生壳的 `InputConnection` 完整实现 `getTextBeforeCursor`、`getTextAfterCursor`、`getSelectedText` 与 `getExtractedText` 并接入通用业务工厂入口；
  - HarmonyOS 原生壳接入 `@kit.IMEKit` 光标锚点上报与通用业务工厂入口。

### 4. 原生 GPU 驱动 CI、CLDR 国际化与真实可分发打包（落实 ADR-0027 决策 3 & 4）

- **跨驱动 GPU 测试与黄金基线**：在 CI 的 `native-desktop`（macOS Metal 与 Windows DX12）矩阵中强制运行 `ironside-render-gpu` 全部无头渲染与像素断言测试，并建立可跨三端复现容差的像素黄金基线验证。
- **Unicode CLDR 6 档复数规则**：在 `ironside-core` 国际化模块中将复数分类枚举扩展为 `Zero`、`One`、`Two`、`Few`、`Many`、`Other`（保持既有三档构造辅助方法向后兼容），内置覆盖主要语系（英文/德文、中文/日文/韩文、法文、俄文/乌克兰文、波兰文、阿拉伯文等）的确定性 CLDR 序数/基数复数分派器，并按语言主标签路由计算。
- **桌面与移动真实可分发打包升级**：升级 `ironside-xtask` 打包子命令，将桌面端从纯目录清单生成演进为真实构建打包流水线（支持图标资源嵌入、macOS `.app`/`.dmg` 与签名/公证钩子、Windows WiX v4 完整安装器含快捷方式与卸载注册、Linux `.AppImage`/`.deb` 生成，且每项产物均受上述「零 Web DOM 产物审计」约束）；移动端打包对接一键构建脚本直接产出经验证的 `XCFramework` / `AAR` / `HAR` 目录结构与校验报告。

## Testing Decisions

### 什么是好测试

- **仅断言外部可观察契约、行为与产物，不绑定内部私有结构**：围绕依赖图与打包产物合规性、OS 接口行为与降级语义、跨语言编译器 ABI 类型安全、真实坐标/像素/文本上下文输出以及模拟器/真机端到端交互结果编写断言。
- **优先真实工具链、真实图形驱动与真实模拟器/真机，拒绝假绿脚本**：凡是可由目标编译器或系统运行时校验的契约（Swift/C ABI、Metal/DX12 渲染、iOS/Android 模拟器运行、Cargo 依赖树扫描），一律通过真实工具链直接验收。

### 五条高层测试接缝（复用 4 条既有接缝 + 1 条新增真机/模拟器运行验收接缝）

1. **接缝 1 — 发布与打包零 Web DOM 门禁接缝（复用 `ironside-xtask` `release`/`package` 测试与 CI 矩阵）**：
   - 验证六大原生平台生产依赖图与打包输出目录彻底无 `web-sys` / `wasm-bindgen` / `js-sys` / `WebHost` / WebView 与浏览器胶水文件；验证显式开启 `wasm-debug-host` 可正常编译调试且默认特性彻底隔离；验证 macOS Metal 与 Windows DX12 CI Runner 通过 `ironside-render-gpu` 全部渲染与像素基线测试。
   - 既有先例：`ironside-xtask` 现有的 `ironside-debug` 零残留检查、分层依赖检查与打包测试，以及仓库 CI 工作流。
2. **接缝 2 — 桌面原生服务与混合视图集成接缝（复用 `ironside-platform` 桌面服务测试与 `ironside-ui` `desktop_native_integrations` / `native_view_island` 集成测试）**：
   - 验证异步文件对话框不在工作线程非法调用 AppKit 主线程同步 API、零子进程通知与系统视觉偏好接口在三端及无头环境下均返回确定性结果或显式不支持错误、Linux 托盘/菜单编译与事件路由、多模态 **Clipboard** 读写以及 **Native View Island** 自定义视图挂载与委托事件回流。
   - 既有先例：`ironside-platform` 桌面服务/原生岛单元测试与 `ironside-ui` 桌面原生集成端到端测试。
3. **接缝 3 — 移动/鸿蒙 ABI 单源与双向 IME 离线契约接缝（复用 `AppController` / `mobile_safe_area_and_ffi` / `mobile_input_gaps` 集成测试 + 编译器 ABI 门禁）**：
   - 通过真实 C/Swift/Kotlin 编译器校验 Rust C-FFI、头文件与三端原生壳的完整参数类型对齐（彻底阻断签名漂移）；通过无头 **AppController** 注入滚动偏移、四向安全区、软键盘高度、文本选区与中文组字事件，断言 C-FFI 导出的 `caret_rect`、`selection_rects` 与光标前后上下文文本与 **Computed Geometry** 精确 1:1 一致，且通用业务工厂注册入口可正确挂载非演示 **KernelApp**。
   - 既有先例：`ironside-ui` 现有的移动端安全区、C-FFI 与输入测试套件，以及移动环境校验脚本。
4. **接缝 4 — 核心国际化 CLDR 复数与单源文档契约接缝（复用 `ironside-core` `i18n` 测试与仓库元数据一致性测试）**：
   - 针对英文、中文、法文、俄文、波兰文、阿拉伯文验证 CLDR 6 档复数在边界计数（`0, 1, 2, 3, 5, 11, 21, 100` 等）下的精确模板选择与向后兼容性；校验 `GLOSSARY.md`、`FEATURE_MATRIX.md` 与架构规则口径一致。
   - 既有先例：`ironside-core` 既有 `i18n` 单元测试与仓库元数据一致性测试。
5. **接缝 5 — 真实 iOS 模拟器/真机 Metal 与 Android 模拟器端到端运行验收接缝（新增最高层平台真机验收接缝）**：
   - **iOS 验收闭环**：通过一键脚本产出 `aarch64-apple-ios-sim` / `aarch64-apple-ios` 零 `winit` 静态库与 `XCFramework`，在 Xcode iOS Simulator（及真机如 iPhone 17 Pro）启动独立原生 App，端到端验证 Metal sRGB 首帧渲染、120Hz ProMotion 帧步调、四向安全区与软键盘避让 1:1 点击命中、真实中文 IME 候选框锚定与提交、VoiceOver 无障碍树遍历与动作回流，以及切后台/恢复零 Metal 崩溃；
   - **Android 验收闭环**：通过 NDK + Gradle 编译并在 Android Emulator 启动宿主 Activity，端到端验证 `ANativeWindow` 渲染首帧、多指触控与软键盘避让、主流输入法（读取上下文文本）中文输入与选区删除、TalkBack 无障碍遍历以及前后台生命周期恢复；
   - 本接缝验收全部通过作为 `FEATURE_MATRIX.md` 中对应移动平台从 `Scaffold` 晋升为 `Verified` 的唯一正式依据。

## Out of Scope

- 不在本规格内实现「类 Web DOM / HTML-like 前端语法 → AOT 编译至各平台 **Native Atom**」的独立编译器前端（已在 ADR-0026 中定下架构边界，留待六端原生原子基线稳固后另立专题 Spec）。
- 不在本规格内实现内置纯 CPU `SoftwareRenderer`（基于 `RenderScene` + `tiny-skia`）以及独立合成渲染线程与局部脏矩形优化（已在 ADR-0024 规划，归入后续渲染演进 Spec）。
- 不在本规格内实现面向移动端的全套重型硬件能力插件（相机、生物识别、Keychain 安全存储、传感器）或原生音视频硬解（AVFoundation / MediaFoundation / GStreamer / ExoPlayer）。
- 不在本规格内实现 HarmonyOS 真机自动化云测 CI（受限于外部 DevEco / 鸿蒙真机 Runner 可用性；本阶段完成 HarmonyOS 壳的 ABI 单源对齐、通用工厂接入、IME 锚点契约与本地构建脚本，待真机实测通过后再在 `FEATURE_MATRIX.md` 晋升 `Verified`）。
- 不在本规格内引入任何 Web 浏览器生产运行目标、WebView 主渲染承载或运行时 HTML/CSS/DOM 引擎。

## Further Notes

- 关联正式架构决策记录：**ADR-0024**、**ADR-0025**、**ADR-0026** 与 **ADR-0027**。
- 建议拆解为四个垂直切片批次（tracer-bullet）依次推进：
  - **批次 A（红线隔离与止血）**：`WebHost` 移入 `wasm-debug-host` 调试特性、`xtask` 与 CI 落地生产零 Web DOM/WebView 门禁、修复 macOS 异步文件对话框主线程隐患、修复 iOS C-FFI 签名漂移并统一三端通用业务工厂、在 CI `native-desktop` 补跑 Metal/DX12 `ironside-render-gpu` 测试、同步更新 `GLOSSARY.md` 与 `FEATURE_MATRIX.md`。
  - **批次 B（桌面三端原生服务加固）**：通知零子进程原生化、系统视觉偏好原生探测与监听、Linux 托盘与原生菜单补齐、多模态 **Clipboard** 与 URL/文本拖放、**Native View Island** 自定义视图与 macOS 委托回调。
  - **批次 C（移动/鸿蒙双向 IME 与真机/模拟器闭环）**：**AppController** + C-FFI 双向 IME 几何与上下文导出、iOS `UITextInput` 真实坐标与 120Hz/Metal 真机工程验收、Android `InputConnection` 上下文同步与模拟器验收、HarmonyOS `@kit.IMEKit` 对齐、CI 接入 macOS Simulator Swift 与 Android 编译校验。
  - **批次 D（国际化与可分发打包升级）**：`ironside-core` Unicode CLDR 6 档复数规则落地、`xtask package` 升级产出桌面三端与移动三端真实可分发安装包并通过零 Web DOM 产物扫描。
- 每个切片均须严守单文件 ≤ 500 行、五层单向依赖、第 4 层零横向依赖、默认构建零 `ironside-debug` 与零 Web DOM 残留门禁，并通过全平台（macOS / Linux / Windows / 无头 WASI）交叉检查。
