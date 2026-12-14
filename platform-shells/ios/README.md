# Ironside iOS 薄壳模板

本目录提供遵循 ADR-0011 的 iOS 原生薄壳模板，零业务逻辑，仅负责向 Rust `AppController` 转发 7 个受控生命周期与触摸动作。

## 构建说明（需 macOS + Xcode 环境）

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
cargo build -p ironside-ui --target aarch64-apple-ios-sim --release
```

将生成的静态库（或 `cdylib` 产物）与 `IronsideBridge.h` 加入 Xcode 工程 Bridging Header，使用 `IronsideViewController.swift` 作为根视图控制器即可运行。真机渲染时将 `CAMetalLayer` 指针经 `raw-window-handle` 传入 `AppController::attach_surface`。
