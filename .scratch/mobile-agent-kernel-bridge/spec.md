# 移动端 AppController 接入 Agent Kernel 与三端真机验收闭环（阶段 3B）

**Status:** done

---

## 问题陈述

POC-5 已按 `ADR-0011` 在 `crates/ui/src/app_controller.rs` 建立了面向 Android / iOS / HarmonyOS 原生应用壳的 7 动作 **AppController** 与 C-FFI / 三端薄壳模板；阶段 1 已按 `ADR-0013`、`ADR-0014` 完成了无头确定性 **Agent Kernel**、统一 **Semantic Tree**、桌面 `WinitHost` 与终端 `TerminalHost` 的双端人机协同闭环（`KernelSurface` + `KernelSurfaceSync::bind_wakeup`）。但审视现有移动端链路，仍存在四类关键缺口导致移动端尚未成为 **Agent Kernel** 的一等投影面：

1. **`AppController` 仅支持本地纯 `Component`，尚未接入 `Agent Kernel`**：当前 `AppController`（224 行）仅暴露 `start<C: Component>`，无法附着 `KernelHandle` / `KernelSurface` / `KernelSurfaceSync`，既不能将移动端触摸与软键盘输入映射为带人类 **Actor** 归因的类型化 **Action**，也无法接收来自后台 `ironside-agent-kernel` 工作线程的 **Revision** 变更与 **Approval** 到达唤醒。
2. **前后台切换缺少 `EditLease` 安全回收与前台强同步**：当前 `AppController::detach_surface` 仅丢弃 GPU `RenderBackend` 并转入 `Paused`，既未清理 **Runtime** 焦点（`DesktopApp` 尚无 `clear_focus`），也未通知 `KernelSurfaceSync` 释放当前移动会话持有的活跃 **EditLease**——一旦用户在聚焦输入框时切入后台，会产生僵尸租约阻塞外部 AI Agent 写入；切回前台 `resume_*` 时亦未自动拉取最新 **Revision**（`sync_now()`），易呈现陈旧帧。
3. **C-FFI 与三端原生薄壳缺少内核挂接、异步重绘回调与审批边界**：`crates/ui/src/mobile_bridge.rs`（275 行）仅导出纯 `TodoApp` 构造与同步触摸/渲染接口，尚无挂载 `TodoKernelApp`、注册跨线程安全重绘回调（`RedrawCallback` + `user_data` 释放契约）、查询待处理 **Approval** 与提交批准/拒绝裁决的 FFI 能力；`platform-shells/{ios,android,harmonyos}/` 薄壳模板也未示范如何在主线程安全承接后台重绘唤醒。
4. **缺少三端环境自检脚本与离线 3× 移动端人机协同端到端 Seam**：当前 `crates/ui/tests/app_controller_mobile.rs` 仅验证本地 `TodoState` 闭环，尚未覆盖外部 MCP/CLI Agent 与移动端 **AppController** 的协同、**EditLease** 冲突与后台自动回收、高风险删除 **Approval** 画布点击裁决，也缺少诚实区分离线自动化项与真机/SDK 手工验收项的一键自检工具。

## 解决方案

在严格遵守十一包五层单向依赖（第 4 层零横向依赖）与单文件 ≤ 500 行红线的前提下，分四条主线完成阶段 3B：

1. **补齐 `SemanticSurface` 移动端触控度量与租约/焦点基础（第 3 层 `crates/engine` + 第 5 层 `crates/ui`）**：在 `SemanticRenderMetrics` 新增 `mobile()` 触控尺寸预设（≥ 44pt 行高），在 `SemanticViewContext` / `KernelSurfaceSync` 暴露活跃 **EditLease** 批量释放、待审批查询与裁决辅助，并在 `DesktopApp` 补齐 `clear_focus()` 以确保失焦事件确定触发。
2. **升级并模块化 `AppController`（`crates/ui/src/app_controller/{mod,kernel,input,tests}.rs`）**：保持既有 `start<C: Component>` 100% 向后兼容，新增 `start_with_kernel` 附着 `KernelHandle`；通过 `KernelSurfaceSync::bind_wakeup` 与线程安全 `RedrawCallback`（含合并防抖与后台静默）驱动主线程 `sync_if_dirty()` + `render_frame()`；在切后台（`on_background` / `detach_surface`）立即清焦点、释放全部活跃 **EditLease** 并回收 GPU **Surface** 同时保留 `KernelHandle` 会话，在切前台（`resume_*`）自动执行 `sync_now()` 并全量重绘。
3. **升级并模块化 C-FFI 与三端原生薄壳（`crates/ui/src/mobile_bridge/` + `platform-shells/`）**：导出 `ironside_app_create_todo_kernel`、带显式释放契约的 `ironside_app_set_redraw_callback`、`ironside_app_sync_if_dirty`、`ironside_app_revision` 及 **Approval** JSON 查询/裁决 FFI；同步更新 iOS（Swift/UIKit + `IronsideBridge.h`）、Android（Kotlin + JNI 边界）与 HarmonyOS（ArkTS `XComponent` + N-API 边界）薄壳模板。
4. **落地离线 3× 无头 GPU 端到端测试 Seam 与三端环境自检套件**：复用 3× 手机分辨率（`1170×2532`）无头 **GPU Renderer** 画布直连内存双工 MCP/CLI Agent，跑通完整移动端人机协同与前后台闭环；新增 `platform-shells/README.md` 与 `platform-shells/scripts/check-mobile-env.sh`，如实分层校验本机离线项、条件交叉编译项与真机/SDK 手工验收项。

