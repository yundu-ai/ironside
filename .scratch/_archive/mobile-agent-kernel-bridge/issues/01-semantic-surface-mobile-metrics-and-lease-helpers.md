# 01: SemanticSurface 移动端触控度量、EditLease 批量释放与焦点清理基础

**What to build:** 为移动端 **AppController** 安全附着 **Agent Kernel** 补齐第 3 层与窗口无关协调器的最小基础设施：在 `crates/engine/src/semantic_surface/` 新增移动端触控友好度量 `SemanticRenderMetrics::mobile()`，为 `SemanticViewContext` 与 `KernelSurfaceSync` 补齐当前 **Actor** 活跃 **EditLease** 批量释放及待处理 **Approval** 查询/裁决能力（同时拆分 `context.rs` 严守 ≤ 500 行红线），并在 `crates/ui/src/desktop_host/mod.rs` 为 `DesktopApp` 新增 `clear_focus()` 以在切后台时确定派发失焦事件。

**Blocked by:** None

**Status:** done

## 任务清单

- [x] 将 `crates/engine/src/semantic_surface/mod.rs`（当前 412 行）拆分为 `mod.rs`（`SemanticRenderMetrics`、`KernelSurface`、配色常量与 `Component` 实现）与 `context.rs`（`ViewOverrideRegistry`、`SemanticViewContext`、`KernelSurfaceSync`），保证两个文件均 ≤ 350 行且公开重导出路径 100% 不变
- [x] 在 `SemanticRenderMetrics` 新增 `pub const fn mobile() -> Self` 预设：
  - `padding: 12.0`、`gap: 10.0`、`row_height: 44.0`（满足移动端 ≥ 44pt 触控热区）
  - `input_height: 48.0`、`button_min_width: 88.0`、`font_size: 16.0`、`title_font_size: 22.0`、`corner_radius: 8.0`
  - 保持既有 `terminal()` 与 `desktop()` 常量值零改动
- [x] 在 `SemanticViewContext` 新增 `pub fn release_active_leases(&self) -> usize`：
  - 汇总当前 `focused_key` 与 `kernel.snapshot().wait().active_leases` 中所有 `lease.holder == self.actor` 的目标 **SemanticKey**（按集合去重）
  - 逐一调用 `kernel.release_edit_lease(key, self.actor.clone()).wait()`，统计实际释放数量
  - 清空本地 `focused_key` 并执行 `self.sync_from_kernel()`，保证视图边框高亮与内核租约状态完全一致
- [x] 在 `KernelSurfaceSync` 扩展主线程安全辅助方法：
  - `pub fn kernel(&self) -> &KernelHandle` 与 `pub fn actor(&self) -> &Actor`
  - `pub fn pending_approvals(&self) -> Vec<ApprovalRecord>`（返回当前同步快照中的挂起审批列表）
  - `pub fn decide_approval(&self, id: ApprovalId, decision: ApprovalDecision) -> Result<ApprovalResolution, ActionError>`（委托 `KernelHandle::decide_approval` 并在完成后立即 `sync_from_kernel()`）
  - `pub fn release_active_leases(&self) -> usize`（委托 `SemanticViewContext::release_active_leases`）
- [x] 在 `crates/ui/src/desktop_host/mod.rs` 为 `DesktopApp` 新增 `pub fn clear_focus(&mut self) -> bool`：调用 `let _ = self.runtime.set_focus(None)` 并执行 `self.flush_changes()`，确保聚焦中的 `SemanticTextInput` 收到 `FocusEvent { focused: false }`
- [x] 在 `crates/engine/src/semantic_surface/` 补充单元测试，覆盖：
  - `SemanticRenderMetrics::mobile()` 触控尺寸不变量
  - 同一人类 **Actor** 持有单个或多个 **EditLease** 时 `release_active_leases()` 全部精准归零，且绝不误释其他 **Actor** 持有的租约
  - `KernelSurfaceSync::pending_approvals()` 与 `decide_approval()` 驱动真实 `AgentKernel` 完成裁决并推进 **Revision**
- [x] 在 `crates/ui` 补充 `DesktopApp::clear_focus()` 回归测试，验证聚焦 `SemanticTextInput` 触发 blur 后内核活跃租约归零

## 涉及文件

- `crates/engine/src/semantic_surface/mod.rs`（重构拆分，≤ 260 行）
- `crates/engine/src/semantic_surface/context.rs`（新增，≤ 280 行）
- `crates/ui/src/desktop_host/mod.rs`（新增 `clear_focus`，总行数 ≤ 250 行）

## 验收标准

- `crates/engine/src/semantic_surface/` 与 `crates/ui/src/desktop_host/` 全部生产源文件严格 ≤ 500 行
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings` 与 `cargo test -p ironside-engine -p ironside-ui --locked` 全绿通过
- 既有桌面与终端 `semantic_surface_rendering`、`agent_kernel_todo_e2e` 用例零改动通过

## Comments

- 本 Issue 保持五层单向依赖零变动，不新增任何外部依赖，也不修改 `crates/core` 或第 4 层任何 crate。
