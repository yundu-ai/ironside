# 05: 3× 无头移动端人机协同端到端测试 Seam 与全仓质量门禁收口

**What to build:** 复用 `crates/ui/tests/app_controller_mobile.rs` 的 3× 手机分辨率（`1170×2532`）无头 **GPU Renderer** 画布与 `crates/ui/tests/agent_kernel_todo_e2e.rs` 的内存双工 MCP/CLI Agent 模式，落地阶段 3B 的完整端到端回归测试 Seam（`crates/ui/tests/app_controller_kernel_e2e.rs` 与扩展后的 `app_controller_mobile.rs`），并完成全仓格式、三目标 `clippy`、测试、示例构建与单文件 ≤ 500 行收口验证。

**Blocked by:** `04: 三端原生薄壳同步升级与真机环境自检/验收清单`

**Status:** done

## 任务清单

- [x] 保持 `crates/ui/tests/app_controller_mobile.rs` 既有 POC-5 纯 `TodoApp` 与 C-FFI 用例 100% 绿灯，并补充内核 C-FFI 集成回归：
  - 覆盖 `ironside_app_create_todo_kernel` → `ironside_app_attach_headless(1170, 2532, 3.0)` → `ironside_app_set_redraw_callback`（含 `user_data` 与 `release_fn`）→ 后台内核写入触发重绘回调计数递增 → `ironside_app_sync_if_dirty` / `ironside_app_render_frame` → `ironside_app_pending_approvals_json` + `ironside_string_free` → `ironside_app_decide_approval` → `ironside_app_on_background` → `ironside_app_destroy`（断言 `release_fn` 精确调用一次）
- [x] 新增 `crates/ui/tests/app_controller_kernel_e2e.rs`，基于 **3× 无头 GPU 画布（`1170×2532`, `scale_factor = 3.0`）+ 内存双工 MCP/CLI Agent Seam** 跑通全链路闭环：
  1. 挂载 `TodoKernelApp::with_sample_items()` 与 `todo_default_kernel_config()` 到 `AgentKernel` → `KernelHandle`，以 `Actor::human("mobile-user").with_session("mobile")`、`SemanticRenderMetrics::mobile()` 与 `todo_view_overrides()` 调用 `AppController::start_with_kernel`，注册线程安全 `RedrawCallback` 计数器并渲染初始 3× 帧；
  2. 通过布局几何反查 `todo/input` 物理中心坐标，模拟单指 `TouchPhase::Down` 点击聚焦获取 **EditLease**；外部内存双工 `McpServerAdapter` 调用 `todo.add`（`_meta.target = "todo/input"`）被内核拦截返回 `ERR_LEASE_CONFLICT`；
  3. 移动端通过 `on_text_input` 输入 UTF-8 文本 + `on_key(Key::Backspace)` + `on_key(Key::Enter)` 提交 `todo.add`，验证 **EditLease** 续约生效、`Revision(1)` 提交且渲染 RGBA 像素变化；
  4. 外部无头 CLI（`execute_cli`）执行 `todo.toggle` 提交 `Revision(2)`，随后内存双工 MCP Agent 调用高风险 `todo.delete` 触发原生 **Approval**（`PendingApproval`）；
  5. 断言移动端 `RedrawCallback` 收到后台唤醒；主线程执行 `sync_if_dirty()` + `render_frame()`，断言 RGBA 像素变化且布局树出现原生审批面板（含 `[批准]` / `[拒绝]`）；
  6. 按计算出的物理坐标模拟单指 `TouchPhase::Down` 点击 `[批准]` 按钮（经真实 **Hit Test** 路由），断言审批通过、待办删除、内核推进至 `Revision(3)`、审批面板消失且 RGBA 像素再次变化；
  7. 移动端再次单指点击 `todo/input` 持有活跃 **EditLease**，随后调用 `on_background()` / `detach_surface()`：断言进入 `Paused`、GPU **Surface** 释放、内核 `active_leases` 立即归零（零僵尸租约）、`KernelHandle` 保持连接且后台期间屏蔽冗余唤醒；
  8. 后台期间外部 MCP Agent 再次向 `todo/input` 提交 `todo.add` 成功推进至 `Revision(4)`（反向印证租约已彻底释放）；
  9. 移动端调用 `resume_headless_surface(1170, 2532, 3.0)` 切回前台：断言自动拉取 `Revision(4)`（`sync_now()`）并渲染首帧，新帧 RGBA 像素与后台前帧不同且完整呈现后台新增待办（零陈旧帧）。
- [x] 审计 `crates/*/src/**/*.rs` 全部手写生产源文件严格 ≤ 500 行，确认无残留旧单文件 `app_controller.rs` / `mobile_bridge.rs`
- [x] 产出诚实的阶段 3B 验收摘要 `.scratch/mobile-agent-kernel-bridge/report.md`，清晰区分本机/CI 已自动化验证项与待三端真机/SDK 补充实测项

## 涉及文件

- `crates/ui/tests/app_controller_mobile.rs`（保留既有回归并补充内核 C-FFI 用例）
- `crates/ui/tests/app_controller_kernel_e2e.rs`（新增，3× 无头移动端人机协同端到端闭环）
- `.scratch/mobile-agent-kernel-bridge/report.md`（验收汇总）

## 验收标准

以下全仓质量门禁全部 0 错误、0 警告通过：
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings`
- `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`
- `cargo test --workspace --locked`
- `cargo build -p ironside-ui --examples --locked`
- `bash platform-shells/scripts/check-mobile-env.sh`

## Comments

- 本 Issue 不依赖真实移动设备或外部网络；在 Linux CI runner 上借助 Mesa lavapipe 软件 Vulkan 驱动即可与 macOS Metal 本机一致稳定跑通 3× 无头 GPU 闭环测试。
