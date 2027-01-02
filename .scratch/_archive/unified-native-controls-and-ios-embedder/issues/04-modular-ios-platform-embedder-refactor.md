# 04: 工业级 6+1 模块化 iOS `Platform Embedder` 重构（含键盘曲线动画与系统能力）

**What to build:** 彻底拆解原 1100+ 行单体 iOS 视图控制器，按 Flutter / Godot 工业级 **Platform Embedder** 标准重构为职责单一、每文件 `<= 350` 行的独立模块集合：`IronsideMetalView`（独占 `CAMetalLayer`、3x Retina、sRGB、低内存警告资源清理通知与后台排空）、`IronsideKeyboardInsetAnimator`（读取系统键盘动画曲线与时长，经 `CADisplayLink` 逐帧平滑插值避让高度，消除瞬移）、`IronsideTextInputBridge`（服务 GPU 自绘输入框，支持全套键盘类型、密码安全输入、Return 键标签、预编辑候选词、地球键外观与 `UIEditMenuInteraction`）、`IronsideAccessibility`、`IronsideSystemCapabilities`（Dynamic Type 字号缩放、Reduce Motion 减弱动效、亮暗主题同步、动态状态栏样式控制与触觉引擎）以及 `< 180` 行薄生命周期协调器 `IronsideViewController`。

**Blocked by:** 03: 声明式控制面 ABI 扩展与 `xtask bindgen` 零漂移代码生成

**Status:** ready-for-human

- [x] 原单体视图控制器彻底拆分为独立专业模块，所有 Swift 模块文件严格 `<= 350` 行（协调器 `< 180` 行），并完整接入 Xcode 工程与 Swift Package
- [x] 软键盘弹起与收起时通过 `IronsideKeyboardInsetAnimator` 逐帧平滑同步避让高度，消除界面瞬移跳动
- [x] 自绘输入路径支持按控件契约动态切换标准/数字/邮箱/URL/密码键盘与 Return 键样式，同时保持中文预编辑、候选词上屏、地球键清晰与原生编辑菜单正常
- [x] 系统设置变更 Dynamic Type、Reduce Motion、深浅色模式及收到低内存警告时，实时通知 Rust 引擎响应并动态同步状态栏前景色
- [ ] 全部模块通过真实 iPhoneOS SDK `swiftc -typecheck`、Xcode 真机构建与物理 iPhone 17 Pro 启动验证零错误（`iphoneos` SDK `swiftc -typecheck` 已通过；物理 iPhone 17 Pro 真机启动待人工签核）

## Verification

- 2026-12-26: 手写 iOS 模块行数均 `<= 344` 行，协调器 `IronsideViewController.swift` 收敛至 `< 180` 行；`check-mobile-env.sh --skip-cargo` 验证全部 10 个 iOS Swift 模块通过真实 `iPhoneOS` SDK `swiftc -typecheck`。物理 iPhone 17 Pro 真机启动项保留为 `ready-for-human`。
