# 04: DesktopHost、WinitHost 生命周期接入与 AppController 移动端钩子

**What to build:** 在第 5 层 `crates/ui` 将引擎层无障碍投影/分发器与平台层 AccessKit 适配器装配到 `DesktopApp` 与 `WinitHost`，落实 AccessKit 窗口初始隐藏与焦点同步时序，同时在 `AppController` 暴露平台无关的无障碍导出与动作注入钩子以平滑衔接阶段 3B 移动端（iOS/Android）与鸿蒙原生壳。

**Blocked by:** `02: 引擎层语义几何绑定与无障碍辅助操作统一治理分发`, `03: Platform Host AccessKit 桌面适配层与无窗口双向协议转换`

**Status:** ready-for-agent

## 实现范围

- [ ] 在 `crates/ui/Cargo.toml` 透传可选 feature `a11y-accesskit = ["ironside-platform/a11y-accesskit"]`，保持默认构建零新增依赖；检查 `crates/ui/src/lib.rs` 重导出所需公共无障碍类型
- [ ] 扩展 `crates/ui/src/desktop_host/mod.rs` 中的 `DesktopApp`（超 500 行阈值时将无障碍桥接辅助拆入 `desktop_host/a11y.rs`）：
  - 提供 `DesktopApp::with_kernel_sync(...)`（或 `attach_kernel_sync`）挂载 `KernelSurfaceSync`，按需初始化 `SemanticA11yProjector` 与 `SemanticA11yDispatcher`（默认人类归因 `Actor::human("local-user").with_session("a11y")`）
  - 暴露 `a11y_snapshot(&self) -> Option<A11ySnapshotDto>`、`take_a11y_update(&mut self, force_full: bool) -> Option<AccessibilityTreeUpdate>` 与 `dispatch_a11y_action(&mut self, req: A11yActionRequestDto) -> Result<A11yActionResult, A11yActionError>`，在辅助操作成功后自动同步 **Agent Kernel** 快照、刷新 `Runtime` 与 `LayoutTree` 并标记 `needs_redraw = true`
- [ ] 更新 `crates/ui/src/desktop_host/winit_host.rs`（`#[cfg(feature = "a11y-accesskit")]` 门控隔离，关闭时零额外开销）：
  - 扩展 `DesktopWakeEvent` 增加 `AccessKit(accesskit_winit::Event)` 变体并实现 `From<accesskit_winit::Event>`
  - 在 `WinitRunner::resumed` 中严格按序执行：`Window::default_attributes()...with_visible(false)` → 创建 `GpuRenderer` 与 `DesktopApp`（完成首帧布局）→ 挂载 `WinitAccessKitAdapter` → 调用 `window.set_visible(true)` 显示窗口
  - 在 `window_event` 最顶部第一时间执行 `adapter.process_event(&window, &event)`；在 `user_event` 处理 `InitialTreeRequested`（推送全量 `TreeUpdate`）、`AccessibilityDeactivated`（重置增量基线停推）与 `ActionRequested`（经 `from_accesskit_action` 转入 `DesktopApp::dispatch_a11y_action` 并触发增量推送与重绘）
  - 在键鼠输入、窗口缩放、`ScaleFactorChanged` 与 `DesktopWakeEvent::KernelChanged` 造成布局或语义更新后，于激活态自动调用 `adapter.update_if_active` 仅推送最小增量
- [ ] 扩展 `crates/ui/src/app_controller.rs`（或与阶段 3B 对齐拆分后的 `app_controller/`）预留移动端与鸿蒙无障碍桥接钩子：
  - 若 3B 的 `start_with_kernel` 尚未合入，提供最小 `start_with_kernel_sync`（合入后直接复用 `start_with_kernel` 与前后台 `clear_focus` / `EditLease` 释放链路）
  - 暴露 `export_a11y_snapshot(&self) -> Option<A11ySnapshotDto>`、`take_a11y_update(&mut self) -> Option<A11yTreeUpdateDto>`（含 `live_announcements`）与 `dispatch_a11y_action(&mut self, req: A11yActionRequestDto) -> Result<A11yActionResult, A11yActionError>`，并保持既有 `start`/`on_touch`/`on_key`/`render_frame` API 100% 向后兼容
- [ ] 更新 `crates/ui/examples/todo-agent.rs` 在 `--gpu` 模式下自然挂载无障碍桥接（启用 `a11y-accesskit` 时立即可供 VoiceOver / NVDA / Orca 访问）

## 架构边界与关键文件

- **五层依赖红线**：第 5 层 `crates/ui` 作为唯一装配层组合 `ironside-engine`、`ironside-platform` 与 `winit`；不向第 4 层反漏任何 `AgentKernel` 或 `Runtime` 概念
- **重点锚定文件**：
  - `crates/ui/Cargo.toml`、`crates/ui/src/lib.rs`
  - `crates/ui/src/desktop_host/{mod,winit_host,a11y}.rs`、`crates/ui/src/app_controller.rs`
  - `crates/ui/examples/todo-agent.rs`

## 验收与测试标准

- [ ] 单元测试验证 `DesktopApp` 在键鼠交互、`KernelChanged` 外部变更与 `dispatch_a11y_action` 三种路径下均正确产出最小 `AccessibilityTreeUpdate` 且无空帧推送
- [ ] 单元测试验证 `AppController` 的 `export_a11y_snapshot` / `take_a11y_update` / `dispatch_a11y_action` 在 `Active` 与 `StartedNoSurface` 状态下可完整序列化往返并驱动 **Agent Kernel**
- [ ] 默认特性与 `--features a11y-accesskit` 两种模式均可干净构建 `todo-agent` 与全部示例

## 门禁清单

- [ ] `cargo fmt --all -- --check`
- [ ] 默认特性与 `--features ironside-ui/a11y-accesskit` 下的三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] `cargo build -p ironside-ui --examples --locked` 与 `--features a11y-accesskit` 示例构建通过，且单文件 ≤ 500 行

## Comments
