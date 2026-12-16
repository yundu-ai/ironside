# 17: 模态覆盖层自动隐藏原生控件岛

**Phase:** 阶段 2：滚动与覆盖层（缺口 2、4）

**What to build:** 按 ADR-0017 决策 9 实现原生控件岛的隐藏与恢复。

**Blocked by:** 16

**Status:** ready-for-agent

- [ ] `NativeTextInputState` 与宿主接口增加可见性；隐藏不销毁、保留输入内容
- [ ] macOS `setHidden`、Windows `ShowWindow`、Linux X11 unmap/map
- [ ] 运行时报告模态状态与非模态覆盖层矩形，由 `ironside-ui` 宿主调用 `ironside-platform` 执行
- [ ] 被隐藏的原生控件持有焦点时先归还给 **Runtime**
- [ ] 离线测试用 fake host；三目标交叉 clippy 通过
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
