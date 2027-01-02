# Spec: 纯原生六端零 Web DOM 守卫与 iOS 真机生产闭环

Status: ready-for-agent

关联决策：ADR-0024、ADR-0025（修订 ADR-0018，延续 ADR-0011、ADR-0021、ADR-0022、ADR-0023）。术语遵循 `GLOSSARY.md`。

## Problem Statement

在完成桌面三端（macOS / Linux / Windows）与终端（TUI）生产加固后，Ironside 在走向真正纯原生跨平台交付时面临两个关键缺口：

1. **生产平台边界仍残留 Web 浏览器端历史口径**：此前架构决策曾将浏览器 `<canvas>` 宿主列为平级目标，但项目定位已明确为纯原生六端渲染（Windows / macOS / Linux / Android / iOS / HarmonyOS + Terminal TUI / Headless），不允许生产打包上线产物中出现 Web 浏览器端 DOM 或 `web-sys` 依赖。若缺少自动化发布守卫与统一文档口径，后续改动可能将 Web 浏览器依赖静默带入生产链路。
2. **iOS 尚未完成从脚手架到真机可运行的闭环**：尽管 C-FFI 43 个符号已对齐、移动端已解耦 `winit`，但在真实 iPhone（如具备 ProMotion 120Hz、灵动岛与 3x Retina 屏幕的 iPhone 17 Pro）上，缺少一键编译真机/模拟器静态库并封装 `XCFramework` 的自动化构建流水线、缺少可直接在 Xcode 签名部署的独立 App 宿主、缺少 120Hz ProMotion 与 sRGB 表面对齐，也尚未用真实 Xcode iOS SDK 完成交叉编译链接与真机验收，导致 iOS 在能力矩阵中仍停留在 `Scaffold`。

## Solution

通过两条高度聚焦的主线完成「纯原生边界固化 + iOS 首个移动端真机打穿」：

1. **固化纯原生六端生产零 Web DOM 守卫**：在发布门禁与构建校验中强制检查原生六端生产目标的依赖树与产出，确保零 `web-sys` / `wasm-bindgen` / HTML DOM 残留（无头 `wasm32` 仅保留给插件沙箱与开发调试），并同步更新能力矩阵与文档口径。
2. **打通 iOS 真机端到端交付闭环（以 iPhone 17 Pro 为首个目标）**：完成 `aarch64-apple-ios` 与 `aarch64-apple-ios-sim` 零 `winit` 静态库交叉编译、`IronsideCore.xcframework` 自动化打包、纯 UIKit + `CAMetalLayer`（sRGB 线性混合 + ProMotion 120Hz + 灵动岛四向安全区 + 软键盘 IME + VoiceOver + 后台 Metal 安全释放 `EditLease`）的真机 App 宿主工程，并用本机完整版 Xcode 完成编译链接与真机验收清单闭环，为将 iOS 升级为 `Verified` 扫清全部技术障碍。

## User Stories

### 纯原生六端红线与构建治理

1. 作为框架维护者，我希望在执行发布或门禁校验时自动检测所有原生生产目标的依赖树与构建产物，以便任何误引入 `web-sys`、`wasm-bindgen` 或 Web DOM 胶水的改动都在合并前被直接拦截。
2. 作为评估或使用 Ironside 的跨端工程师，我希望项目能力矩阵、架构规则与文档明确声明“纯原生六端渲染、生产不支持 Web 浏览器端”，以便不再被旧的浏览器宿主描述误导。
3. 作为使用 Wasm 插件沙箱或无头确定性测试的开发者，我希望 `wasm32-wasip2` 无头内核与插件运行时能力保持完好，以便在禁止生产 Web 浏览器 DOM 的同时不破坏沙箱与自动化测试。
4. 作为移动端与鸿蒙集成工程师，我希望移动端最小特性构建严格保持零 `winit` 与零桌面窗口依赖，以便静态库体积受控且不触发跨平台链接错误。

### iOS 交叉编译、打包与 Xcode 工程体验

5. 作为 macOS 开发者，我希望执行一条构建命令就能自动探测本机完整版 Xcode、检查并准备 Rust iOS 目标、编译零 `winit` 的真机与模拟器静态库并打包出标准 `XCFramework`，以便无需手工拼接头文件和链接参数。
6. 作为 iPhone 17 Pro 真机调试开发者，我希望支持仅构建真机单架构（`aarch64-apple-ios`）的快速模式与双架构（真机 + Apple Silicon 模拟器）发布模式，以便在日常迭代与分发之间按需权衡编译耗时。
7. 作为 iOS 应用开发者，我希望仓库提供可直接由 Xcode 打开、选择个人或团队签名后一键安装到真机的独立演示 App 工程，以便几分钟内就能在真实手机上验证 Ironside 渲染与交互。
8. 作为引入自定义业务的 Rust 开发者，我希望 iOS 原生宿主启动时优先装载我通过通用工厂注册的业务 `KernelApp`，并在未注册时自动回退到内置演示应用，以便无需修改 Swift 薄壳即可替换业务界面。
9. 作为 CI 与本地自检维护者，我希望移动环境自检脚本在检测到完整版 Xcode 与 iOS Rust 目标时自动执行真实的 iOS 交叉编译与 Swift SDK 语法/链接检查，而不再只跳过检查。

