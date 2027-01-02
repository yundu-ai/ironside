# 13: 发现文件、`ironside-inspector` 二进制、应用列表附着与 Console

**What to build:** 从协议打通到 UI 的第一条 tracer bullet：正在运行的 Ironside 应用会写一个发现文件，`ironside-devtools` 提供的 `ironside-inspector` TUI 二进制能列出这些应用，选择一个附着后在 Console 面板实时看到它的 Debug Event 流。

**Blocked by:** 02, 12

**Status:** done

- [ ] 运行中的 Ironside 应用启动时写入发现文件（包含传输端点等必要信息），退出时清理
- [ ] `ironside-inspector` 启动后能列出当前机器上所有正在运行、可发现的应用
- [ ] 选择一个应用后，通过本地传输（Unix socket / Windows named pipe）附着，建立只读 Inspector 连接
- [ ] Console 面板实时滚动显示附着应用产出的 Debug Event
- [ ] 断开并重新附着不会影响目标应用本身的运行
