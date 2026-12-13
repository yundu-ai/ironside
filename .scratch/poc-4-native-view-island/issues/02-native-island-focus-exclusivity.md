# 02: 原生控件岛焦点独占与外部点击失焦边界

**What to build:** 落实 `ADR-0011` 的焦点独占边界，使焦点进入 **Native View Island** 时键盘输入与系统输入法由原生控件独占消费（绝不误触发 Rust **Runtime** 快捷键），点击原生区域之外的 GPU 画布时主动令原生控件失焦并将焦点归还 **Runtime**。

**Blocked by:** `01: Native View Island 统一协议、生命周期联动与 Mock 宿主契约闭环`

**Status:** ready-for-agent

- [ ] 原生控件岛获得焦点时，宿主标记原生聚焦态，拦截键盘输入不再重复冒泡投递给 Rust **Runtime**
- [ ] 用户点击原生控件岛之外的 GPU 自绘区域时，宿主先触发原生控件主动失焦，再经 **Hit Test** 把焦点切换与点击 **Event** 正常派发给目标 GPU **Widget**
- [ ] 当处于聚焦状态的原生控件岛被卸载时，原生聚焦态自动清理，键盘路由即时恢复至 Rust **Runtime**
- [ ] Mock 宿主端到端集成测试覆盖：原生聚焦拦截 `Backspace` 等键不误触 GPU 快捷键、外部点击令原生失焦并触发 GPU 按钮、卸载聚焦中原生岛自动恢复键盘路由