## User Stories

### 移动端内核协同与输入

1. 作为移动应用开发者，我希望既可以继续通过 `AppController::start` 运行既有纯 **Component** 应用（零破坏升级），也可以通过 `AppController::start_with_kernel` 将 **AppController** 直接附着到 **Agent Kernel**（`KernelHandle`），以便共享同一份无头 **KernelApp** 业务逻辑。
2. 作为手机用户，我希望点击输入框并通过系统软键盘/IME 提交 UTF-8 文本、退格与回车时，操作自动归因为移动端人类 **Actor**（如 `Actor::human("mobile-user").with_session("mobile")`）的类型化 **Action**，且输入聚焦期间自动持有并续约软性 **EditLease**，防止并发 AI Agent 覆盖我正在输入的内容。
3. 作为手机用户，我希望当外部 MCP/CLI AI Agent 在后台修改待办或发起高风险删除触发 **Approval** 时，移动端界面能被自动唤醒并在主线程同步重绘原生审批面板，让我通过单指点击 `[批准]` 或 `[拒绝]` 即刻完成裁决。

### 前后台生命周期与租约安全

4. 作为手机用户与协作 Agent，我希望应用切入后台或锁屏（`on_background` / `detach_surface`）释放 GPU **Surface** 时，当前聚焦输入框持有的 **EditLease** 被立即可靠释放且 **KernelHandle** 会话保持不断线，以便后台期间外部 Agent 不会被僵尸租约阻塞。
5. 作为手机用户，我希望将应用重新切回前台并重建 **Surface**（`resume_*`）时，**AppController** 自动拉取最新 **Revision**（`sync_now()`）并渲染首帧，保证所见画面与内核状态完全一致，绝不闪烁陈旧帧。
6. 作为框架维护者，我希望 **AppController** 析构或 C-FFI 调用 `ironside_app_destroy` 时先静默退订内核事件再清理租约与回调用户态指针，确保零僵尸租约、零内存泄漏且绝不出现 UAF。

### 三端原生薄壳与 FFI 契约

7. 作为 iOS / Android / HarmonyOS 集成开发者，我希望 C-FFI 明确定义 `RedrawCallback` 的线程安全契约、可选 `user_data` 释放钩子与 **Approval** JSON 查询/裁决接口，以便原生壳只需薄层异步转发到系统主线程即可驱动重绘或弹出原生审批提示。
8. 作为三端薄壳维护者，我希望 `platform-shells/{ios,android,harmonyos}/` 模板与头文件同频更新，完整示范 `DispatchQueue.main.async`（iOS）、`Handler(Looper.getMainLooper()).post`（Android JNI）与 `napi_call_threadsafe_function(..., napi_tsfn_nonblocking)`（HarmonyOS N-API）的防死锁主线程调度模式。

### 离线测试 Seam 与真机自检

9. 作为框架开发者，我希望在无真机与移动 SDK 的开发机和 CI 上，利用 3× 无头 GPU 画布 + 内存双工 MCP/CLI 测试 Seam 端到端验证人机协同、审批像素变化、点击命中、后台租约释放与前台追平。
10. 作为发布与 QA 工程师，我希望运行一条环境自检脚本即可清晰看到本机离线自动化校验结果、已安装交叉工具链的条件编译状态以及真机/SDK 就绪后的手工验收清单，不混淆未实测项。

## 实现决策

### 1. 五层依赖边界与各包改动范围

严格遵循 `.agents/rules/ironside-architecture.md` 的五层单向依赖，不新增任何外部重依赖：

