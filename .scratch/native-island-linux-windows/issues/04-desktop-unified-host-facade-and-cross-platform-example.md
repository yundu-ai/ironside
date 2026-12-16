# 04: 统一跨平台 `DesktopNativeViewHost` 门面与跨端混合渲染示例

**What to build:** 在 `crates/platform/src/native_island/desktop.rs` 实现面向高层应用的统一 `DesktopNativeViewHost` 门面（封装 macOS / Windows / Linux X11 / Wayland 降级路径），经 `ironside-ui` 重新导出，并在 `crates/ui/examples/native-island.rs` 落地零 `#[cfg(target_os)]` 的跨平台 GPU + **Native View Island** 混合示例（含焦点独占快捷键验证、HiDPI 缩放同步、Wayland 回退 GPU 自绘输入与严格销毁顺序），同时保持 `native-island-macos.rs` 完全兼容。

**Blocked by:** `02: Windows Win32 真实 EDIT 子窗口宿主与跨平台离线状态机`, `03: Linux X11 真实子窗口宿主（纯 Rust x11rb）与 Wayland 显式降级契约`

**Status:** ready-for-agent

## 模块与接口设计

- **跨平台统一宿主门面（`crates/platform/src/native_island/desktop.rs`）**：
  - 定义 `DesktopNativeViewHost` 枚举：按目标平台条件包含 `MacOs(MacOsNativeViewHost)`、`Win32(Win32NativeViewHost)`、`Linux(LinuxNativeViewHost)` 及通用 `Fallback(FallbackNativeViewHost)`，统一实现 `NativeViewHost`（含 `update_viewport`、`drain_events`、`capability`）。
  - 暴露两个无 `unsafe` 外露的安全工厂方法（内部收口 `raw-window-handle` 提取与有效性校验）：
    - `DesktopNativeViewHost::attach(window, display, logical_size, scale_factor) -> Result<Self, NativeIslandError>`（Wayland 或未知句柄返回结构化错误）；
    - `DesktopNativeViewHost::attach_or_fallback(window, display, logical_size, scale_factor) -> (Self, NativeIslandCapability)`（受限环境安全回退为 `FallbackNativeViewHost` 并显式报告能力）。
  - 在 `crates/platform/src/lib.rs` 与 `crates/ui/src/lib.rs` 统一导出 `DesktopNativeViewHost`、`NativeIslandCapability`、`NativeIslandEvent`、`NativeIslandError`、`NativeIslandUnsupportedReason`、`LinuxDisplayServer`。
- **跨平台混合渲染示例（`crates/ui/examples/native-island.rs`，严格 ≤ 500 行）**：
  - 装配共享 `Component` + `DesktopApp` + `GpuRenderer` + `NativeIslandManager<DesktopNativeViewHost>`：顶部显示当前平台能力与实时 GPU 同步文本预览，中部声明 `native-input` **Native View Island**（当 `!capability.supported` 如 Wayland 时无缝回退至 GPU 自绘 `TextEditor` 输入并展示能力提示），底部提供 GPU「清空输入框」按钮与 `Backspace` 快捷键计数器验证焦点独占。
  - 完整处理 `WindowEvent::Resized`、`ScaleFactorChanged`、`MouseInput`、`KeyboardInput`（受 `islands.should_route_keyboard_to_runtime()` 门控）与 `RedrawRequested`（调用 `islands.process_host_events()`）。
  - **严格销毁顺序**：`Runner` 字段按 `islands` → `gpu` → `window` 声明（Rust 按声明序析构），并在 `WindowEvent::CloseRequested` 显式执行 `self.islands = None` 后再退出事件循环，杜绝父窗口先销毁导致的悬空句柄。
- **既有示例兼容**：保留 `crates/ui/examples/native-island-macos.rs` 及既有启动命令完全可用，同步修正其 `Runner` 销毁顺序。

## 涉及文件

- `crates/platform/src/native_island/desktop.rs`
- `crates/platform/src/native_island/mod.rs`、`crates/platform/src/lib.rs`
- `crates/ui/src/lib.rs`
- `crates/ui/examples/native-island.rs`、`crates/ui/examples/native-island-macos.rs`

## 验收清单

- [ ] `crates/platform/src/native_island/desktop.rs` 完成且 ≤ 500 行，高层应用侧零 `#[cfg(target_os)]` 与零 `unsafe`
- [ ] `crates/ui/examples/native-island.rs` 完成且 ≤ 500 行，覆盖双向同步、快捷键独占、`ScaleFactorChanged`、Wayland GPU 回退与 `islands → gpu → window` 安全销毁顺序
- [ ] `crates/ui/examples/native-island-macos.rs` 兼容且退出顺序已修正
- [ ] `cargo build -p ironside-ui --examples --locked` 通过，三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings` 0 告警

## 实现与验证步骤

1. 实现 `DesktopNativeViewHost` 并在 `ironside-platform` 与 `ironside-ui` 完成公共重导出。
2. 编写跨平台示例 `crates/ui/examples/native-island.rs`，并加固 `native-island-macos.rs` 退出析构顺序。
3. 执行示例构建、本机测试与三目标 `clippy -D warnings` 门禁检查。

## Comments

- 本 Issue 落地后，macOS / Windows / Linux 均可通过 `cargo run -p ironside-ui --example native-island --locked` 共用同一套高层混合渲染装配代码。
