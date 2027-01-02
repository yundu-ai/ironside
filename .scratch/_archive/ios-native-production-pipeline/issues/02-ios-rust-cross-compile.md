# 02: iOS 真机与模拟器 Rust 静态库交叉编译打通

**What to build:** 打通 `aarch64-apple-ios`（真机）与 `aarch64-apple-ios-sim`（Apple Silicon 模拟器）双目标的零 `winit` Rust 静态库交叉编译，修复依赖链在 iOS 目标下的所有编译或条件编译问题，并验证公开 C-FFI 与移动生命周期契约。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 本机与脚本可完成 `aarch64-apple-ios` 与 `aarch64-apple-ios-sim` 双目标零 `winit` 静态库编译，零错误、零警告
- [x] 公开 C-FFI 头文件与 Rust 导出符号保持 100% 对齐，C11 严格语法校验通过
- [x] 无头 `AppController` 公开 C-FFI 集成测试全绿（覆盖四向安全区、软键盘 `viewport_offset` 1:1 命中、通用业务工厂注册、后台即时释放 `EditLease` 与前台追平 **Revision**）
- [x] 所有改动不破坏 macOS / Linux / Windows 桌面三端与终端构建门禁
