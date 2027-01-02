# 06: macOS AppKit 6 类原生控件对齐与 Windows/Linux 协议交叉门禁

**What to build:** 将桌面端原生控件宿主与统一 6 类 **Native Control Binding** 规范完全对齐：在 macOS AppKit 原生岛宿主中完整落地 6 类真实 AppKit 控件（`NSTextField`/`NSSecureTextField`、`NSTextField+NSStepper`、`NSTextView`、`NSDatePicker`、`NSPopUpButton`、`NSSwitch`）及其 Delegate 事件回流、焦点协调与浮层遮挡隐藏；同时在 Windows（Win32）与 Linux（X11/GTK）平台模块中保持同一 6 类协议契约对称并通过跨平台交叉 Clippy 与无头单测。

**Blocked by:** 02: 跨端 6 类原生控件规范协议与显式 `.native()` 双轨 API（含回环去重与遮挡保护）

**Status:** resolved

- [x] macOS AppKit 原生岛支持全部 6 类真实原生控件的创建、几何/属性更新、事件回流、`sync_revision` 回环去重与销毁清理
- [x] macOS 端自绘浮层覆盖 `.native()` 控件时触发遮挡隐藏并在关闭后恢复，与桌面既有原生岛测试 100% 兼容
- [x] Windows 与 Linux 平台模块完整适配同一 6 类协议枚举与描述符，通过 `x86_64-pc-windows-msvc` 与 `x86_64-unknown-linux-gnu` 交叉 Clippy 零警告
- [x] 所有新增与修改 Rust 源文件严格 `<= 500` 行，零 `module_inception` 与零 `#[path]`

## Verification

- 2026-12-26: `cargo test -p ironside-platform --locked`（78/78，含 `real_macos_host_supports_all_six_native_control_classes_and_guards_null_parent` 与 `real_macos_delegate_registers_appkit_control_text_editing_selectors`）与 Linux/Windows 交叉 Clippy 零警告全绿。
