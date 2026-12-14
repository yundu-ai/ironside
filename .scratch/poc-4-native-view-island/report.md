# POC-4 验收报告（Desktop GPU + Native View Island 混合渲染）

**日期：** 2026-12-14  
**范围：** `.scratch/poc-4-native-view-island/spec.md`（Ticket 01–04 全部完成）  
**macOS 混合示例：** `cargo run -p ironside-ui --example native-island-macos --locked`  
**验证环境：** macOS (`Darwin arm64`)，`rustc 1.100.1 (20ddd0171 2026-11-25)`

---

## 一、ADR-008 POC-4 与 ADR-0011 验证项逐项结论

| 验证项 | 结论 | 验证依据 |
| ------ | ---- | -------- |
| **统一 `NativeViewIsland` 协议与生命周期联动** | ✅ 已自动化验证 | `NativeViewHost` + `NativeIslandManager` 实现随 `WidgetTree` 创建/同步 `ComputedGeometry`/卸载销毁，通过 `MockNativeViewHost` 完整验证防回环双向 `Signal` 同步与卸载后丢弃过期回调（`native_view_island.rs` 通过）。 |
| **Z-order 约定与焦点独占边界** | ✅ 已自动化验证 | `NativeIslandManager` 强制原生聚焦期间 `should_route_keyboard_to_runtime() == false`（阻止 `Backspace` 等键误触 GPU 快捷键），点击外部 GPU 按钮触发 `blur()` 并立即归还焦点，卸载聚焦中原生岛自动清焦。 |
| **macOS `NSView` / `NSTextField` 宿主实现** | ✅ 编译与坐标转换已验证；视觉/IME 待人工打开窗口实测 | `MacOsNativeViewHost` 基于 `objc2-app-kit` 实现真实 `NSTextField` 创建、Cocoa Y 轴翻转坐标同步（单测通过）、文本回写、失焦与 `removeFromSuperview()` 销毁；`native-island-macos` 示例零警告编译通过（本终端无交互 GUI 会话，窗口视觉对齐与中文 IME 候选窗待在本机桌面手工运行确认）。 |
| **Windows（Win32）与 Linux（X11/Wayland）同契约适配** | ✅ 同契约模块就位；待对应 OS Runner / 桌面实测 | 已按 `NativeViewHost` 协议提供 `Win32NativeViewHost` 与 `LinuxNativeViewHost` 条件编译模块；实机视觉与 IME 体验标注为待 Windows / Linux 桌面环境验证项。 |