- **第 3 层 `crates/engine`**：仅扩展 `semantic_surface/`——新增 `SemanticRenderMetrics::mobile()`（`padding: 12.0, gap: 10.0, row_height: 44.0, input_height: 48.0, button_min_width: 88.0, font_size: 16.0, title_font_size: 22.0, corner_radius: 8.0`），在 `SemanticViewContext` 新增 `release_active_leases(&self) -> usize`（同时释放 `focused_key` 与 `snapshot.active_leases` 中 `holder == self.actor` 的全部租约），并在 `KernelSurfaceSync` 暴露 `actor()`、`kernel()`、`pending_approvals()`、`decide_approval(...)` 与 `release_active_leases()`。因当前 `semantic_surface/mod.rs` 已达 412 行，拆分 `context.rs` 以确保全部文件 ≤ 350 行。
- **第 4 层零变动、零横向依赖**：`crates/platform`、`crates/render-gpu`、`crates/render-terminal`、`crates/plugins`、`crates/protocol` 维持现有边界不变（注：若后续决策纳入原生裸指针 `SurfaceTargetUnsafe` 实机挂载，则仅在 `crates/render-gpu` 新增最小受控方法，见待确认决策点 1）。
- **第 5 层 `crates/ui`**：在 `desktop_host/mod.rs` 新增 `DesktopApp::clear_focus(&mut self) -> bool`；将 `app_controller.rs` 与 `mobile_bridge.rs` 分别拆分为子目录模块承载内核附着与 C-FFI 扩展；不修改任何第 1–2 层包。

### 2. `AppController` 双模式状态机、输入映射与前后台 `EditLease` 回收

- **100% 向后兼容纯 `Component` 模式**：保留既有 `AppController::start<C: Component>` 及其默认 `focus_next()` 行为，既有 `app_controller_mobile` 回归用例零改动通过。
- **新增 `Agent Kernel` 附着模式**：
  ```rust
  pub type RedrawCallback = Arc<dyn Fn() + Send + Sync + 'static>;

  impl AppController {
      pub fn start_with_kernel(
          &mut self,
          kernel: KernelHandle,
          actor: Actor,
          metrics: SemanticRenderMetrics,
          overrides: ViewOverrideRegistry,
      );
      pub fn set_redraw_callback<F>(&mut self, callback: F)
      where
          F: Fn() + Send + Sync + 'static;
      pub fn clear_redraw_callback(&mut self);
      pub fn sync_if_dirty(&mut self) -> bool;
      pub fn sync_now(&mut self) -> bool;
      pub fn on_text_input(&mut self, text: &str) -> bool;
      pub fn on_background(&mut self); // 语义别名，委托至 detach_surface()
      pub fn kernel_handle(&self) -> Option<&KernelHandle>;
      pub fn kernel_revision(&self) -> Option<Revision>;
      pub fn pending_approvals(&self) -> Vec<ApprovalRecord>;
      pub fn decide_approval(
          &mut self,
          id: ApprovalId,
          decision: ApprovalDecision,
      ) -> Result<ApprovalResolution, ActionError>;
  }
  ```
- **启动不抢占输入焦点**：`start_with_kernel` 挂载 `KernelSurface::attach(...)` 后**不**自动调用 `focus_next()`，符合移动端初始软键盘收起体验，也避免应用刚启动尚未交互就持有 `todo/input` 的 **EditLease** 误拦外部 Agent。用户单指点击 `SemanticTextInput` 后由 `DesktopApp::handle_physical_click` 聚焦并申请租约；点击其他区域或按钮失焦时自动释放租约；`on_text_input` / `on_key`（UTF-8 字符、`Key::Backspace`、`Key::Enter`）经 `SemanticTextInput` 自动续约并翻译为类型化 **Action**。
- **切后台 `on_background` / `detach_surface` 确定性清理（5 步原子收口）**：
  1. 将共享 `is_paused: Arc<AtomicBool>` 置为 `true`（暂停无画布期间的冗余 GPU 重绘回调，但 `KernelSurfaceSync` 仍持续置 `dirty = true`）；
  2. 调用 `app.clear_focus()` 向当前聚焦 **Widget** 派发 `FocusEvent { focused: false }`；
  3. 若已附着内核，兜底调用 `sync.release_active_leases()` 确保当前人类 **Actor** 名下全部 **EditLease** 立即归零；
  4. 释放 GPU `RenderBackend`（`self.backend = None`）、重置 `touch_active = false`，完整保留 `KernelHandle`、`KernelSurfaceSync`、`KernelSubscription` 与本地状态；
  5. 状态迁入 `AppLifecycleState::Paused`。
