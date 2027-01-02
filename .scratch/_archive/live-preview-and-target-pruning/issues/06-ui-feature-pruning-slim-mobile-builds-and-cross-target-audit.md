# 06: 门面层按能力全量 Feature 化、移动端极简构建与 `xtask audit` 六端零串台硬门禁

**What to build:** 彻底根治应用门面层在单端打包时的跨平台代码与依赖泄漏——将终端渲染器、**Software Renderer**、**Plugin** 运行时、外部协议适配器、桌面自动更新、移动桥接、控制器与内置示例应用全部转为按需可选特性，让移动端构建脚本默认仅编入硬件 **GPU Renderer** 与本平台桥接；同时在 `xtask audit` 落地六端依赖树与产物符号零串台硬门禁，确保单独构建 iOS 时可自动化证明零 Android、HarmonyOS、桌面端与终端残留。

**Blocked by:** 05: 底层平台与渲染层严格 `Platform Slice` 条件编译隔离

**Status:** ready-for-agent

- [ ] 应用门面层将终端渲染器、**Software Renderer**、**Plugin** 运行时、协议层、桌面更新器、`mobile-bridge`、`app-controller` 与内置演示模块（`flagship`、`gallery`、`todo-app`）全部改为按需可选 Cargo Feature；桌面默认组合保留常用桌面开发体验，桌面构建默认不编入移动端桥接层，移动桥接内的 Android 与 HarmonyOS 触控码映射严格按各自 `target_os`（及测试态）门控
- [ ] 升级 iOS、Android 与 HarmonyOS 原生构建脚本，在 `--release` 模式下仅启用最小纯原生硬件渲染特性集（硬件 **GPU Renderer** + `mobile-bridge` + `bitmap`，默认不编入 **Software Renderer**、终端渲染器、插件、协议与内置示例），按需支持显式追加可选能力
- [ ] 扩展 `xtask audit` 新增六端零串台自动化门禁：对六大原生生产目标执行最小特性集的依赖树检查与 Release 产物符号审计，硬性拦截 iOS 包含 Android/HarmonyOS/Desktop/Terminal 依赖或符号、Android 包含 Apple/HarmonyOS/Desktop/Terminal、HarmonyOS 包含 Apple/Android/Desktop/Terminal，以及桌面三端彼此原生绑定串台
- [ ] 保持全部既有示例、工作区测试、Debug Mode 测试、零 Web DOM 门禁与移动端 ABI 自检全部通过，本机与 Linux/Windows/`wasm32` 交叉 Clippy 零警告且所有源文件 `<= 500` 行
