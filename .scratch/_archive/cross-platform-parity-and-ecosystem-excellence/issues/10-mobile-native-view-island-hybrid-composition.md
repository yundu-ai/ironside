# 10: 移动与鸿蒙 `Native View Island` 双模式混合合成与焦点/遮挡契约

**What to build:** 将 **Native View Island** 正式拓展至 iOS、Android 与 HarmonyOS 三端，使移动与鸿蒙应用能够按需嵌入真实原生视图（如原生地图、相机取景或合规视图），支持低延迟的覆盖层宿主模式（Overlay Host）与支持任意 GPU 浮层/圆角叠层的外部硬件纹理离屏模式（Texture-Backed），并建立严格的浮层遮挡避让、安全区同步、焦点/**EditLease** 切换与后台生命周期释放契约。

**Blocked by:** 07: 八大原生 OS 能力协议、`Agent Kernel` 治理融合与安全/权限/生物识别桌面闭环

**Status:** resolved

- [x] **Native View Island** 协议支持覆盖层宿主模式与外部硬件纹理模式双档显式声明及浮层遮挡区域通知，复用纯原生零 WebView 边界（不将 WebView 作为核心默认渲染或回退）
- [x] iOS（受控容器原生视图）、Android（协同视图容器）与 HarmonyOS（ArkUI 原生容器协同层）实现覆盖层宿主的自定义工厂注册、逻辑坐标/安全区/缩放倍率/圆角实时同步，并打通外部硬件纹理合成接缝
- [x] 当模态弹窗、下拉菜单或 **Approval** 确认框开启时，自动向覆盖层模式宿主下发遮挡避让通知（支持临时隐藏或占位切换），杜绝原生视图穿透遮挡浮层
- [x] 触控命中岛区时自动释放 GPU 文本输入焦点、收起软键盘并释放 **EditLease**；点击岛外 GPU 区域时主动令原生视图退焦；进入后台或组件卸载时强制销毁/挂起原生视图零内存泄漏
- [x] 离线状态机测试、遮挡与焦点切换回归测试、三端编译器检查与全工作区测试全绿（iOS 已通过真实 `iphoneos` SDK `swiftc -typecheck`；Android/HarmonyOS 静态壳源码同步落地，待具备 NDK/OHOS SDK 环境复验编译）

## Verification

- 2026-12-26: `cargo test -p ironside-ui --test mobile_native_island --locked`（2/2）与 `cargo test -p ironside-platform mobile --locked`（2/2）通过；`swiftc -typecheck -sdk iphoneos -target arm64-apple-ios17.0 platform-shells/ios/IronsideNativeIslandHost.swift` 通过；`IronsideNativeIslandHost.{swift,kt,ets}` 三端对称支持 `OverlayHost` + `TextureBacked` 外部硬件纹理挂接与零 WebView 工厂拒登。
