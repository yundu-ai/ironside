# 16: 覆盖层栈：模态、Popover、菜单、Tooltip

**Phase:** 阶段 2：滚动与覆盖层（缺口 2、4）

**What to build:** 按 ADR-0017 决策 2、3、5–8、10 实现覆盖层栈。

**Blocked by:** 09, 13, 15

**Status:** ready-for-agent

- [ ] `WidgetNode::Overlay` 与 `OverlaySpec`；协调时移出正常布局流并按打开顺序入栈
- [ ] 独立布局、按栈顺序绘制、自顶向下 **Hit Test**、模态遮罩阻挡下层、`pass_through`
- [ ] `Event::Dismiss`（Esc、点击外部），由应用决定是否关闭
- [ ] 模态焦点锁定与归还
- [ ] Tooltip 延迟（基于时钟）
- [ ] 终端按栈顺序绘制到 **CellBuffer**
- [ ] 离线测试：打开、叠放、关闭、焦点归还与 **RenderScene** 顺序
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
