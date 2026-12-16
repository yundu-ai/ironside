# 19: 组件语义标注、投影与 WidgetSurfaceApp

**Phase:** 阶段 3：控件库（缺口 5）

**What to build:** 按 ADR-0015 决策 4 让纯组件界面能被 Agent 观测和操作。

**Blocked by:** 07, 18

**Status:** ready-for-agent

- [ ] `WidgetNode` 增加可选 `WidgetSemantics` 与 `.semantics(...)`
- [ ] `ironside-engine` 在 flush 后把带标注的 **Widget Tree** 投影为 **Semantic Tree**（增量或至少可测的全量）
- [ ] `ironside-widget` 提供 `WidgetSurfaceApp: KernelApp`：投影经不审计路径推送；Agent **Action** 经 `Send` 队列交给 UI 线程执行
- [ ] `--json observe` 与 MCP 能观测纯组件示例
- [ ] 离线测试：挂载组件、观测语义树、Agent 提交 `press`/`set_value` 后状态改变
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
