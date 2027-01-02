# 03: 移动端 C-FFI 内核桥接扩展与回调生命周期安全契约

**What to build:** 将 `crates/ui/src/mobile_bridge.rs` 模块化拆分为 `crates/ui/src/mobile_bridge/{mod,lifecycle_ffi,input_ffi,kernel_ffi,tests}.rs`，在 100% 保持 POC-5 既有 C-FFI ABI 兼容性的基础上，导出面向 **Agent Kernel** 的移动端安全 C-FFI 边界：支持挂载 `TodoKernelApp` 与任意自定义无头内核句柄、注册带显式释放契约的线程安全重绘回调（零 UAF）、查询/裁决待处理 **Approval**、前后台同步以及严格空指针与 UTF-8 边界校验。

**Blocked by:** `02: AppController 接入 Agent Kernel、异步重绘唤醒与前后台 EditLease 安全回收`

**Status:** done

## 任务清单

- [x] 将 `crates/ui/src/mobile_bridge.rs`（当前 275 行）拆分为 `crates/ui/src/mobile_bridge/{mod,lifecycle_ffi,input_ffi,kernel_ffi,tests}.rs`，确保全部生产文件严格 ≤ 500 行，并在 `mod.rs` 保留所有既有公开映射函数与 POC-5 `extern "C"` 符号导出路径
- [x] 在 `mobile_bridge/mod.rs` 为 `IronsideAppHandle` 增加安全 Rust 装配入口：
  - `pub fn from_controller(controller: AppController) -> *mut Self`（供任意自定义 **KernelApp**、JNI/N-API 胶水及端到端测试复用）
  - `pub fn kernel_handle(&self) -> Option<KernelHandle>`（支持进程内 MCP/CLI/HTTP Agent 适配器共享同一内核实例）
- [x] 在 `mobile_bridge/lifecycle_ffi.rs` 新增并完善生命周期 FFI：
  - `ironside_app_create_todo_kernel() -> *mut IronsideAppHandle`：挂载 `TodoKernelApp::with_sample_items()` 与 `todo_default_kernel_config()`，以 `Actor::human("mobile-user").with_session("mobile")`、`SemanticRenderMetrics::mobile()` 和 `todo_view_overrides()` 附着 **AppController**
  - `ironside_app_sync_if_dirty(handle) -> i32`（`1` 已同步变更、`0` 无变化、`-1` 空句柄）
  - `ironside_app_on_background(handle) -> i32`（与 `ironside_app_detach_surface` 一致触发失焦、**EditLease** 批量释放与 GPU **Surface** 回收）
  - 保障 `ironside_app_destroy(handle)` 严格按「先丢弃 `KernelSubscription` 静默在途回调 → 再释放活跃 **EditLease** → 再执行 `release_fn(user_data)` → 释放句柄」顺序清理
- [x] 在 `mobile_bridge/kernel_ffi.rs` 实现线程安全重绘回调与审批查询/裁决 FFI：
  - 定义 `IronsideRedrawCallback = extern "C" fn(*mut c_void)` 与 `IronsideUserDataRelease = extern "C" fn(*mut c_void)`，通过内部 `FfiCallbackGuard`（`Send + Sync`）确保 `Drop` 时至多且精确调用一次 `release_fn`
  - `ironside_app_set_redraw_callback(handle, callback: Option<IronsideRedrawCallback>, user_data: *mut c_void, release_fn: Option<IronsideUserDataRelease>) -> i32`：在 `# Safety` 文档明确禁止回调内同步阻塞 UI 线程或重入任意 `ironside_app_*` FFI；`callback == None` 时注销旧回调并静默释放旧 `user_data`
  - `ironside_app_revision(handle) -> i64`（返回当前 **Revision**；空句柄或纯 `Component` 模式返回 `-1`）
  - `ironside_app_pending_approval_count(handle) -> i32`
  - `ironside_app_pending_approvals_json(handle) -> *mut c_char`（`CString::into_raw` 导出 UTF-8 JSON 数组；出错或空句柄返回 `NULL`）与 `ironside_string_free(ptr: *mut c_char)`（空指针安全 no-op）
  - `ironside_app_decide_approval(handle, approval_id: u64, approve: i32, reason_utf8: *const u8, reason_len: usize) -> i32`（`0` 成功、`-1` 参数/UTF-8 非法或未附着内核、`-2` 审批单不存在/非挂起/陈旧）
- [x] 完善 `mobile_bridge/input_ffi.rs`：保持 `ironside_app_on_touch`、`ironside_app_on_key_utf8`（转发至 `on_text_input`）、`ironside_app_on_key_special` 完整覆盖软键盘 UTF-8/退格/Enter 提交，并将 `#[allow(unsafe_code)]` 严格限定在 `extern "C"` 边界函数上
- [x] 在 `mobile_bridge/tests.rs` 编写单元测试覆盖：全接口空指针防御、非法 UTF-8 切片拦截、回调注册/替换/注销/销毁时 `release_fn` 精确触发一次（零泄漏、零二次释放）、审批 JSON 解析与批准/拒绝错误码回归

## 涉及文件

- `crates/ui/src/mobile_bridge/{mod,lifecycle_ffi,input_ffi,kernel_ffi,tests}.rs`（替换原 `mobile_bridge.rs`）

## 验收标准

- 全部生产源文件严格 ≤ 500 行，无残留原单文件 `crates/ui/src/mobile_bridge.rs`
- 既有 `app_controller_mobile` POC-5 C-FFI 契约用例零改动通过
- `cargo fmt --all -- --check`、三目标 `clippy --workspace --all-targets --locked -- -D warnings` 与 `cargo test -p ironside-ui --locked` 全绿通过

## Comments

- 本 Issue 不修改 `crates/ui/Cargo.toml` 的依赖拓扑或 `crate-type`；新增 FFI 符号将在 Issue 04 同步写入 `IronsideBridge.h` 并由符号一致性检查守卫。
