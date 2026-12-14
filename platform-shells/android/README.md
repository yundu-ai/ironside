# Ironside Android 薄壳模板

本目录提供遵循 ADR-0011 的 Android Kotlin 薄壳模板，将 `SurfaceView` (`ANativeWindow`)、`MotionEvent` 与前后台回调转发至 Rust `AppController`。

## 构建说明（需 Android SDK + NDK + `cargo-ndk`）

```bash
rustup target add aarch64-linux-android
cargo ndk -t arm64-v8a -o app/src/main/jniLibs build -p ironside-ui --release
```

在 JNI 层调用 `ironside_ui::mobile_bridge::map_android_motion_action` 将 `MotionEvent.actionMasked` 转为 `TouchPhase` 并转发给 `AppController`。