- **切前台 `resume_headless_surface` / `resume_surface` 零陈旧帧恢复**：
  1. 重建 GPU `RenderBackend` 并执行 `handle_resize`；
  2. 将 `is_paused` 与 `wake_pending` 归零，状态迁回 `AppLifecycleState::Active`；
  3. 自动调用 `sync.sync_now()` + `app.flush_external_updates()` + `app.request_redraw()`，确保后台期间外部 Agent 提交的全部 **Revision** 与新挂起 **Approval** 在恢复后首帧即刻呈现。
- **`render_frame()` 自动防陈旧**：在 `Active` 态渲染前若已附着内核，自动执行一次 `self.sync_if_dirty()`，即使宿主仅靠 VSync / `CADisplayLink` 调用 `render_frame()` 也能及时反映外部变更。
- **`Drop` 安全收口**：析构 `AppController` 时严格按「先 `drop(KernelSubscription)` 静默等待工作线程完成在途回调 → 再 `release_active_leases()` → 最后销毁 `RenderBackend` 与 `DesktopApp`」顺序执行。

#### 生命周期状态与资源/租约转换矩阵

| 生命周期状态 / 转换 | GPU **Surface** | `KernelHandle` 会话 | 活跃 **EditLease** | 后台 `RedrawCallback` | **Revision** 同步策略 |
| ------------------- | --------------- | ------------------- | ------------------ | --------------------- | --------------------- |
| `Uninitialized` | 无 | 无 | 无 | 仅缓存待绑定 | 无 |
| `start_with_kernel` → `StartedNoSurface` | 无 | 已挂载（不抢占焦点） | 无 | 已绑定（可先接收或待激活） | 挂载时拉取初始快照 |
| `attach_*` → `Active` | 已创建并配置 | 保持连接 | 聚焦输入框时申请/续约，失焦释放 | `is_paused=false`，合并唤醒主线程 | `sync_if_dirty()` / `render_frame()` 自动同步 |
| `on_background` / `detach_surface` → `Paused` | 立即销毁释放 | 保持连接与订阅 | 立即清焦点并批量释放（归零） | `is_paused=true`，屏蔽冗余重绘唤醒 | `dirty` 持续标记，暂不重绘 |
| `resume_*` → `Active` | 重新创建配置 | 保持连接 | 按用户后续交互重新申请 | `is_paused=false`、`wake_pending=false` | 强制 `sync_now()` + `flush_external_updates()` + 首帧全量重绘 |
| `Drop` / `ironside_app_destroy` | 销毁 | 退订后释放句柄 | 兜底全部释放 | 先 `drop(KernelSubscription)` 静默，再调 `release_fn` | 无 |

### 3. 后台重绘唤醒（`RedrawCallback`）与跨线程 C-FFI 生命周期安全契约

- **线程模型硬边界**：`AppController` 持有 `!Send` 的 `Signal` / `Runtime` / `GpuRenderer`，严格限定在宿主 UI 主线程访问；而 `KernelSurfaceSync::bind_wakeup` 的闭包在 `ironside-agent-kernel` 后台工作线程执行。
- **防死锁法则**：`crates/kernel/src/handle.rs` 在 `KernelCommand::Dispatch` 中先执行 `notify_if_changed` 再唤醒调用方 `ResponseSlot`。若 UI 线程正在阻塞等待 `dispatch(...).wait()` 而重绘回调反向同步阻塞等待 UI 线程（如 iOS `DispatchQueue.main.sync`），将立即死锁。因此所有平台重绘回调**必须严格非阻塞异步投递主线程**，且严禁在回调体内同步调用任何 `ironside_app_*` FFI。
- **唤醒合并（Coalescing）防消息风暴**：通过共享 `wake_pending: Arc<AtomicBool>` 实现无丢失合并——工作线程仅在 `!is_paused && !wake_pending.swap(true, SeqCst)` 时触发 `RedrawCallback`；UI 线程在 `sync_if_dirty()` / `sync_now()` 中先执行 `wake_pending.store(false, SeqCst)` 再消费 `dirty.swap(false, SeqCst)`，确保高频 Agent 突发写入只产生必要的主线程调度且零丢失更新。
- **C-FFI `user_data` 零 UAF 静默释放机制**：
  - `KernelSubscription::drop` 与 `notify_if_changed` 共享同一把 `subscribers: Arc<Mutex<...>>` 锁。
  - 在 `ironside_app_set_redraw_callback` 替换/注销（`callback == NULL`）或 `ironside_app_destroy` 时，Rust 侧**先**丢弃旧 `KernelSubscription`（保证所有在途 `callback(user_data)` 已返回且永不再被调用），**后**按需调用 `release_fn(user_data)` 精确释放一次宿主上下文（Swift `Unmanaged.release()`、Android `DeleteGlobalRef`、HarmonyOS `napi_release_threadsafe_function`）。
  - 宿主主线程异步队列中已入队的陈旧任务须通过弱引用或存活标记（如 Swift `weak self` + `guard let handle = self.appHandle`）跳过已销毁句柄。

