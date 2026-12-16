# 02: 引擎层语义几何绑定与无障碍辅助操作统一治理分发

**What to build:** 在第 3 层 `ironside-engine` 打通 **SemanticKey** ↔ `WidgetId` ↔ **Computed Geometry** 的确定性绑定链路，构建带基线缓存的 `SemanticA11yProjector` 与统一动作路由 `SemanticA11yDispatcher`，使读屏与辅助技术发出的所有操作均以人类 **Actor** 身份经由 **Agent Kernel** 的 **Action**、**EditLease**、**Capability** 与 **Approval** 管线执行。

**Blocked by:** `01: 核心无障碍投影、稳定节点 ID、增量差分与跨端 DTO 契约`

**Status:** ready-for-agent

## 实现范围

- [ ] 在 `crates/core/src/component/node.rs` 与 `crates/core/src/widget/widget.rs` 为 `WidgetNode` / `Widget` 增加向后兼容的可选 `semantic_key: Option<SemanticKey>`（提供 `WidgetNode::with_semantic_key` 辅助方法），并在 `crates/engine/src/runtime/reconcile.rs` 实例化与差分复用节点时完整保留该元数据
- [ ] 更新 `crates/engine/src/semantic_surface/{mod,mapper,widgets}.rs`：
  - `map_semantic_node` 对默认映射及自定义 `ViewOverride` 产出统一加注 `node.key`
  - `ApprovalPanel`、`ApprovalDecisionButton` 与通知文本加注保留命名空间键 `_ironside/approvals`、`_ironside/approvals/approval:{id}/{approve,reject}` 与 `_ironside/notice`
  - 在 `KernelSurfaceSync` 暴露无障碍投影与动作分发所需的受控访问（只读当前 `SemanticViewContext` 快照/焦点/通知或提供封装方法，不暴露内部 `Signal` 绕过机制）
- [ ] 新增 `crates/engine/src/semantic_surface/a11y/mod.rs` 实现 `SemanticA11yProjector`：
  - 单次遍历 `WidgetTree` 与 `LayoutTree::geometry(widget_id)`（自动穿透 `WidgetKind::Component` 透明别名），构建 `bounds_by_key`、`widget_id_by_key` 与反向焦点索引
  - 结合 `KernelSnapshot`、`Runtime::focused_widget()`、`SemanticViewContext` 焦点与 `last_notice` 生成完整 `AccessibilityTree`，并维护上一帧基线通过 `AccessibilityTree::diff` 输出最小增量 `AccessibilityTreeUpdate`（支持 `force_full` 应对初始激活）
- [ ] 新增 `crates/engine/src/semantic_surface/a11y/actions.rs` 实现 `SemanticA11yDispatcher`（默认人类归因 `Actor::human("local-user").with_session("a11y")`，允许宿主自定义人类 **Actor**）：
  - `Focus` / `Blur`：同步 `Runtime::set_focus` 与焦点信号；焦点移入 `TextInput`/`TextArea` 时获取/续期 **EditLease**，移出或失焦时立即释放旧 **EditLease**
  - `Click`：命中 `_ironside/approvals/approval:{id}/{approve,reject}` 时调用 `KernelHandle::decide_approval`；命中含草稿的输入框时按 `build_submit_params` 提交首个绑定并清草稿；其余节点构造带 `expected_revision` 的 `ActionRequest` 提交至 **Agent Kernel**
  - `SetValue`：对文本输入先确保持有 **EditLease** 并写入草稿（支持 `trigger == "change"` 即时派发）；对值控件注入值参数提交 **Action**
  - `Increment` / `Decrement` / `Expand` / `Collapse`：按语义角色与 `ActionBinding::trigger` 映射为类型化 **Action**，无对应绑定时返回结构化 `A11yActionError::UnsupportedAction`

## 架构边界与关键文件

- **五层依赖红线**：第 3 层 `ironside-engine` 仅单向依赖 `ironside-core`、`ironside-reactivity`、`ironside-kernel` 与 `taffy`，严禁引入 `winit` 或 `accesskit`
- **重点锚定文件**：
  - `crates/core/src/component/node.rs`、`crates/core/src/widget/widget.rs`、`crates/engine/src/runtime/reconcile.rs`
  - `crates/engine/src/semantic_surface/{mod,mapper,widgets}.rs`
  - `crates/engine/src/semantic_surface/a11y/{mod,actions,tests}.rs`

## 验收与测试标准

- [ ] 单元测试验证：经真实 `Runtime` + `LayoutTree` 布局后，默认映射节点、自定义 `ViewOverride` 节点与 `ApprovalPanel` 按钮均获得非零精确 `ComputedGeometry` 矩形
- [ ] 单元测试验证：`Focus` 移入 `TextInput` 自动持有 **EditLease**（并发 AI Agent 写冲突受保护），焦点切换至其他节点或 `Blur` 后释放租约
- [ ] 单元测试验证：`SetValue` + `Click`、复选框 `Click`、审批按钮 `Click` 与非法/无绑定辅助动作均按预期推进 **Revision**、写入 **Action Log** 或返回明确错误

## 门禁清单

- [ ] `cargo fmt --all -- --check`
- [ ] 本机、Linux（`x86_64-unknown-linux-gnu`）与 Windows（`x86_64-pc-windows-msvc`）三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] `cargo test --workspace --locked` 且新增与修改生产源文件严格 ≤ 500 行

## Comments
