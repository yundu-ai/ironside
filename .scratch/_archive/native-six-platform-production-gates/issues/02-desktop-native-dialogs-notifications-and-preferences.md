# 02: 修复桌面异步文件对话框主线程安全隐患并原生化三端通知与系统偏好

**What to build:** 消除桌面三端操作系统集成中的主线程崩溃隐患与外部命令行子进程依赖：将异步文件与目录对话框迁至主线程安全的原生异步调度，确保 macOS AppKit 主线程合规且不冻结界面重绘；三端桌面通知全面替换为系统原生通知 API（兼容沙盒并支持用户点击激活回调）；三端系统视觉与无障碍偏好（深浅色、高对比度、减弱动态效果）改接系统原生探测与实时变更监听，实时同步至运行中的应用。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 桌面异步文件打开、多选、选目录与保存对话框彻底移除在后台线程直接调用同步对话框的做法，改用主线程安全原生异步调度并通过回调/通道回传结果，在 macOS、Windows 与 Linux 上均无线程违规崩溃且不阻塞渲染循环
- [x] 三端桌面通知彻底移除外部命令行子进程调用（`osascript`、`notify-send`、`powershell`），分别改接 macOS `UNUserNotificationCenter`、Windows WinRT Toast 与 Linux 纯 Rust D-Bus `org.freedesktop.Notifications`，并支持点击激活事件回流及无头/受限环境下的结构化错误处理
- [x] 系统视觉与无障碍偏好探测移除 macOS 子进程轮询与 Windows/Linux 静态占位，分别改接 macOS AppKit/`NSWorkspace`、Windows `SPI_GETHIGHCONTRAST` 与主题设置、Linux FreeDesktop XDG Desktop Portal，并在桌面宿主事件循环接入实时变更通知
- [x] 通过桌面原生集成测试与三目标（macOS / Linux / Windows）交叉 `clippy` 门禁，满足单文件 ≤ 500 行与无 `winit-host` 最小特性编译通过