### 4. 移动端 C-FFI 扩展与三端原生薄壳同步策略

在 100% 保留 POC-5 全部既有 `extern "C"` 符号（`ironside_app_create_todo` 等）的基础上，新增以下稳定 C-FFI 契约并同步写入 `platform-shells/ios/IronsideBridge.h`：

```c
typedef void (*IronsideRedrawCallback)(void *user_data);
typedef void (*IronsideUserDataRelease)(void *user_data);

IronsideAppHandle *ironside_app_create_todo_kernel(void);
int32_t ironside_app_set_redraw_callback(
    IronsideAppHandle *handle,
    IronsideRedrawCallback callback,
    void *user_data,
    IronsideUserDataRelease release_fn
);
int32_t ironside_app_sync_if_dirty(IronsideAppHandle *handle);
int64_t ironside_app_revision(const IronsideAppHandle *handle);
int32_t ironside_app_on_background(IronsideAppHandle *handle);
int32_t ironside_app_pending_approval_count(const IronsideAppHandle *handle);
char *ironside_app_pending_approvals_json(const IronsideAppHandle *handle);
int32_t ironside_app_decide_approval(
    IronsideAppHandle *handle,
    uint64_t approval_id,
    int32_t approve,
    const uint8_t *reason_utf8,
    size_t reason_len
);
void ironside_string_free(char *ptr);
```

#### C-FFI 返回码与内存所有权约定

| 接口类别 | 返回码 / 返回值语义 | 所有权与并发约束 |
| -------- | ------------------- | ---------------- |
| 构造与销毁 | `create_*` 返回堆分配句柄（`destroy` 释放，空指针 no-op） | 句柄为 UI 主线程独占（`!Send`），禁止跨线程并发传入 |
| 状态/输入/同步/渲染 | `1` 状态变更或已渲染、`0` 无变化/跳过、`-1` 空句柄或参数/UTF-8 非法、`-2` 渲染或内核执行错误 | 所有 UTF-8 指针仅在调用期间借用，不保留外部切片引用 |
| 回调注册 | `set_redraw_callback` 返回 `0` 成功、`-1` 空句柄 | `callback` 在后台线程非阻塞触发；`release_fn` 在退订静默后精确调用一次 |
| 审批 JSON 查询 | `pending_approvals_json` 返回 NUL 结尾 UTF-8 字符串或 `NULL` | 宿主消费完毕后必须调用 `ironside_string_free` 释放 |
| 版本查询 | `revision` 返回 `>= 0` 的单调版本号，`-1` 表示空句柄或非内核模式 | 读取主线程当前同步快照（无跨线程阻塞锁竞争） |

- **通用无头内核挂接**：在 Rust 侧为 `IronsideAppHandle` 提供安全构造 `from_controller(AppController) -> *mut Self` 与 `kernel_handle(&self) -> Option<KernelHandle>`，使任意自定义 **KernelApp**、JNI/N-API 胶水与集成测试均可复用同一套 C-FFI 句柄与外部 MCP/CLI Agent 共享内核实例。
- **三端薄壳同步更新**：
  - **iOS (`platform-shells/ios/`)**：更新 `IronsideBridge.h` 与 `IronsideViewController.swift`——默认演示挂载 `ironside_app_create_todo_kernel`，以 `Unmanaged<RedrawToken>` 注册非阻塞 `DispatchQueue.main.async` 重绘回调并配套 `release_fn`，实现 `UIKeyInput` 软键盘 UTF-8/退格/提交转发，并示范在后台切回前台与收到审批时的主线程 `sync_if_dirty` + `render_frame`。
  - **Android (`platform-shells/android/`)**：更新 `IronsideActivity.kt` 与 `README.md`——补充 `nativeCreateTodoKernel`、`nativeSetRedrawCallback`、`nativeSyncAndRender`、`nativeOnTextInput`、`nativeOnKeySpecial`、`nativePendingApprovalsJson`、`nativeDecideApproval` 外部声明与 `Handler(Looper.getMainLooper()).post` 主线程调度示范，在 `README.md` 明确 JNI `GlobalRef` 生命周期与 `release_fn` 释放规范。
  - **HarmonyOS (`platform-shells/harmonyos/`)**：更新 `IronsidePage.ets` 与 `README.md`——补充 `registerRedrawCallback`、`syncAndRender`、`onTextInput`、`onKeySpecial`、`decideApproval` 调用与 `onPageHide`（释放 **EditLease** + **Surface**）/`onPageShow`（重建 + 同步重绘）闭环，在 `README.md` 明确 N-API `napi_create_threadsafe_function` + `napi_call_threadsafe_function(..., napi_tsfn_nonblocking)` 边界规范。

