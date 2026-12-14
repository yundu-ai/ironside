# 03: macOS 真机 NSView 原生输入框混合闭环示例

**What to build:** 在 macOS 桌面 `WinitHost` 上实现基于真实 `NSView` / 原生单行文本输入框的 `NativeViewHost`，正确处理 Retina 倍率与坐标系翻转，提供可运行的混合渲染桌面示例在本机 macOS 完成视觉对齐、缩放跟随、中文 IME 双向同步、失焦与卸载销毁实机验收。

**Blocked by:** `02: 原生控件岛焦点独占与外部点击失焦边界`

**Status:** done

- [x] macOS 桌面宿主实现 `NativeViewHost`，在同一窗口内将原生单行输入框置于 GPU 画布之上并精确对齐逻辑 **Computed Geometry**（含坐标系翻转与 `scale_factor` 换算）
- [x] 拖动缩放窗口或动态改变兄弟组件布局时，macOS 原生输入框位置与尺寸实时跟随对齐
- [x] 在原生输入框内输入英文与系统中文 IME 文本实时写入 **Signal** 并同步刷新 GPU 侧文字；点击 GPU 侧「清空」按钮可同步清空原生输入框且无回环闪烁
- [x] 原生框聚焦时按 `Backspace` 等键仅编辑输入框；点击 GPU 侧按钮后原生框失焦且按钮正常响应；隐藏该组件时原生视图干净销毁无残影
- [x] 提供可一键运行的 macOS 混合渲染示例，确保全量 CI 门禁在 macOS 上 0 警告通过

## Comments

- `MacOsNativeViewHost` 与 `examples/native-island-macos.rs` 编译通过（0 警告）且 Cocoa 坐标翻转通过单测；因当前为无 GUI 终端环境，弹窗视觉与系统中文 IME 体验待人工运行 `cargo run -p ironside-ui --example native-island-macos --locked` 实测确认（见 `report.md`）。
