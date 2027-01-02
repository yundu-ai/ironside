# 03: 补齐 Linux 托盘与原生菜单、多模态剪贴板及桌面双向拖放

**What to build:** 补齐桌面三端在系统常驻交互与跨应用数据流转上的平台断层：让 Linux 桌面同样支持原生系统托盘与应用菜单并接入主事件循环；扩展平台无关 **Clipboard** 协议及桌面原生实现，支持图片、HTML 与文件列表的多模态读写；完善桌面三端 **ExternalDrop** 对外部 URL 与文本的拖入解析，并支持从 Ironside 应用向外发起原生拖拽源。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] Linux 桌面启用系统托盘（StatusNotifierItem / D-Bus）与原生应用菜单支持，托盘点击与菜单命令经由统一事件代理派发至桌面主事件循环，在无桌面托盘守护进程环境下返回结构化不支持错误并安全降级
- [x] **Clipboard** 协议在保持纯文本读写完全向后兼容的基础上，新增可选图片（RGBA8/PNG）、富文本 HTML 与文件列表的读写契约，并在桌面三端完成原生读写接入与离线模拟测试
- [x] 桌面三端 **ExternalDrop** 补齐来自浏览器或外部应用的 URL 与纯文本拖入事件解析，并新增应用向外发起文件与文本拖拽源的受控平台抽象与集成测试
- [x] 通过桌面原生集成测试、无 `winit-host` 最小特性检查与 macOS/Linux/Windows 三目标交叉 `clippy` 门禁，单文件 ≤ 500 行