### 5. 目录拆分与单文件 ≤ 500 行规划

```text
crates/engine/src/semantic_surface/
├── mod.rs                # KernelSurface、SemanticRenderMetrics(::mobile)、常量与 Component 实现（≤ 260 行）
├── context.rs            # SemanticViewContext、ViewOverrideRegistry、KernelSurfaceSync（≤ 280 行）
├── mapper.rs             # 既有语义节点默认映射（不变）
├── media_widgets.rs      # 既有富媒体映射（不变）
└── widgets.rs            # 既有交互 Widget 与 ApprovalPanel（不变）

crates/ui/src/
├── app_controller/
│   ├── mod.rs            # AppLifecycleState、TouchPhase、AppController 状态机与 Drop（≤ 280 行）
│   ├── kernel.rs         # KernelAttachment、RedrawCallback 合并唤醒、租约释放与审批辅助（≤ 260 行）
│   ├── input.rs          # 单指触摸与软键盘/IME 文本输入翻译（≤ 150 行）
│   └── tests.rs          # 状态机、唤醒合并、后台租约回收与析构单测（≤ 280 行）
└── mobile_bridge/
    ├── mod.rs            # IronsideAppHandle、三端触摸/按键映射器与 FFI 重导出（≤ 160 行）
    ├── lifecycle_ffi.rs  # create_todo(_kernel)、state、attach/resize/render/sync/background/destroy（≤ 260 行）
    ├── input_ffi.rs      # on_touch、on_key_utf8、on_key_special（≤ 140 行）
    ├── kernel_ffi.rs     # redraw 回调注册/释放、revision、pending_approvals_json、decide_approval、string_free（≤ 260 行）
    └── tests.rs          # C-FFI 空指针、非 UTF-8、回调精确释放与审批 JSON 单测（≤ 260 行）

platform-shells/
├── README.md             # 三端总览、离线 vs 真机验收分层矩阵与构建说明
├── scripts/
│   └── check-mobile-env.sh  # 一键环境自检（离线门禁 + 头文件符号一致性 + 条件交叉编译检测）
├── ios/                  # IronsideBridge.h / IronsideViewController.swift / README.md
├── android/              # IronsideActivity.kt / README.md
└── harmonyos/            # IronsidePage.ets / README.md
```

### 6. 真机环境自检脚本与诚实分层验收矩阵

`platform-shells/scripts/check-mobile-env.sh` 与 `platform-shells/README.md` 将验证明确划分为三层，绝不伪造“通过”状态：

1. **层 A — 离线自动化门禁（无任何移动 SDK 亦可 100% 运行）**：`cargo fmt --all -- --check`、三目标 `clippy -D warnings`、`cargo test -p ironside-ui --test app_controller_mobile --test app_controller_kernel_e2e`、生产源文件 ≤ 500 行检查、以及 `IronsideBridge.h` 声明符号与 `mobile_bridge/` `#[unsafe(no_mangle)]` 导出符号的自动比对。
2. **层 B — 条件交叉编译检查（按本机实际工具链状态诚实输出 `PASS / SKIP / FAIL`）**：分别探测 iOS（`xcodebuild` + `aarch64-apple-ios-sim`）、Android（`ANDROID_NDK_HOME` + `cargo-ndk` + `aarch64-linux-android`）与 HarmonyOS（`OHOS_NDK_HOME` + `aarch64-unknown-linux-ohos`）；缺失 SDK 时显式标注 `SKIP (SDK 未安装)`，并在文档中如实披露当前 `crates/ui` 为默认 `rlib` 且直接依赖 `winit`（在 OHOS 实机链接前需完成 `cdylib`/`staticlib` 与 `winit` 平台隔离，见待确认决策点 3）。
3. **层 C — 真机 / 模拟器手工验收清单**：覆盖三端原生 `Surface`（`CAMetalLayer` / `ANativeWindow` / `OHNativeWindow`）挂载、60/120Hz 旋转缩放、系统中文 IME 软键盘输入与收起、后台挂起/来电中断后的 **EditLease** 自动释放与前台秒级恢复、以及外部 Agent 触发高风险审批时的原生唤醒与触控裁决体验。

