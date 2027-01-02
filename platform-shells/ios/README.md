# Ironside iOS 原生宿主与真机部署（支持 iPhone 17 Pro 120Hz ProMotion）

本目录提供遵循 ADR-0011、ADR-0023、ADR-0024 与 ADR-0025 契约的纯原生 iOS 宿主（零 WebView / 零 DOM，纯 `CAMetalLayer` + `wgpu` Metal 渲染）：仅负责向 Rust `AppController` 转发受控生命周期、多点触摸、四向安全区、软键盘 `UITextInput`、VoiceOver `UIAccessibility` 与 120Hz `CADisplayLink` 帧步调。

## 关键安全与性能契约

1. **ProMotion 120Hz + sRGB 线性渲染**：`CAMetalLayer` 配置为 `.bgra8Unorm_srgb` 与 `framebufferOnly = false`，`CADisplayLink` 配置 `CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)`，且 `App/Info.plist` 已声明 `CADisableMinimumFrameDurationOnPhone = true` 解锁 iPhone Pro 高刷。
2. **非阻塞重绘回调（防死锁红线）**：`ironside_app_set_redraw_callback` 注册的回调运行在后台工作线程，必须通过 `DispatchQueue.main.async` 异步切回主线程后再调用 `ironside_app_sync_kernel` 与 `ironside_app_render_frame`。严禁使用 `DispatchQueue.main.sync`。
3. **`user_data` 零 UAF 释放**：通过 `Unmanaged.passRetained` 移交引用计数所有权，Rust 在确保全部在途回调退出后精确调用一次 release 回调释放。
4. **后台 Metal 与租约安全回收**：`willResignActive` / `didEnterBackground` 立即暂停 `CADisplayLink` 并调用 `ironside_app_on_background`，清焦点、批量释放人类 **EditLease** 并回收 GPU **Surface**，避免后台 Metal 调用崩溃；回前台自动重建表面并追平最新 **Revision**。
5. **通用业务装配优先**：启动时优先调用 `ironside_app_create_default_registered()`，若未注册外部业务工厂则回退到内置 `ironside_app_create_todo_kernel()` 演示应用。

## 在 iPhone 17 Pro 真机运行（macOS + Xcode）

### 1. 准备完整版 Xcode（本机若仅装 CommandLineTools 需先切换）

```bash
# 从 App Store 安装完整版 Xcode 后执行：
sudo xcode-select -s /Applications/Xcode.app/Contents/Developer
# 可选：安装 xcodegen 自动生成 .xcodeproj
brew install xcodegen
```

### 2. 一键编译真机 Rust 静态库并打包 XCFramework

```bash
chmod +x platform-shells/scripts/build-ios.sh
# 仅编译真机（aarch64-apple-ios，速度最快，推荐连接 iPhone 17 Pro 调试）
bash platform-shells/scripts/build-ios.sh --device

# 或同时打包真机 + Apple Silicon 模拟器双架构 XCFramework
bash platform-shells/scripts/build-ios.sh --all
```

产物位于 `platform-shells/ios/build/IronsideCore.xcframework`。仓库已内置开箱即用的 `platform-shells/ios/IronsideDemoApp.xcodeproj`（无需安装 `xcodegen` 即可直接打开；若安装了 `xcodegen` 也可按需重新生成）。

### 3. 在 Xcode 签名并部署到 iPhone 17 Pro

1. 用数据线连接 iPhone 17 Pro（首次需在手机 **设置 -> 隐私与安全性 -> 开发者模式** 中开启开发者模式）。
2. 打开 `platform-shells/ios/IronsideDemoApp.xcodeproj`。
3. 选中 `IronsideDemoApp` Target -> **Signing & Capabilities** -> 选择你的 Apple ID / Team（免费个人 Apple ID 即可支持真机调试）。
4. 顶部设备选择你的 **iPhone 17 Pro**，点击 **Run (`Cmd + R`)** 即可运行纯 Metal 120Hz 原生渲染应用。

## Xcode Skills、CLI 与 `xcrun mcpbridge` 适配

本机 Xcode（27.3+）Skills 的分档适配清单（`xctrace`、`device-interaction`、`app-resizability`、`audit-xcode-security-settings`、`adopt-c-bounds-safety` 等）以及 `xcrun mcpbridge` / Xcode CLI 与 Ironside `is` / `is mcp` 的分工，统一维护在 [`docs/agents/xcode-tooling.md`](../../docs/agents/xcode-tooling.md)。
