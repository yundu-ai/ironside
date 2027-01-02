# 03: Runtime 最小焦点管理与 crossterm 终端宿主（键鼠与 Resize）

**What to build:** 为 `ironside-runtime` 补齐最小焦点状态（类比浏览器 `document.activeElement`）与 `FocusEvent` 分发，并在 `ironside-render-terminal`（或独立终端宿主模块）中接入 `crossterm` 实现真实 TTY 宿主，将键盘、鼠标点击（经 `Hit Test` 定位目标 `WidgetId`）与终端 Resize 事件接入 `Runtime` 闭环并刷新输出到终端。

**Blocked by:** 02, POC-2 #03（依赖 `LayoutTree::hit_test`）

**Status:** done

- [x] `Runtime` 补齐最小焦点管理：`focused_widget(&self) -> Option<WidgetId>`、`set_focus(&mut self, target: Option<WidgetId>)`（变更焦点时自动向原焦点派发 `FocusEvent { focused: false }`、向新焦点派发 `FocusEvent { focused: true }`；焦点 Widget 被卸载时自动清空焦点）
- [x] 支持将无显式目标的键盘输入路由至当前 `focused_widget`，并支持按组件顺序/显式可聚焦列表执行 `Tab` 焦点轮转
- [x] 在 `ironside-render-terminal` 新增基于 `crossterm` 的终端宿主子模块：
  - 负责进入/退出 raw mode 与备用屏幕、启用/关闭鼠标捕获（用 RAII `Drop` 守卫确保即使 panic 也恢复用户终端状态！）；
  - 将 `crossterm` 键盘事件映射为 `ironside_runtime::KeyboardEvent`、鼠标左键点击 `(col, row)` 经 `LayoutTree::hit_test` 映射为 `PointerEvent`（并切换焦点）、终端 `Resize(cols, rows)` 触发重新布局与 `TerminalRenderer::resize` 重绘；
  - 将纯映射逻辑与真实 TTY I/O 分离，保证事件映射与帧循环可在无 TTY 环境下做单元测试
- [x] 集成测试（无真实 TTY）覆盖：焦点切换与卸载清理、`Tab` 焦点轮转、点击坐标命中自动聚焦、键盘输入路由到聚焦节点、Resize 后重新布局与重绘

## Comments

- 已完成实现并通过 9 项新增测试（`focus_management.rs` 4 项、`terminal_host.rs` 3 项、`host.rs` 2 项；全 workspace 168 passed，clippy `-D warnings` 0 警告）。
