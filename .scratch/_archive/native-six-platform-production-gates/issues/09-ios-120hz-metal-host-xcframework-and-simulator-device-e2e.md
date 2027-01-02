# 09: 完成 iOS 原生 120Hz Metal 宿主工程、一键 `XCFramework` 构建与模拟器/真机端到端验收

**What to build:** 打通 iOS 平台的完整纯原生真机与模拟器运行闭环：让 iOS 宿主全面对齐线性 sRGB Metal 表面、ProMotion 120Hz 帧步调与防后台 Metal 崩溃生命周期，提供零 `winit`、零 Web DOM 的一键静态库/`XCFramework` 构建与独立可运行 Xcode App 工程，并在 iOS Simulator（及具备设备时于真机）完成全链路交互、中文 **IME**、VoiceOver 与后台恢复验收。

**Blocked by:** 01 (`01-wasm-debug-host-isolation-and-zero-web-dom-gate`), 05 (`05-mobile-harmonyos-abi-single-source-and-compiler-gates`), 08 (`08-mobile-bidirectional-ime-geometry-and-context-sync`)

**Status:** ready-for-human

- [x] iOS 原生宿主显式配置 Metal 线性 sRGB 与 `framebufferOnly = false` 表面属性、ProMotion 120Hz 帧率范围及 `Info.plist` 开关，静态画面暂停帧循环零空转，切后台立即释放 GPU **Surface** 与活跃 **EditLease**、回前台安全恢复并追平 **Agent Kernel** 最新 **Revision**
- [x] 一键构建脚本可在 macOS 上编译零 `winit`、零 Web DOM 依赖的 `aarch64-apple-ios-sim` / `aarch64-apple-ios` 静态库并打包 `XCFramework`，生成独立可运行的 iOS App 工程
- [ ] 在真实 iOS Simulator（及真机条件具备时于真实 iPhone）端到端验收通过：Metal 首帧渲染清晰无暗边、四向安全区与软键盘避让下点击命中 1:1 对齐、真实中文拼音 **IME** 候选栏锚定在光标处且提交准确、VoiceOver 可遍历 **Semantic Tree** 并触发 **Action**、切后台恢复与旋转零崩溃
- [x] 在 CI macOS Runner 上固化 iOS 模拟器静态库构建与 Swift 壳编译回归门禁，满足零 Web DOM 依赖扫描与单文件 ≤ 500 行规范

## Comments

- 2026-12-25: 已在本机 Xcode 27.3 完成 `build-ios.sh --all --release` 真机+模拟器 `IronsideCore.xcframework` 构建、`xcodebuild` 自动签名安装启动至物理 **iPhone 17 Pro (`iPhone18,1`, iOS 27.2.1)**（`otool -L` 实证零 WebKit/DOM）；实测解决 iOS 27 `PingFangUI.ttc` `hvgl` 简体中文豆腐块（`apple_raster.rs` CoreText 原生光栅化）、安全区顶栏黑条、筛选按钮溢出、亮暗切换与首帧自动弹键盘 4 项实机问题；物理真机 `xctrace` 实证 `ironside-scene-pass` `62.17 µs`、连续帧 `8.9–9.6 ms`、静止 5 秒 `0` 帧空转、`0 Hitches`、`0 Hangs`；iOS 27.3 Simulator 亮/暗模式截图已逐像素验收通过。仅保留物理真机现场手势触控、中文拼音软键盘输入、VoiceOver 音频与锁屏切后台 30 秒手工交互复核后将 `FEATURE_MATRIX.md` 由 `Partial` 晋升 `Verified`。
