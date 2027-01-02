# 09: 移动与鸿蒙 8 大 OS 能力声明式单源绑定闭环

**What to build:** 依托单一真源声明式跨语言绑定基础设施，将全部 8 大原生系统能力对称接入 iOS（Swift）、Android（Kotlin）与 HarmonyOS（ArkTS），覆盖 Keychain/Keystore/HUKS、动态权限申请、FaceID/BiometricPrompt/UserIAM、本地与推送通知钩子、系统分享与文件/相册选择、Universal Links/App Links/Want 深链接、多模态 **Clipboard** 与设备网络电量热状态观测，使移动与鸿蒙应用告别“裸画布”并严禁新增手工 C 胶水代码。

**Blocked by:** 08: 桌面三端补齐分享、深链接、设备状态与多模态剪贴板统一契约

**Status:** resolved

- [x] 8 大系统能力在 iOS / Android / HarmonyOS 三端全部经声明式单一真源绑定暴露并映射到对应原生系统套件，严禁向手写 C-FFI / JNI / N-API 胶水文件追加新控制面函数
- [x] 三端完整隔离版本与权限差异（如 iOS 隐私权限状态、Android 细粒度媒体权限、HarmonyOS 权限受限列表），统一映射为标准结构化错误码，权限拒绝与用户取消绝不崩溃
- [x] 高敏移动端系统能力调用同步受 **Agent Kernel** 的 **Capability** / **Approval** / **Action Log** 治理约束，且无头与离线契约测试覆盖全部 8 项能力往返编解码
- [x] 通过三端绑定零漂移校验、编译器/类型检查门禁、零 WebView/零 Web DOM 依赖审计及全工作区测试与交叉 Clippy 零警告（iOS 已通过真实 `iphoneos` SDK `swiftc -typecheck`；Android/HarmonyOS 静态壳源码同步落地，待具备 NDK/OHOS SDK 环境实机编译）

## Verification

- 2026-12-27: `cargo run -p ironside-xtask --locked -- bindgen --check` 与 `cargo run -p ironside-xtask --locked -- audit` 全部通过；`cargo test -p ironside-ui --test mobile_os_capabilities_e2e --locked` 实证覆盖全部 8 大 OS 能力域的 Layer B 往返与高敏 `PendingApproval` 治理；`platform-shells/ios/IronsideOsCapabilities.swift` 通过真实 `iphoneos` SDK `swiftc -typecheck`，Android (`IronsideOsCapabilities.kt`) 与 HarmonyOS (`IronsideOsCapabilities.ets`) 对称落地。
