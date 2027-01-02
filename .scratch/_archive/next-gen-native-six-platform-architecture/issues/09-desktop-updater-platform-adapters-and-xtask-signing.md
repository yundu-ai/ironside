# 09: 桌面三端自动更新器平台适配与 `xtask` Ed25519 签名清单发版集成（ADR-0031）

**What to build:** 把平台无关的 `AppUpdater` 核心真正打通至 Windows、macOS 与 Linux 三大桌面端原生分发形态，并在发版与打包 CLI 中一站式生成带 Ed25519 分离签名的 `latest.json` 更新清单与校验和，确保桌面应用上线后可安全持续交付并保持零 Web DOM 与零 Debug 残留红线。

**Blocked by:** 06 (`06-desktop-app-updater-core-and-kernel-governance`)

**Status:** resolved

- [x] macOS 平台适配器对齐 Sparkle 风格已公证应用包替换与重启拉起，并提供用于 Mac App Store App Sandbox 构建的编译期特性以安全禁用应用内自更新器
- [x] Windows 平台适配器支持签名增量补丁或静默安装器原子升级及失败回滚
- [x] Linux 平台适配器支持 `.AppImage` 块级差分替换与 `.deb` / 系统包管理器安装环境下的只读新版本通知模式（不尝试修改系统受保护目录）
- [x] `ironside-xtask` 打包与发版子命令支持生成多平台带 SHA-256 与 Ed25519 分离签名的 `latest.json` 更新清单，且强制复核所有输出产物零 Web DOM/WebView 与零 Debug 残留
- [x] 通过三端平台适配离线测试、清单签发与验签集成测试及三目标交叉 `clippy` 门禁，单文件 ≤ 500 行
