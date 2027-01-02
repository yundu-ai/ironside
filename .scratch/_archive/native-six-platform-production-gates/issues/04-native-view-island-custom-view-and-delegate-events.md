# 04: 扩展 `Native View Island` 自定义原子视图挂载与 macOS 委托事件驱动

**What to build:** 让 **Native View Island** 脱离单一文本输入框限制并消除轮询开销：在桌面三端 `NativeViewHost` 协议中落地受控的自定义原生原子视图挂载与生命周期同步，允许业务层安全嵌入平台原生原子控件；将 macOS 原生输入框的文本与焦点变更同步升级为系统事件委托回调驱动；保持 Linux Wayland 显式结构化降级与模态覆盖层自动隐藏不变量。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] `NativeViewHost` 在 macOS、Windows 与 Linux X11 三端实现受控的自定义原生原子视图创建、坐标同步、显隐切换与销毁契约，同步维护生命周期与焦点边界
- [x] macOS 原生文本框岛将文本变更、焦点获得与焦点丢失同步从帧级轮询升级为 AppKit 委托事件回调，触发宿主唤醒并保持与既有事件顺序一致
- [x] Linux Wayland 继续明确报告结构化不支持原因并安全降级，模态与相交非模态覆盖层打开时自动隐藏原生岛、关闭后完整恢复内容与状态
- [x] 通过 `Native View Island` 与覆盖层遮挡集成测试及三目标交叉 `clippy` 门禁，单文件 ≤ 500 行