## 测试决策

- **什么构成好测试**：仅通过公开 **AppController**、C-FFI 符号及标准 JSON-RPC 2.0 / MCP / CLI 外部协议边界驱动真实 `AgentKernel<TodoKernelApp>` 与真实无头 **GPU Renderer**，断言可观察的 **Revision**、**EditLease** 列表、**Approval** 状态、重绘回调触发次数与 3× 手机分辨率 RGBA 像素差异；不绕过布局/命中测试直接改写私有状态。
- **已确认测试 Seam**：
  1. **离线 3× 无头 GPU + 内存双工 MCP/CLI Agent 端到端 Seam（`crates/ui/tests/app_controller_kernel_e2e.rs`）**：复用 `app_controller_mobile.rs` 的 `1170×2532`（`scale_factor = 3.0`）无头 Metal/Vulkan 画布，与 `agent_kernel_todo_e2e.rs` 的内存双工 `McpServerAdapter` / `execute_cli` 协同运行，验证以下完整闭环：
     - 移动端单指点击 `todo/input` 聚焦获取 **EditLease** → MCP Agent 写入 `todo/input` 被内核拦截返回 `ERR_LEASE_CONFLICT` → 移动端软键盘输入 UTF-8 + 退格 + Enter 提交 `todo.add`（`Revision(1)`）并断言像素变化；
     - 外部 CLI/MCP Agent 执行 `todo.toggle`（`Revision(2)`）并触发高风险 `todo.delete` 挂起 **Approval** → 验证移动端 `RedrawCallback` 被后台线程唤醒 → 主线程执行 `sync_if_dirty()` + `render_frame()` 渲染出原生 `ApprovalPanel`（验证像素变化且布局树出现 `[批准]`）；
     - 依据布局计算出的物理中心坐标模拟单指 `TouchPhase::Down` 点击 `[批准]` → 内核完成删除提交 `Revision(3)`、审批面板消失、待办项移除且像素变化；
     - 移动端再次点击 `todo/input` 持有 **EditLease** → 调用 `on_background()` / `detach_surface()` → 断言状态进入 `Paused`、GPU 画布释放且内核 `active_leases` 立即为空（零僵尸租约）、`KernelHandle` 仍可读写；
     - 后台期间 MCP Agent 向 `todo/input` 发起 `todo.add` 成功提交 `Revision(4)`（反向印证租约已彻底释放）→ 移动端调用 `resume_headless_surface` → 自动同步至 `Revision(4)` 并渲染新帧，画面像素与内核最新状态 100% 一致。
  2. **C-FFI 安全与生命周期 Seam（`crates/ui/tests/app_controller_mobile.rs` + `mobile_bridge/tests.rs`）**：保留 POC-5 全部既有回归，新增 `ironside_app_create_todo_kernel`、`ironside_app_set_redraw_callback`（验证后台唤醒及替换/注销/销毁时 `release_fn` 精确调用一次）、`ironside_app_pending_approvals_json` + `ironside_string_free`、`ironside_app_decide_approval` 与空指针/非 UTF-8 容错回归。
