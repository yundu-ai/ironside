# 05: 底层平台与渲染层严格 `Platform Slice` 条件编译隔离

**What to build:** 为框架底层建立严格的单端编译边界——构建 iOS 产物时不再编译任何桌面端服务、桌面自动更新、桌面窗口控制、8 大桌面 OS 能力、桌面 **Native View Island** 后端以及 Android / HarmonyOS 系统字体发现代码；构建 Android、HarmonyOS 或任一桌面平台时同样彻底排除无关操作系统的专属模块，形成纯净的编译期 **Platform Slice** 底座。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] 平台抽象层中的桌面专属模块（桌面服务、自动更新、外部拖放、窗口控制、8 大桌面 OS 能力宿主、桌面 **Native View Island** 宿主及 Linux / macOS / Windows 各自后端）全部严格按对应桌面 `target_os` 条件编译隔离，移动端与鸿蒙编译零桌面业务模块（跨端行为单元测试所需的假实现严格限定在测试配置内）
- [ ] GPU 渲染层文本系统中的 Android 字体与 `fonts.xml` 发现逻辑严格按 `target_os = "android"` 门控，HarmonyOS 字体发现逻辑严格按 `target_os = "harmonyos"` 门控，与既有 `target_os = "ios"` 光栅回退保持一致（同时保留测试配置下的主机端单元测试覆盖）
- [ ] 保持平台抽象层与 GPU 渲染层的既有公开桌面 API 向后兼容，所有桌面端、终端端、无头端与 WebAssembly 目标测试全部通过
- [ ] 通过全工作区格式化、本机 Clippy、Linux/Windows 交叉 Clippy、`wasm32-unknown-unknown` / `wasm32-wasip2` Clippy 零警告、最小无 `winit` 构建检查与单文件 `<= 500` 行红线检查
