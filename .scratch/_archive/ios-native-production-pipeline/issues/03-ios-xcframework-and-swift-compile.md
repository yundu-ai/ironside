# 03: IronsideCore.xcframework 一键打包与 Xcode iOS SDK 真编译链接

**What to build:** 跑通 `IronsideCore.xcframework` 一键打包流水线，并使用完整版 Xcode iOS SDK 实际编译链接原生 Swift 薄壳（ProMotion 120Hz、sRGB `CAMetalLayer`、灵动岛四向安全区、软键盘 `UITextInput`、VoiceOver `UIAccessibility`、后台防 Metal 崩溃与通用业务装配优先）与独立演示 App 宿主，同时将真实 iOS SDK 校验接入移动环境自检。

**Blocked by:** 02: iOS 真机与模拟器 Rust 静态库交叉编译打通

**Status:** done

- [x] 一键构建脚本在完整版 Xcode 环境下自动兼容 `DEVELOPER_DIR` 并成功产出包含头文件与模块映射的 `IronsideCore.xcframework`（支持 `--device`、`--sim` 与 `--all`）
- [x] 使用本机 Xcode iOS SDK 实际编译链接原生 Swift 薄壳与独立演示 App 宿主零错误、零访问级别或符号链接缺失
- [x] 演示 App 清单正确声明解除 iPhone 帧率上限键，视图控制器正确启用 60–120Hz ProMotion、sRGB 表面与通用业务工厂优先装配
- [x] 移动环境自检脚本在检测到完整版 Xcode 与 iOS 目标时自动执行真实交叉编译与 Swift SDK 校验并报告 PASS
