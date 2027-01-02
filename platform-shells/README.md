# Ironside 移动端原生薄壳总览与三端验收指南（ADR-0011 + 阶段 3B）

本目录收纳面向 **iOS（UIKit / Metal）**、**Android（SurfaceView / JNI）** 与 **HarmonyOS（ArkUI XComponent / N-API）** 的原生薄壳模板，以及一键环境自检脚本 `scripts/check-mobile-env.sh`。三端薄壳遵循统一原则：**零业务逻辑、纯生命周期/输入转发、主线程独占句柄、后台非阻塞重绘唤醒**。

## 1. 三端薄壳与 `AppController` / C-FFI 映射总表

| 宿主事件 / 职责 | `AppController`（Rust） | C-FFI（`IronsideBridge.h`） | iOS（Swift） | Android（Kotlin / JNI） | HarmonyOS（ArkTS / N-API） |
| --------------- | ----------------------- | --------------------------- | ------------ | ----------------------- | -------------------------- |
| 内核挂载启动 | `start_with_kernel` | `ironside_app_create_todo_kernel` | `viewDidLoad` | `onCreate` → `nativeCreateTodoKernel` | `aboutToAppear` → `createTodoKernel` |
| 后台重绘回调 | `set_redraw_callback` | `ironside_app_set_redraw_callback` | `DispatchQueue.main.async` + `Unmanaged` | `Handler(MainLooper).post` + `GlobalRef` | `napi_call_threadsafe_function(nonblocking)` |
| 表面挂载/缩放 | `attach_*` / `resize` | `ironside_app_attach_headless` / `resize` | `viewDidLayoutSubviews` | `surfaceCreated` / `surfaceChanged` | `XComponent` Surface 回调 |
| 单指触摸 | `on_touch` | `ironside_app_on_touch` | `touchesBegan/Moved/Ended/Cancelled` | `onTouchEvent` (`map_android_motion_action`) | `.onTouch` (`map_harmony_touch_type`) |
| 软键盘/IME 输入 | `on_ime_preedit` / `on_text_input` / `handle_backspace` / `handle_submit` | `ironside_app_on_ime_preedit` / `text_input` / `backspace` / `submit` | `UITextInput`（`setMarkedText` / `unmarkText` / `insertText` / `deleteBackward`） | `IronsideSurfaceView` + `BaseInputConnection`（`setComposingText` / `commitText` / `finishComposingText`） | `@kit.IMEKit`（`setPreviewText` / `insertText` / `deleteLeft`）+ `TextInput` 桥接 |
| 原生屏幕阅读器 / A11y | `export_a11y_snapshot` / `dispatch_a11y_action` | `ironside_app_export_a11y_snapshot_json` / `dispatch_a11y_action_json` | `IronsideAccessibility.swift`（`UIAccessibilityElement` + VoiceOver） | `IronsideAccessibilityProvider.kt`（`AccessibilityNodeProvider` + TalkBack） | `exportA11ySnapshotJson` / `dispatchA11yActionJson`（ArkUI A11y 同步） |
| 触觉反馈（Haptics） | `set_haptic_callback` / `trigger_haptic` | `ironside_app_set_haptic_callback` / `trigger_haptic` | `UIImpactFeedbackGenerator` / `UISelectionFeedbackGenerator` / `UINotificationFeedbackGenerator` | `performHapticFeedback`（`HapticFeedbackConstants`） | `registerHapticCallback` / `triggerHaptic`（N-API TSFN） |
| 内核同步与渲染 | `sync_from_kernel_if_dirty` / `render_frame` | `ironside_app_sync_kernel` / `render_frame` | `scheduleRender` / `renderFrameAndSync` | `nativeSyncAndRender` | `syncAndRender` |
| 审批查询与裁决 | `pending_approvals` / `decide_approval` | `ironside_app_pending_approvals_json` + `ironside_string_free` / `decide_approval` | `IronsideControlPlane.pendingApprovals`（`pendingApprovalsJson`）/ `decideApproval` | `queryPendingApprovalsJson` / `submitApprovalDecision` | `queryPendingApprovalsJson` / `submitApprovalDecision` |
| 切后台安全回收 | `on_background` / `detach_surface` | `ironside_app_on_background` / `detach_surface` | `didEnterBackgroundNotification` | `surfaceDestroyed` | `onPageHide` |
| 切前台强同步恢复 | `resume_*` (`sync_now`) | `ironside_app_resume_headless` | `willEnterForegroundNotification` | `surfaceCreated` | `onPageShow` |
| 析构静默释放 | `Drop` | `ironside_app_destroy` | `deinit`（先注销回调再销毁） | `onDestroy`（先清回调再销毁） | `aboutToDisappear` |

## 2. 跨线程防死锁与零 UAF 红线