- **仓库级必跑质量门禁**：`cargo fmt --all -- --check`、本机 + `x86_64-unknown-linux-gnu` + `x86_64-pc-windows-msvc` 三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo build -p ironside-ui --examples --locked`，及全生产文件 ≤ 500 行核查。

## Out of Scope

- 多指手势（缩放/旋转）、惯性滚动物理引擎与下拉刷新
- 完整 IME 组合态（marked text / preedit 下划线、候选词光标选区手柄）；本阶段聚焦已提交 UTF-8 文本、退格与提交键闭环
- 操作系统挂起或杀进程后的远端推送唤醒（APNs / FCM / Push Kit）与跨网络 HTTP/SSE 移动端断线重连封装
- 各应用商店（App Store / Google Play / 华为应用市场）签名打包与 CI 真机农场自动化

## 待用户确认的决策点

请在将 Issue 推进至 `ready-for-agent` 前确认以下四项关键权衡：

1. **阶段 3B 是否同步新增原生裸指针实机 `Surface` FFI（`CAMetalLayer` / `ANativeWindow` / `OHNativeWindow`）？**
   - **推荐（选项 A）**：3B 的 Rust `AppController` 保持通用 `attach_surface(impl Into<SurfaceTarget<'static>>)`，C-FFI 聚焦离线可测的无头与内核协同契约（`ironside_app_attach_headless` / `create_todo_kernel` / `set_redraw_callback` / `approvals`），将 `wgpu::SurfaceTargetUnsafe` 裸指针封装留待真机 SDK 可编译验证时按平台门控补齐，避免编写无法在本机/CI 编译验证的 `unsafe` FFI 盲写代码。
   - **备选（选项 B）**：在 `crates/render-gpu` 增加 `new_with_surface_unsafe`，并在 `mobile_bridge` 通过 `#[cfg(target_os = "...")]` 导出原生指针挂载入口。
2. **切后台期间 `KernelHandle::set_human_attached` 的状态策略**：
   - **推荐（选项 A）**：切后台（`on_background` / `detach_surface`）仅立即释放 **EditLease** 与 GPU **Surface**，保持 `human_attached = true`（因会话仍活跃且可能存在多端协同），使后台期间到达的高风险动作以 `PendingApproval` 排队等待用户回前台裁决。
   - **备选（选项 B）**：单端切后台时将 `human_attached` 置为 `false`，使高风险动作直接按无头策略（如 `AutoReject`）即时失败。
3. **`crates/ui` 的动态/静态库产物类型与 HarmonyOS 下 `winit` 依赖边界**：
   - 当前 `crates/ui/Cargo.toml` 为默认 `rlib` 且无条件依赖 `winit`（OHOS 目标尚无官方 `winit` 后端）。
   - **推荐（选项 A）**：3B 保持 `crates/ui` 依赖拓扑不变，在 `platform-shells/README.md` 与自检脚本中诚实记录该现状；待启动真机打包阶段时再以可选 `desktop` feature 隔离 `winit` 或提供独立 `mobile-ffi` 包装 crate 输出 `staticlib`/`cdylib`。
4. **C-FFI 待审批列表查询格式**：
   - **推荐（选项 A）**：采用 `ironside_app_pending_approvals_json` 返回标准 UTF-8 JSON 数组（直接复用 `ironside-core` `ApprovalRecord` 序列化契约）配 `ironside_string_free`，跨 Swift / Kotlin / ArkTS 零结构体对齐风险且天然兼容字段演进。
   - **备选（选项 B）**：定义固定布局 `#[repr(C)]` 审批记录结构体数组与长度出参。

## 补充说明

- 本规格严格对齐根目录 `GLOSSARY.md`、`ADR-0011`、`ADR-0013`、`ADR-0014` 及 `.agents/rules/ironside-architecture.md`。
- 实施拆分为 5 个顺序垂直切片 Issue，存放在 `.scratch/mobile-agent-kernel-bridge/issues/`：

| 序号 | Issue 文件 | 核心交付 | 前置依赖 |
| ---- | ---------- | -------- | -------- |
| 01 | `01-semantic-surface-mobile-metrics-and-lease-helpers.md` | `SemanticRenderMetrics::mobile()`、活跃租约批量释放、`DesktopApp::clear_focus()` | 无 |
| 02 | `02-app-controller-kernel-attachment-wakeup-and-lifecycle.md` | `app_controller/` 拆分、内核附着、合并唤醒回调、前后台租约回收与 `sync_now()` | 01 |
| 03 | `03-mobile-cffi-kernel-bridge-and-redraw-safety.md` | `mobile_bridge/` 拆分、内核与审批 C-FFI、零 UAF 回调释放契约 | 02 |
| 04 | `04-three-platform-shells-and-device-verification-kit.md` | iOS / Android / HarmonyOS 薄壳同步、`platform-shells/README.md` 与自检脚本 | 03 |
| 05 | `05-mobile-kernel-e2e-seam-and-quality-gates.md` | 3× 无头 GPU + MCP/CLI 端到端闭环、C-FFI 集成回归与全仓门禁收口 | 04 |

## 已批准决策记录（2026-12-16）

维护者已全部按推荐默认值批准进入 `ready-for-agent`：
1. C-FFI 本阶段聚焦离线可测的无头与内核协同契约，原生裸指针 `Surface` 留待真机 SDK 可编译阶段补齐；
2. 切后台释放活跃 **EditLease** 后保持 `human_attached = true`（高风险动作排队等待回前台审批）；
3. `crates/ui` 保持当前 `rlib` 与依赖拓扑不变并在文档/自检脚本中诚实披露，留待真机打包阶段再拆 `desktop` feature 或独立 FFI 包装 crate；
4. 待审批列表 C-FFI 采用 `ironside_app_pending_approvals_json` + `ironside_string_free`。
