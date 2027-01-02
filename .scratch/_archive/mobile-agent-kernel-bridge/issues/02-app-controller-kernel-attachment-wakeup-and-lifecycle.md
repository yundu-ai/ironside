# 02: AppController 接入 Agent Kernel、异步重绘唤醒与前后台 EditLease 安全回收

**What to build:** 将 `crates/ui/src/app_controller.rs` 模块化拆分为 `crates/ui/src/app_controller/{mod,kernel,input,tests}.rs`，在 100% 向后兼容既有纯 **Component** 应用（`AppController::start`）的前提下，升级 **AppController** 为可附着 **Agent Kernel**（`KernelHandle` / `KernelSurface` / `KernelSurfaceSync`）的移动端投影面：补齐软键盘/IME 文本输入与触摸映射、带合并防抖的线程安全后台 `RedrawCallback`、切后台即时释放 **EditLease** 与 GPU **Surface**、切前台 `sync_now()` 零陈旧帧恢复以及析构安全退订。

**Blocked by:** `01: SemanticSurface 移动端触控度量、EditLease 批量释放与焦点清理基础`

**Status:** done

## 任务清单

- [x] 将 `crates/ui/src/app_controller.rs`（当前 224 行）拆分为 `crates/ui/src/app_controller/{mod,kernel,input,tests}.rs`，确保全部生产文件 ≤ 500 行，并在 `crates/ui/src/lib.rs` 保留现有重导出同时导出 `RedrawCallback`
- [x] 在 `app_controller/kernel.rs` 实现 `KernelAttachment` 与 `AppController::start_with_kernel(kernel, actor, metrics, overrides)`：
  - 通过 `KernelSurface::attach` 挂载 **Semantic Tree** 投影并构建 `DesktopApp`；启动时**不**自动调用 `focus_next()`，避免移动端未点击输入框即抢占 **EditLease**
  - 维护 `is_paused: Arc<AtomicBool>` 与 `wake_pending: Arc<AtomicBool>` 共享原子状态
  - 支持在 `start_with_kernel` 之前或之后注册 `RedrawCallback`，挂载内核时自动绑定 `KernelSurfaceSync::bind_wakeup`
- [x] 实现线程安全重绘回调 `set_redraw_callback<F: Fn() + Send + Sync + 'static>` 与 `clear_redraw_callback()`：
  - 通过 `KernelSurfaceSync::bind_wakeup` 监听后台 **Revision** 变更与新 **Approval** 到达
  - 仅在 `!is_paused && !wake_pending.swap(true, Ordering::SeqCst)` 时调用宿主回调，防止高频 Agent 写入淹没主线程并在 `Paused` 态屏蔽冗余唤醒
  - 替换或清空回调前先 `drop(KernelSubscription)`，确保工作线程在途回调全部返回后再释放旧闭包
- [x] 在 `app_controller/input.rs` 完善移动端触摸与软键盘/IME 翻译：
  - 保持既有 `on_touch(TouchPhase, physical_x, physical_y)` 与 `on_key(Key, KeyModifiers)` 兼容
  - 新增 `on_text_input(&mut self, text: &str) -> bool`（过滤空串与纯控制字符，映射为 `Key::Character` 驱动 `SemanticTextInput` 草稿更新与 **EditLease** 续约）、`focus_next()` 与 `clear_focus()`
- [x] 实现前后台生命周期与同步渲染闭环：
  - 新增 `sync_if_dirty(&mut self) -> bool`、`sync_now(&mut self) -> bool`（清零 `wake_pending`、同步快照并执行 `app.flush_external_updates()`）
  - `render_frame()` 在 `Active` 态渲染前自动执行 `sync_if_dirty()`，杜绝陈旧帧
  - `detach_surface()` 与语义别名 `on_background()` 执行 5 步安全回收：置 `is_paused = true` → `app.clear_focus()` → `sync.release_active_leases()` → 丢弃 GPU `RenderBackend` 与 `touch_active` → 迁入 `Paused`（保留 `KernelHandle` 连接与会话）
  - `resume_headless_surface` / `resume_surface` 重建 **Surface** 后清零 `is_paused`/`wake_pending`，自动调用 `sync_now()` + `request_redraw()`
  - 暴露 `kernel_handle()`、`kernel_revision()`、`pending_approvals()` 与 `decide_approval(...)`
  - 为 `AppController` 实现 `Drop`：先 `drop(KernelSubscription)` 静默退订，再调用 `release_active_leases()`
- [x] 在 `app_controller/tests.rs` 编写单元测试覆盖：纯 `Component` 模式回归、`start_with_kernel` 焦点与租约申请/续约/失焦释放、突发变更下的唤醒合并与后台静默、切后台租约归零与前台 `sync_now()` 追平、`Drop` 自动清租约

## 涉及文件

- `crates/ui/src/app_controller/{mod,kernel,input,tests}.rs`（替换原 `app_controller.rs`）
- `crates/ui/src/lib.rs`（导出 `RedrawCallback`）

## 验收标准

- 全部新建与改动生产源文件严格 ≤ 500 行，无残留原单文件 `crates/ui/src/app_controller.rs`
- `cargo fmt --all -- --check`、三目标 `clippy --workspace --all-targets --locked -- -D warnings` 与 `cargo test -p ironside-ui --locked` 全绿通过

## Comments

- `AppController` 保持 `!Send`（严格 UI 主线程亲和）；仅 `RedrawCallback`、`is_paused` 与 `wake_pending` 跨线程共享。
