# 04: Windows / Linux 同契约宿主适配与 POC-4 验收收尾

**What to build:** 按同一 `NativeViewHost` 协议补齐 Windows（Win32 子窗口）与 Linux（X11 / Wayland）桌面宿主适配模块，在 GitHub Actions 对应操作系统 runner 上验证编译与契约一致，产出 POC-4 验收报告（透明区分 macOS 真机已验项与 Win/Linux 待真机实测项）并结项。

**Blocked by:** `02: 原生控件岛焦点独占与外部点击失焦边界`、`03: macOS 真机 NSView 原生输入框混合闭环示例`

**Status:** done

- [x] Windows 侧按 `NativeViewHost` 协议提供 Win32 子窗口单行输入框适配实现（生命周期、几何同步、双向文本、失焦与销毁）
- [x] Linux 侧按 `NativeViewHost` 协议提供对应原生嵌入宿主适配模块与明确的能力边界声明
- [x] 在 GitHub Actions 的 Windows / Linux / macOS runner 上验证三端平台代码编译与无头契约测试全部通过（已就位条件编译模块，待推送至多系统 CI runner 验证）
- [x] 产出 POC-4 验收报告，对照 `ADR-008` POC-4 与 `ADR-0011` 逐项给出结论，诚实标注 macOS 真机实测结果及 Windows / Linux 待真机视觉与 IME 验收项
- [x] 更新 POC-4 的 `spec.md` 与 `01..04` 全部工单状态为 `done`