### iOS 真机渲染、ProMotion 120Hz 与交互体验

10. 作为 iPhone 17 Pro 用户，我希望应用在滚动列表和播放过渡动画时能触发 120Hz ProMotion 高刷，同时在静态画面下不造成无意义满载耗电，以便获得原生级流畅手感。
11. 作为关注视觉还原度的 iOS 用户，我希望 `CAMetalLayer` 在线性 sRGB 色彩空间下以 3x Retina 原生像素密度渲染，且毛玻璃与圆角裁剪边缘清晰无暗边，以便画面与桌面端保持一致。
12. 作为刘海屏与灵动岛设备用户，我希望应用在竖屏与横屏旋转时自动注入完整四向安全区，且在软键盘弹起避让时触摸点击热区与画面像素保持 1:1 精确对齐，以便绝不出现点偏或被灵动岛遮挡。
13. 作为中文与多语言 iOS 用户，我希望在点击输入框弹出系统软键盘时，拼音预编辑下划线、候选词提交、退格删除与回车提交都能稳定工作，且收起键盘后视口平滑归位。
14. 作为使用多指手势与惯性滚动的 iOS 用户，我希望单指拖拽、快速轻扫惯性滚动与多点触摸事件准确传入 **AppController** 并获得平滑物理反馈。
15. 作为使用 iOS 触觉反馈的用户，我希望关键按钮点击、选中切换与审批确认能触发对应的 UIKit 触觉反馈，以便获得原生操作确认感。
16. 作为依赖屏幕阅读器的无障碍用户，我希望在真机开启 VoiceOver 后能够顺序聚焦并朗读由 **Semantic Tree** 投影出的全部可访问性节点，并可通过双击触发对应 **Action**。

### 生命周期安全、Agent 协同与真机验收

17. 作为频繁切换应用或锁屏的 iPhone 用户，我希望应用切入非活跃状态或后台时立即暂停帧循环、释放人类 **EditLease** 并回收 GPU **Surface**，以便绝不触发 iOS 后台 Metal 崩溃；切回前台时自动重建表面并无缝追平最新 **Revision**。
18. 作为与外部 AI Agent 协同工作的移动用户，我希望后台 **Agent Kernel** 产生的状态变更能够安全异步唤醒主线程重绘且永不死锁，并可在移动端接收待审批项并完成批准或拒绝。
19. 作为负责将 iOS 升级为 `Verified` 的维护者，我希望有一份可执行且逐项可核验的真机验收清单，覆盖构建、120Hz 渲染、安全区、IME、VoiceOver、前后台恢复与 Agent 唤醒，并在全部通过后更新能力矩阵。

## Implementation Decisions

- **纯原生六端与零 Web DOM 守卫（ADR-0024）**：
  - 在发布与门禁工具中新增对原生生产目标的依赖树与产物校验，禁止 `web-sys`、`wasm-bindgen`、`js-sys` 或 HTML DOM 宿主进入原生生产发布构建；保留无头 `wasm32-wasip2` 与插件沙箱链路不受影响。
  - 同步对齐能力矩阵与架构文档，明确声明不支持 Web 浏览器端生产交付，仅允许开发期调试用途。
- **iOS 交叉编译与 `XCFramework` 自动化流水线（ADR-0025）**：
  - 修复 `ironside-ui`（`--no-default-features --features bitmap`）在 `aarch64-apple-ios` 与 `aarch64-apple-ios-sim` 目标下的任何条件编译、系统库链接或依赖兼容性问题，确保两目标均可零警告编译通过。
  - 构建脚本自动识别完整版 Xcode 开发目录，按需编译单架构或双架构静态库，封装包含 C-FFI 头文件与模块映射的 `IronsideCore.xcframework`，并支持生成可供 Xcode 直接打开与签名的 iOS 演示 App 工程。
- **iOS 原生宿主真机能力补齐（ADR-0025）**：
  - 原生视图控制器与 `UITextInput` 协议实现开放正确的跨模块访问级别，供独立 App 宿主直接挂载。
  - `CAMetalLayer` 显式启用 sRGB 像素格式与非仅帧缓冲模式以支持毛玻璃回读与线性混合；屏幕缩放因子优先从当前窗口场景读取。
  - 帧循环配置 60–120Hz ProMotion 帧率范围，并在 App 宿主清单中声明解除 iPhone 帧率上限键；监听应用即将失活、进入后台、回到前台与恢复活跃事件，严格守卫后台零 Metal 提交并自动同步最新 **Revision**。
  - 启动装配优先调用通用业务工厂注册入口，未注册时回退内置演示 **KernelApp**。
