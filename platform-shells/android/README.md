# Ironside Android 薄壳模板

本目录提供遵循 ADR-0011 与阶段 3B **Agent Kernel** 协同契约的 Android Kotlin 薄壳模板，将 `SurfaceView`（`ANativeWindow`）、`MotionEvent`、IME 文本输入与前后台回调转发至 Rust `AppController`。

## JNI 跨线程回调与零 UAF 边界规范

1. **非阻塞唤醒（防死锁红线）**：JNI 层调用 `ironside_app_set_redraw_callback` 时，后台回调运行在 `ironside-agent-kernel` 工作线程。回调体只能通过 `JavaVM::AttachCurrentThread`（或原生 `ALooper_wake`）异步通知 `IronsideActivity.onKernelRedrawRequested()`（内部使用 `Handler(Looper.getMainLooper()).post` 切主线程），严禁同步等待 UI 线程或在回调体内重入任何 `ironside_app_*` FFI。
2. **`GlobalRef` 生命周期与 `release_fn`**：JNI 层为 `IronsideActivity` 创建 `NewGlobalRef`（或弱全局引用 `NewWeakGlobalRef`）并装入 `user_data` 结构体，配套传入 `release_fn` 在其中调用 `DeleteGlobalRef`。Rust 保证先丢弃 `KernelSubscription` 确保全部在途回调退出后，再精确调用一次 `release_fn`。
3. **后台租约释放**：`surfaceDestroyed` 调用 `nativeOnBackground`（委托 `ironside_app_on_background`），即时清焦点、释放人类 **EditLease** 并回收 GPU **Surface**，同时保持 `KernelHandle` 活跃。
4. **触摸与审批映射**：JNI 层通过 `ironside_ui::mobile_bridge::map_android_motion_action` 转换 `MotionEvent.actionMasked`，并在读取 `ironside_app_pending_approvals_json` 后立即调用 `ironside_string_free` 释放 C 字符串。

## 构建说明（需 Android SDK + NDK + `cargo-ndk`）

```bash
rustup target add aarch64-linux-android
cargo ndk -t arm64-v8a -o app/src/main/jniLibs build -p ironside-ui --release
```

> 说明：当前阶段 `crates/ui/Cargo.toml` 保持默认 `rlib`；真机产出 `.so` 时需在打包阶段开启 `cdylib`（或通过独立 JNI 包装 crate 引入 `ironside-ui` 并导出上述 JNI 符号）。