1. **`AppController` 严格主线程亲和（`!Send`）**：所有 `ironside_app_*` FFI 仅允许在宿主 UI 主线程调用；唯一在后台 `ironside-agent-kernel` 工作线程执行的是 `IronsideRedrawCallback`。
2. **严禁回调内阻塞 UI 线程或重入 FFI**：`KernelHandle` 在完成动作提交前先通知订阅者再唤醒等待中的调用方；若 UI 线程在同步等待内核响应，而后台重绘回调反向同步等待 UI 线程（如 `DispatchQueue.main.sync`），将立即死锁。所有平台必须使用**非阻塞异步派发**。
3. **先退订、后释放 `user_data`**：在替换回调、注销回调（`callback == NULL`）或 `ironside_app_destroy` 时，Rust 严格先 `drop(KernelSubscription)`（确保工作线程中所有在途回调返回且永不再调用），再精确调用一次 `release_fn(user_data)`。
4. **后台 5 步确定性收口**：切后台执行「屏蔽重绘唤醒 → `clear_focus()` → `release_active_leases()`（保持 `human_attached = true` 让高风险动作排队等待回前台审批）→ 释放 GPU `Surface` 保留 `KernelHandle` → `Paused`」。

## 3. 诚实分层验收矩阵

运行一键自检脚本查看本机三层状态（绝不将缺失 SDK 的项伪报为通过）：

```bash
bash platform-shells/scripts/check-mobile-env.sh
# 仅跑静态符号一致性、行数审计与工具链探测（跳过 cargo 编译测试）：
bash platform-shells/scripts/check-mobile-env.sh --skip-cargo
```

### 层 A — 无 SDK 离线自动化校验（本机 / CI 100% 可复现）

- `IronsideBridge.h` 声明符号与 `crates/ui/src/mobile_bridge/*.rs` `#[unsafe(no_mangle)]` 导出符号 100% 集合一致；
- `crates/widget/src/semantic_surface/**/*.rs`、`crates/ui/src/app_controller/*.rs`、`crates/ui/src/mobile_bridge/*.rs` 全部生产源文件严格 ≤ 500 行；
- 3× 手机分辨率（`1170×2532`, `scale_factor = 3.0`）无头 GPU 画布 + 内存双工 MCP/CLI Agent 全闭环端到端测试（`app_controller_kernel_e2e`）与 C-FFI 回归测试（`app_controller_mobile`）全绿。

### 层 B — 本机条件交叉编译检测与真机静态/动态库产物（缺 SDK 时诚实输出 `SKIP`）

- **直接产出 `staticlib` + `cdylib`**：`crates/ui/Cargo.toml` 已声明 `crate-type = ["rlib", "staticlib", "cdylib"]`，执行 `cargo build -p ironside-ui --release` 即可直接生成 `libironside_ui.a` 与 `libironside_ui.so` / `libironside_ui.dylib` 供 Xcode（iOS）、Android NDK（JNI `CMakeLists.txt`）与 HarmonyOS NDK（N-API `CMakeLists.txt`）链接。
- **可选 `desktop-winit` Feature 隔离**：`crates/ui` 已将直接依赖 `winit` 隔离至可选 `desktop-winit` feature（默认开启）；移动端 / OHOS 无桌面宿主的 `AppController` 与 `mobile_bridge` 路径可通过 `cargo build -p ironside-ui --no-default-features --features bitmap,mobile-bridge --release` 编译，避免 `crates/ui` 内直接耦合 `winit`（`ironside-platform` 亦已通过可选 `winit-host` feature 完成零 `winit` 隔离）。
- **iOS**：探测 `xcodebuild` 与 `aarch64-apple-ios-sim` Rust target；
- **Android**：探测 `ANDROID_NDK_HOME`、`cargo-ndk` 与 `aarch64-linux-android` Rust target；
- **HarmonyOS**：探测 `OHOS_NDK_HOME` 与 `aarch64-unknown-linux-ohos` Rust target。

### 层 C — 三端真机 / 模拟器手工验收清单（需真实 SDK 与设备）

- [ ] iOS 真机 / 模拟器挂载 `CAMetalLayer`，验证 3× Retina 渲染、横竖屏旋转缩放与 60/120Hz 掉帧情况；
- [ ] Android 真机挂载 `ANativeWindow`，验证 `SurfaceView` 重建与 `GlobalRef` 销毁无泄漏；
- [ ] HarmonyOS 真机挂载 `OHNativeWindow`，验证 `XComponent` 回调与 `napi_threadsafe_function` 释放无崩溃；
- [ ] 三端系统中文/英文软键盘 IME 连续输入、退格、回车提交与点击空白处失焦收起体验；
- [ ] 切后台 / 锁屏 / 来电中断后立即验证外部 Agent 对 `todo/input` 无租约阻塞，切回前台秒级恢复最新画面无陈旧帧闪烁；
- [ ] 外部 MCP/CLI Agent 触发高风险 `todo.delete` 时，三端实时唤醒渲染原生审批面板并验证单指点击 `[批准]` / `[拒绝]` 触控热区（≥ 44pt）手感。
