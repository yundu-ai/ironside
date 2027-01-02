# 07: 一体化 `is doctor` 与 `is run`（桌面 + iOS 真机一键编签拉起与日志流）

**What to build:** 在 `is` CLI 中落地可 Mock 的平台工具链适配器（`TargetToolchainAdapter`），交付面向桌面三端与 iOS 的一体化开发者入口：`is doctor --target <desktop|ios>` 自动诊断 Rust 目标、Xcode/iOS SDK/`devicectl`、本地未跟踪签名配置与已连接真机并输出可执行修复指令；`is run --target <macos|linux|windows|ios> [--device <id>] [--release]` 一条命令完成零 `winit`/零 Web DOM 增量编译、本地签名配置加载、原生产物打包、设备安装拉起与实时日志流接管（预留 Android/HarmonyOS 扩展位，本期暂不实现）。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] `is doctor --target <desktop|ios>` 能准确报告环境就绪度、已连接 iOS 真机/模拟器清单、本地签名配置状态与缺失依赖的精确修复命令
- [x] `is run --target <macos|linux|windows|ios>` 自动识别仅改宿主壳或改 Rust 核心的增量路径，串联零 `winit`/零 Web DOM 编译、构建、签名、安装、拉起与实时日志流
- [x] 本地个人签名信息（如 Apple Development Team ID）严格从本地未跟踪配置读取，绝不写入 Git 跟踪文件，缺失时给出明确引导
- [x] 通过 Mock `TargetToolchainAdapter` 在无真机 CI 环境中全量单测诊断逻辑、命令编排与错误处理，全部通过且严守 500 行单文件红线
