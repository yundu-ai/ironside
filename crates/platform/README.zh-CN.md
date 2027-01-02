# ironside-platform

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 框架的平台窗口宿主抽象、统一输入/生命周期事件、`winit` 映射器以及跨平台 Native View Island 绑定层。

`ironside-platform` 位于 Ironside 工作区架构的**第 4 层**，与渲染后端、插件与协议层之间零横向依赖。其核心仅依赖 `ironside-core`、`raw-window-handle` 及纯 Rust 平台门控绑定（macOS 为 `objc2-app-kit`，Windows 为最小特性集 `windows-sys`，Linux 为纯 Rust `x11rb`）。桌面窗口库 `winit` 由默认启用的 `winit-host` feature 控制，移动端、嵌入式或无头目标可通过 `--no-default-features` 实现零 `winit` 编译。

## Feature Flags

| Feature             | 默认启用 | 引入依赖                                                        | 说明                                                                               |
| ------------------- | -------- | --------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| `winit-host`        | 是       | `winit`                                                         | 启用桌面 `winit` 窗口宿主与输入映射（`--no-default-features` 可无 `winit` 编译）   |
| `wasm-debug-host`   | 否       | `js-sys`, `wasm-bindgen`, `wasm-bindgen-futures`, `web-sys`     | 在 `wasm32-unknown-unknown` 上启用浏览器调试宿主垫片（仅用于本地调试宿主）         |
| `a11y-accesskit`    | 否       | `accesskit`, `accesskit_winit`, `winit-host`                    | 通过 AccessKit 接入操作系统无障碍读屏树                                            |
| `desktop-clipboard` | 否       | `arboard`                                                       | 通过 `arboard` 启用桌面原生剪贴板读写                                              |
| `desktop-dialogs`   | 否       | `rfd`, `tokio`                                                  | 通过 `rfd` 启用桌面原生文件/目录/消息对话框                                        |
| `desktop-menus`     | 否       | `muda`                                                          | 通过 `muda` 在 macOS/Windows 上启用桌面原生菜单栏与上下文菜单                      |
| `desktop-tray`      | 否       | `tray-icon`                                                     | 通过 `tray-icon` 在 macOS/Windows 上启用桌面原生系统托盘图标                       |
| `desktop-services`  | 否       | `desktop-clipboard`, `desktop-dialogs`                          | 便捷组合 feature，同时启用 `desktop-clipboard` 与 `desktop-dialogs`                |

## 核心能力

- **平台宿主抽象**：提供 `PlatformHost`、`WindowConfig`、`WindowHandle` 以及归一化事件类型（`Event`、`WindowEvent`、`InputEvent`、`PointerEvent`、`KeyboardEvent`、`Modifiers`、`LifecycleEvent`），将系统事件循环与渲染后端彻底解耦。
- **`winit` 映射辅助**：`map_winit_mouse_button` 与 `map_winit_modifiers` 将 `winit` 原生输入事件转换为 Ironside 平台层类型。
- **Native View Island（`native_island`）**：
  - 平台无关的 `NativeViewHost` trait（含 `update_viewport`、`drain_events` 与 `capability`）、`NativeIslandManager`、`NativeIslandEvent`、`NativeIslandCapability`、`NativeIslandError` 与 `FallbackNativeViewHost`。
  - 统一跨平台门面 `DesktopNativeViewHost`（`attach` / `attach_or_fallback`），使高层应用无需编写平台 `#[cfg(target_os)]` 与 `unsafe` 代码。
- **多桌面平台实现与能力边界（`ADR-0011`）**：
  - **macOS（`native_island::macos::MacOsNativeViewHost`）**：基于 `objc2-app-kit` 的真实 `NSView` / `NSTextField`（`supported = true`、`z_order_always_on_top = true`、`native_ime = true`）。
  - **Windows（`native_island::windows::Win32NativeViewHost`）**：基于极简 `windows-sys` 的真实 Win32 `EDIT` 子窗口，含父窗口 `WS_CLIPCHILDREN`、HiDPI 物理坐标重排、UTF-16 双向同步、父窗口单实例 `SetWindowSubclass`（`EN_CHANGE` 同步防回环）及正常/父先毁双路径销毁（`supported = true`、`z_order_always_on_top = true`、`native_ime = true`）。
  - **Linux X11（`native_island::linux::LinuxNativeViewHost`）**：基于纯 Rust `x11rb`（`default-features = false`，零 C 工具链依赖）的真实 X11 `INPUT_OUTPUT` 子窗口，支持非零宽高夹紧、独立连接事件轮询、UTF-8 键盘缓冲与 `_XEMBED_INFO` 原子预留（`supported = true`、`z_order_always_on_top = true`、`native_ime = false`；XIM/IBus CJK IME 留至阶段 3B）。
  - **Linux Wayland（`WaylandFallbackHost`）**：Wayland 协议不支持跨客户端嵌入外部原生子窗口（`supported = false`、`WaylandNoForeignChildEmbed`）。严格入口（`attach` / `from_handles`）返回 `Err(NativeIslandError::UnsupportedOnWayland)`；降级入口（`attach_or_fallback`）返回安全幂等且永不持焦的回退宿主，确保输入无缝路由至 GPU 自绘 `TextEditor`。
- **全平台离线测试 Seam**：`Win32HostCore<FakeWin32Backend>`、`X11HostCore<FakeX11Backend>`、`WaylandFallbackHost` 与 `MockNativeViewHost` 均可在任意主机操作系统上无显示器离线回归。

## 使用示例

```rust
use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;
use ironside_platform::{MockNativeViewHost, NativeIslandManager, NativeTextInputState};

let mut manager = NativeIslandManager::new(MockNativeViewHost::default());
manager.update_viewport(Size::new(640.0, 360.0), 1.0);

let input_id = WidgetId::new(1);
manager.sync(&[NativeTextInputState {
    id: input_id,
    frame: Rect::new(16.0, 48.0, 240.0, 32.0),
    value: "Hello".into(),
    placeholder: "Enter text...".into(),
    visible: true,
}]);

assert!(manager.should_route_keyboard_to_runtime());
```

运行跨平台混合渲染示例（macOS / Windows / Linux X11 及 Wayland 回退）：

```bash
cargo run -p ironside-ui --example native-island
```

## 测试与交叉目标检查

可在任意单一开发机上执行全量离线 Seam 单测（含 Win32 / X11 / Wayland 状态机）以及三目标 Clippy 门禁：

```bash
cargo test -p ironside-platform
cargo clippy -p ironside-platform --all-targets -- -D warnings
cargo clippy -p ironside-platform --all-targets --target x86_64-unknown-linux-gnu -- -D warnings
cargo clippy -p ironside-platform --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
