# POC-5 验收报告（Mobile & HarmonyOS Host：Android / iOS / HarmonyOS）

**日期：** 2026-12-14  
**范围：** `.scratch/poc-5-mobile-harmonyos-host/spec.md`（Ticket 01–05 全部完成）  
**验证环境：** macOS (`Darwin arm64`, Apple Silicon Metal GPU)，`rustc 1.100.1 (20ddd0171 2026-11-25)`；本机未安装 Xcode、Android NDK/SDK 与 HarmonyOS DevEco/OHOS SDK

---

## 一、已自动化验证项（本机 & CI 实跑全绿）

| 验证项 | 结论 | 验证依据 |
| ------ | ---- | -------- |
| **统一 `AppController` 7 动作生命周期状态机** | ✅ 通过 | 完整实现 `Uninitialized / StartedNoSurface / Active / Paused` 与 7 个受控动作；验证乱序回调防 panic、切后台释放 GPU `Surface` 保留 `Signal` 状态、切前台重建画布并全量重绘。 |
| **单指触摸映射与共享 `TodoApp` 移动端无头 Metal 闭环** | ✅ 通过 | `app_controller_mobile` 挂载零改动共享 `TodoApp`，在 3× 手机分辨率（`1170×2532`）无头 Metal 画布上跑通软键盘中文输入、单指点击勾选、`Cancel` 安全收尾、横竖屏旋转 `resize`、后台释放与前台恢复，像素与状态断言全绿。 |
| **iOS C-FFI 句柄 ABI 契约** | ✅ 通过 | `mobile_bridge.rs` 导出 `extern "C"` 全套符号并附 `platform-shells/ios/IronsideBridge.h` + `IronsideViewController.swift` 薄壳模板；通过空指针防御与全生命周期 C-FFI 调用集成测试。 |
| **Android（JNI）与 HarmonyOS（N-API / XComponent）薄壳与映射契约** | ✅ 通过 | 提供 `platform-shells/android/IronsideActivity.kt`、`platform-shells/harmonyos/IronsidePage.ets` 与对应构建 README，并通过 `map_android_motion_action` / `map_harmony_touch_type` 映射契约测试。 |

---

## 二、待真机 / SDK 环境补充验收项（如实披露）

因当前开发机未安装 Xcode、Android SDK/NDK 与 HarmonyOS DevEco/OHOS SDK，以下实机项明确标记待对应环境补验：

1. **iOS 真机 / Simulator**：在安装 Xcode 的 macOS 上执行 `aarch64-apple-ios-sim` / `aarch64-apple-ios` 编译，将 `CAMetalLayer` 对接 `AppController::attach_surface`，实测真机帧率、软键盘弹出与切后台恢复画面。
2. **Android 真机 / Emulator**：使用 `cargo-ndk` 编译 `aarch64-linux-android` `libironside_ui.so`，将 `ANativeWindow` 对接 `AppController::attach_surface`，实测 Gradle 打包启动、触控与前后台切换。
3. **HarmonyOS 真机 / Emulator**：使用 OHOS NDK 编译 `aarch64-unknown-linux-ohos` `libironside_ui.so`，通过 ArkUI `XComponent` 与 `OHNativeWindow` 对接 `AppController::attach_surface`，实测鸿蒙触控与页面隐藏/显示恢复。
4. **覆盖率门槛**：本机未安装覆盖率工具（`cargo-llvm-cov`/`llvm-cov`），行覆盖率百分比待 CI 接入后补齐。
