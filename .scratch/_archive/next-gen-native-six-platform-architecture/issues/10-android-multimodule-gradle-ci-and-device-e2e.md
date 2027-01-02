# 10: Android 多模块 Gradle 工程（APK + AAR）、CI NDK 门禁与模拟器/真机 6 项验收（ADR-0028）

**What to build:** 打通 Android 平台从多模块原生工程、一键零 `winit`/零 Web DOM 编译、CI 真实 NDK/Gradle 门禁到模拟器/真机端到端实测的完整闭环，落地四类由 iPhone 17 Pro 实机沉淀的视觉与交互不变量，并按 6 项硬性验收标准推进 Android 从 `Scaffold` 实证晋升。

**Blocked by:** 01 (`01-decoupled-render-thread-and-conflating-mailbox`), 04 (`04-bounds-safety-and-declarative-abi-codegen-infra`), 07 (`07-android-and-harmonyos-system-cjk-font-discovery`), 08 (`08-migrate-control-plane-to-declarative-abi-bindings`)

**Status:** ready-for-human

- [x] Android 工程补齐根级多模块 Gradle 配置，清晰分离可运行的演示应用模块（产出 `APK`）与可复用宿主库模块（产出 `AAR`），一键构建脚本可无冲突构建双产物并强制通过零 `winit` 与零 8-crate Web DOM/WebView 审计
- [x] Android 宿主完整落地四类移动端实机不变量：Edge-to-Edge 四向安全区与全视口根画布底色铺底、系统深浅色切换实时联动 `ThemeMode::System`、启动首帧禁弹软键盘与聚焦受控显隐、Emoji 安全编码与双向 `InputConnection` 光标锚点同步
- [x] CI 新增真实 Android 编译作业（交叉编译零 `winit` 原生共享库、JNI C11 `-Werror` 校验与 Gradle APK/AAR 构建验证），阻断未来 ABI 与工程回归
- [ ] 在 Android Emulator 或真实 Android 手机完成 6 项端到端验收：首帧渲染清晰无中文豆腐块/无黑边/亮暗模式正常、`dumpsys gfxinfo` 流畅渲染且静止 5 秒零 GPU 空转、触控 1:1 命中与主流中文输入法联想编辑正常、TalkBack 可遍历 **Semantic Tree** 并触发 **Action**、切后台 30 秒回前台及旋转零 Vulkan 崩溃

## Comments

- 2026-12-25: Android 多模块 Gradle（`:app` APK + `:ironside-shell` AAR）、生成 Layer B Kotlin/JNI 绑定与 17 个重复手写 JNI 清退、四类移动端不变量、系统 CJK 字体内存映射发现单测及 CI `android-check` 作业已全部落地；因本机未安装 Android SDK/NDK/Emulator，模拟器/真机 6 项运行验收项诚实保留 `[ ]`，`FEATURE_MATRIX.md` 维持 `Scaffold`。
