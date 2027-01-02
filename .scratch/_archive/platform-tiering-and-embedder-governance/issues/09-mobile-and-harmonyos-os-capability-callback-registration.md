# 09: 移动与鸿蒙启动期 OS 能力回调强制接线与三路径测试

**What to build:** 让 Android 与 HarmonyOS **Platform Embedder** 和 iOS 一样在首帧前强制注册真实 8 大系统能力回调处理器，使移动端应用调用安全存储、权限、通知、剪贴板和设备状态时走通真实宿主通道，并通过成功、拒绝与未注册三条路径的可复现测试守卫。

**Blocked by:** 08 (通用宿主去业务硬编码、非 Rust 宿主模块化拆分（≤ 600 行）与门禁)

**Status:** done

关联规格用户故事 18、19、30，遵循 ADR-0035、ADR-0049 与 ADR-0054。

- [x] 在 Android 与 HarmonyOS **Platform Embedder** 初始化 **AppController** 的启动链路中，强制在首帧呈现前完成系统能力回调处理器注册，与 iOS 形成统一启动期握手契约。
- [x] 确认安全存储、动态权限、生物识别、通知、分享与文件选择、深链接、多模态剪贴板及设备状态 8 大能力在三端宿主回调桥接层均忠实透传成功结果与系统拒绝授权结果。
- [x] 为 iOS、Android 与 HarmonyOS 分别落地覆盖「真实宿主回调成功返回、用户或系统拒绝授权、宿主未注册显式诊断」三条路径的自动化集成测试，清晰区分内核协议替身测试与宿主回调验收。
- [x] 全部新增与修改的宿主及 Rust 测试在开启 `mobile-bridge` 特性下全部通过，且离线 C11 与 Swift 类型检查零警告通过。

## Comments

- 2026-12-30 已完成实施与复验：Android `IronsideActivity.kt`、HarmonyOS `IronsideHostView.ets` & `IronsidePage.ets` 与 iOS `IronsideViewController.swift` 均在首帧前注册真实 OS 能力回调并在销毁时注销，通过 `mobile_os_capabilities_e2e` 三路径（成功/拒绝/未注册）测试及双模式 C11 编译链接。
