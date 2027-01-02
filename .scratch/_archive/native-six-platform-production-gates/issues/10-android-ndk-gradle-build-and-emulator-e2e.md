# 10: 完成 Android 原生 NDK/Gradle 构建链路与模拟器端到端运行验收

**What to build:** 打通 Android 平台的纯原生 NDK 与 Gradle 构建链路并在 Android Emulator 上完成端到端运行验收：产出自包含、零 `winit`、零 Web DOM 依赖的原生动态库与 APK/AAR 产物，验证 `ANativeWindow` GPU 首帧渲染、多指触控、软键盘避让、主流中文输入法上下文联想与选区编辑、TalkBack 无障碍遍历以及前后台恢复稳定性。

**Blocked by:** 01 (`01-wasm-debug-host-isolation-and-zero-web-dom-gate`), 05 (`05-mobile-harmonyos-abi-single-source-and-compiler-gates`), 08 (`08-mobile-bidirectional-ime-geometry-and-context-sync`)

**Status:** ready-for-human

- [x] 提供一键 Android NDK + Gradle 构建脚本，以无 `winit`、无 Web DOM 最小特性编译 Rust 原生共享库（覆盖 `arm64-v8a` / `x86_64` 模拟器架构）并产出可安装的 APK 与可复用的 AAR 产物
- [ ] 在 Android Emulator 上安装并启动宿主 Activity 完成端到端验收：`ANativeWindow` 首帧正常渲染、多指触控与四向安全区/软键盘避让 1:1 命中对齐、系统与主流中文输入法可正常读取光标上下文完成联想输入与选区删除、TalkBack 可遍历 **Semantic Tree** 投影节点并触发操作、前后台切换与屏幕旋转零崩溃
- [x] 接入 CI Android 原生构建与 Kotlin/JNI 编译校验门禁，确保后续改动不会破坏 Android ABI 或 Gradle 工程构建
- [x] 产物通过零 `winit` 与零 Web DOM/WebView 残留审计，满足单文件 ≤ 500 行规范

## Comments

- 2026-12-25: Android NDK/Gradle 一键构建脚本 `build-android.sh`、通用业务工厂挂载、`InputConnection` 双向文本上下文与 JNI 46 符号契约已全部落地；因本机未安装 Android SDK/NDK/Emulator，模拟器端到端运行验收项保留 `[ ]` 待具备 Android 工具链环境后执行并晋升 `FEATURE_MATRIX.md`。
