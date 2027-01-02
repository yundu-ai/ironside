# 11: HarmonyOS 完整 DevEco HAP/HAR 工程模板、`build-harmonyos` 脚本与上机验收（ADR-0028）

**What to build:** 打通 HarmonyOS 平台从标准 DevEco HAP/HAR 工程模板、一键纯原生零 `winit`/零 Web DOM 交叉编译脚本到 `OHNativeWindow` 上机验证的完整链路，固化四类移动端实机不变量与 `@kit.IMEKit` UTF-8 锚点同步，并按与 iOS/Android 对等的 6 项门禁推动鸿蒙端实证晋升。

**Blocked by:** 01 (`01-decoupled-render-thread-and-conflating-mailbox`), 04 (`04-bounds-safety-and-declarative-abi-codegen-infra`), 07 (`07-android-and-harmonyos-system-cjk-font-discovery`), 08 (`08-migrate-control-plane-to-declarative-abi-bindings`)

**Status:** ready-for-human

- [x] 补齐标准 DevEco 工程结构（含独立演示 `entry` HAP 与可复用 `ironside` HAR 模块）及一键交叉构建脚本 `build-harmonyos`，强制执行零 `winit` 与零 8-crate Web DOM/WebView 依赖树和产物审计，在缺失 OHOS NDK 时给出清晰自检提示
- [x] HarmonyOS 宿主完整落地四类移动端实机不变量：`window.getWindowAvoidArea` 四向安全区与全视口底色铺底、系统深浅色切换实时联动 `ThemeMode::System`、启动首帧禁弹软键盘、以及精确换算 UTF-8 字节偏移的 `@kit.IMEKit` 预编辑与光标锚点上报
- [x] `XComponent` 表面创建/变更/销毁与 `UIAbility` 前后台回调严格执行 `AppController` 生命周期与 **EditLease** 释放恢复，结合新声明式 ArkTS 生成绑定保持零手写漂移
- [ ] 在具备 DevEco 与 HarmonyOS 模拟器或真机环境后完成 6 项端到端验收：首帧 `HarmonyOS_Sans_SC` 中文清晰零豆腐块与亮暗切换正常、静态 5 秒零 GPU 空转、触控 1:1 命中与小艺中文输入法正确、屏幕朗读遍历 **Semantic Tree** 正常、切后台与旋转重建零崩溃

## Comments

- 2026-12-25: HarmonyOS 完整 DevEco HAP/HAR 模板、`build-harmonyos.sh`、生成 Layer B ArkTS/N-API 绑定与 16 个重复手写 N-API 清退、四类移动端不变量与 `HarmonyOS_Sans_SC` 内存映射发现单测已全部落地；因本机未安装 DevEco / OHOS NDK，真机/模拟器 6 项运行验收项诚实保留 `[ ]`，`FEATURE_MATRIX.md` 维持 `Scaffold`。