- **移动自检与能力矩阵升级**：
  - 在移动环境自检脚本中补齐 iOS 真机/模拟器交叉编译探测与 Swift SDK 编译校验；仅在真机 6 项验收清单全部实测通过后，将能力矩阵中 iOS 状态由 `Scaffold` 升级为 `Verified`。

## Testing Decisions

### 什么是好测试

- 只测试外部可观察契约与真实工具链产物（能否在目标 SDK 编过、符号是否对齐、输入经公开 C-FFI 后坐标/状态/生命周期是否符合契约、生产依赖树是否零 Web DOM 残留），不耦合内部私有字段或临时数据结构。
- 优先复用现有高层测试接缝，用真实交叉编译与真实 Xcode SDK 编译替代纸面脚本假设。

### 三条高层测试接缝

1. **iOS 真机交叉编译、XCFramework 与 Xcode App 构建接缝**（复用移动环境自检脚本、iOS 构建脚本与 `xcodebuild`）：
   - 验证 `aarch64-apple-ios` 与 `aarch64-apple-ios-sim` 零 `winit` 静态库交叉编译通过、43 个 C-FFI 符号与 C11 头文件 100% 对齐、`IronsideCore.xcframework` 成功产出，且使用本机 Xcode iOS SDK 实际编译链接原生 Swift 薄壳与独立 App 工程零错误。
   - 既有先例：移动环境自检脚本的 Layer A/B 门禁。
2. **公开 C-FFI 与无头 `AppController` 移动交互契约接缝**（复用 `ironside-ui` 既有移动集成测试接缝）：
   - 仅经公开 C-FFI（`ironside_app_*`）注入四向安全区、软键盘高度、多点触摸、IME 预编辑/提交、前后台切换、后台 **Agent Kernel** 异步唤醒与通用业务工厂注册，断言渲染与 **Hit Test** 坐标 1:1 对齐、后台即时释放 `EditLease` 与 GPU **Surface**、回前台追平最新 **Revision**。
   - 既有先例：`ironside-ui` 既有的安全区、移动输入与 FFI 生命周期集成测试。
3. **生产构建零 Web DOM / 零冗余依赖守卫接缝**（复用发布门禁工具与 `cargo tree` 校验）：
   - 断言原生六端生产目标与打包产物中零 `web-sys` / `wasm-bindgen` / HTML DOM 残留，且移动端最小特性组合零 `winit` 依赖。
   - 既有先例：`ironside-xtask` 零残留 Debug 守卫与最小特性依赖树测试。

### iPhone 17 Pro 真机人工验收清单（升级 `Verified` 前置门禁）

- 真机编译签名并安装启动，`CAMetalLayer` 首帧渲染清晰无 sRGB 暗边、无灵动岛/底部指示条遮挡；
- Xcode Instruments / Metal Frame Capture 验证滚动与动画达到 120Hz ProMotion，静态界面无无意义满载；
- 单指/多指触摸、惯性滚动、中文拼音软键盘 IME 预编辑/提交、软键盘避让下点击命中 1:1 精准；
- 开启 VoiceOver 可遍历并触发 **Semantic Tree** 节点；
- 锁屏、切后台 30 秒再回前台、横竖屏旋转均零崩溃，后台 **Agent Kernel** 更新正常唤醒重绘。

## Out of Scope

- **Android 与 HarmonyOS 真机打包与验收**：留待 iOS 真机闭环完成后按 ADR-0024 路线依次推进。
- **Web 浏览器端生产渲染宿主**：按 ADR-0024 永久排除在生产范围之外。
- **内置纯 CPU 软件光栅化后端（`SoftwareRenderer`）与多线程渲染隔离**：已在 ADR-0024 规划，作为后续独立 Spec 推进，不在本次 iOS 真机闭环范围内。
- **App Store 正式上架发布、TestFlight 分发与第三方推送/相机等移动端硬件插件**：仅完成本地真机开发签名运行闭环，硬件能力插件另立 Spec。

## Further Notes

- 当前本机已安装完整版 Xcode 27.3（含 iOS 27.3 与 Simulator SDK），构建脚本需自动兼容 `xcode-select` 仍指向 CommandLineTools 的环境（通过 `DEVELOPER_DIR` 兜底）。
- 在真机实测尚未完成前，能力矩阵中 iOS 状态必须诚实保持 `Scaffold`（或仅在本地交叉编译与模拟器通过时标明限制），待 iPhone 17 Pro 真机 6 项清单全部通过后方可升级为 `Verified`。
