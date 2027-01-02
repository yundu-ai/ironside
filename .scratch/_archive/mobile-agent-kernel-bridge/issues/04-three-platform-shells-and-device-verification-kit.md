# 04: 三端原生薄壳同步升级与真机环境自检/验收清单

**What to build:** 将 Issue 03 新增的 **Agent Kernel** 挂接、后台重绘唤醒回调、软键盘文本输入、审批查询/裁决与前后台 **EditLease** 回收契约同步落地到 iOS、Android、HarmonyOS 三端原生薄壳模板；同时提供统一 `platform-shells/README.md` 与一键环境自检脚本 `platform-shells/scripts/check-mobile-env.sh`，诚实区分离线自动化校验项、条件交叉编译项与真机/SDK 手工验收清单。

**Blocked by:** `03: 移动端 C-FFI 内核桥接扩展与回调生命周期安全契约`

**Status:** done

## 任务清单

- [x] 同步更新 `platform-shells/ios/`：
  - `IronsideBridge.h`：声明全部新增 C-FFI 类型与函数（`IronsideRedrawCallback`、`IronsideUserDataRelease`、`ironside_app_create_todo_kernel`、`ironside_app_set_redraw_callback`、`ironside_app_sync_if_dirty`、`ironside_app_revision`、`ironside_app_on_background`、`ironside_app_pending_approval_count`、`ironside_app_pending_approvals_json`、`ironside_app_decide_approval`、`ironside_string_free`），明文注释后台非阻塞回调与内存释放约定
  - `IronsideViewController.swift`：默认演示 `ironside_app_create_todo_kernel()`；通过 `RedrawToken`（弱引用 `weak var controller`）+ `Unmanaged.passRetained` 注册 `DispatchQueue.main.async` 非阻塞重绘回调与 `release_fn`；实现 `UIKeyInput`（`insertText` / `deleteBackward` / `\n` 提交）软键盘转发；在 `handleDidEnterBackground` 调用 `ironside_app_on_background`，在 `handleWillEnterForeground` 恢复后同步渲染，在 `deinit` 注销回调并销毁句柄
  - `platform-shells/ios/README.md`：更新 Xcode 集成步骤与真机 `CAMetalLayer` 对接指引
- [x] 同步更新 `platform-shells/android/`：
  - `IronsideActivity.kt`：补充 `nativeCreateTodoKernel`、`nativeRegisterRedrawCallback`、`nativeSyncAndRender`、`nativeOnTextInput`、`nativeOnKeySpecial`、`nativePendingApprovalsJson`、`nativeDecideApproval`、`nativeOnBackground` 声明；通过 `Handler(Looper.getMainLooper()).post`（附 `isDestroyed` 检查）演示后台重绘主线程调度；在 `surfaceDestroyed` 调用 `nativeOnBackground` 释放 **EditLease** 与 **Surface**
  - `platform-shells/android/README.md`：明确 JNI 边界规范——后台回调经 `JavaVM` / 原生主线程 `ALooper` 非阻塞派发、`NewGlobalRef` 持有并在 `release_fn` 中调用 `DeleteGlobalRef` 释放
- [x] 同步更新 `platform-shells/harmonyos/`：
  - `IronsidePage.ets`：补充 `createTodoKernel`、`registerRedrawCallback`、`syncAndRender`、`onTextInput`、`onKeySpecial`、`pendingApprovalsJson`、`decideApproval` 及 `onPageHide` / `onPageShow` 前后台闭环调用
  - `platform-shells/harmonyos/README.md`：明确 N-API 线程安全函数边界——`napi_create_threadsafe_function` + `napi_call_threadsafe_function(..., napi_tsfn_nonblocking)` + `release_fn` 中调用 `napi_release_threadsafe_function`，并诚实标注当前 `crates/ui` 的 `winit` 与 `cdylib` 打包前提
- [x] 新增统一 `platform-shells/README.md`：
  - 汇总三端薄壳与 **AppController** 映射对照表及跨线程防死锁红线（严禁在回调内同步阻塞 UI 线程）
  - 清晰分节列出「层 A：无 SDK 离线自动化校验项」「层 B：本机条件交叉编译项」「层 C：三端真机/模拟器手工验收清单（含实机 Surface、中文 IME、来电切后台租约回收、审批触控体验）」
- [x] 新增可执行自检脚本 `platform-shells/scripts/check-mobile-env.sh`（纯 POSIX/bash，零外部依赖）：
  - 自动校验离线质量门禁与 `IronsideBridge.h` ↔ `crates/ui/src/mobile_bridge/` 导出符号一致性（遗漏或偏差立即 `FAIL`）
  - 自动探测 `xcodebuild` + `aarch64-apple-ios-sim`、`ANDROID_NDK_HOME` + `cargo-ndk` + `aarch64-linux-android`、`OHOS_NDK_HOME` + `aarch64-unknown-linux-ohos`，如实输出 `PASS / SKIP (SDK 未安装) / FAIL` 汇总报告

## 涉及文件

- `platform-shells/README.md`、`platform-shells/scripts/check-mobile-env.sh`（新增）
- `platform-shells/ios/{IronsideBridge.h,IronsideViewController.swift,README.md}`
- `platform-shells/android/{IronsideActivity.kt,README.md}`
- `platform-shells/harmonyos/{IronsidePage.ets,README.md}`

## 验收标准

- 本机实跑 `bash platform-shells/scripts/check-mobile-env.sh`：层 A 离线校验与头文件符号一致性全部 `PASS`，缺失 SDK 的层 B 项诚实输出 `SKIP` 而非误报通过或误判失败
- 三端模板代码逻辑清晰、零业务状态机泄漏，严格遵守 ADR-0011 薄层转发原则

## Comments

- 真机/模拟器实测依赖真实 Xcode、Android NDK 与 HarmonyOS DevEco SDK，在无对应 SDK 环境下严禁在报告中宣称真机项已通过。
