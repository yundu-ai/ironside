# 04: 开箱即用 Xcode 工程生成与 iOS 模拟器端到端冒烟验证

**What to build:** 提供免手工配置、可直接在 Xcode 打开并选择 Team 签名的独立 iOS 演示 App 工程，并在 Apple Silicon iOS 模拟器上完成从构建、安装、首帧 Metal 渲染到基础触摸与横竖屏旋转的端到端冒烟验证。

**Blocked by:** 03: IronsideCore.xcframework 一键打包与 Xcode iOS SDK 真编译链接

**Status:** done

- [x] 开发者无需手工创建工程或手动拖入静态库，即可获得可直接打开签名的 Xcode iOS App 工程
- [x] 使用 `xcodebuild` 面向 iOS 模拟器完成完整 App 构建与链接零错误
- [x] 同时完成 `iphoneos` 真机 SDK 的完整 `.app` 构建与 Xcode Bundle Validate 零错误
- [ ] 在 iOS 模拟器/真机 UI 桌面启动运行时冒烟（沙盒环境无 CoreSimulatorService XPC 权限，需宿主机桌面 Xcode 启动验证）
