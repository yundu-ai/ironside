# 19: 组件语义标注、投影与 WidgetSurfaceApp

**Phase:** 阶段 3：控件库（缺口 5）

**What to build:** 按 ADR-0015 决策 4 让纯组件界面能被 Agent 观测和操作。

**Blocked by:** 07, 18

**Status:** done

- [x] `WidgetNode` 增加可选 `WidgetSemantics` 与 `.semantics(...)`
- [x] `ironside-engine` 在 flush 后把带标注的 **Widget Tree** 投影为 **Semantic Tree**（增量或至少可测的全量）
- [x] `ironside-widget` 提供 `WidgetSurfaceApp: KernelApp`：投影经不审计路径推送；Agent **Action** 经 `Send` 队列交给 UI 线程执行
- [x] `--json observe` 与 MCP 能观测纯组件示例
- [x] 离线测试：挂载组件、观测语义树、Agent 提交 `press`/`set_value` 后状态改变
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/core/src/component/{semantics.rs,node.rs}` 与 `crates/core/src/widget/widget.rs`：新增 `WidgetSemantics`、链式 `.semantics(...)` 及 `Widget::semantics()`；`crates/engine/src/runtime/reconcile.rs` 保留并转发语义标注（抽离 `build_leaf_widget` 使文件保持 ≤ 500 行）。
- `crates/engine/src/runtime/semantic_projection.rs`：实现 `project_widget_tree_to_semantic_tree` 与 `Runtime::project_semantic_tree`，跳过未标注节点并将带标注子孙挂至最近带标注祖先。
- `crates/widget/src/surface_app.rs`：实现 `WidgetSurfaceApp`、`WidgetSurfaceBridge`、`WidgetSurfaceQueue` 与 `WidgetActionCommand`，投影推送走不审计 `widget.sync_projection`，Agent 操作（`widget.press`/`widget.set_value`/`widget.select`）走审计日志与 `Send` 队列唤醒。
- 新增离线测试 `crates/widget/tests/widget_surface_app.rs` 与 `crates/ui/tests/widget_surface_protocol_e2e.rs`（覆盖 `--json observe` 与 MCP `initialize` + `tools/call`）。
