# Xcode Skills、CLI 与 MCP 工具链适配清单

本文档是 Ironside 在 Apple 平台（iOS / macOS）使用本机 Xcode（27.3+）自带 Coding Agent Skills、CLI 工具与官方 MCP 桥接程序（`xcrun mcpbridge`）的唯一真源。

核心前提与约束（详见 ADR-0024、ADR-0025）：

- iOS 宿主（`platform-shells/ios/`）采用纯 UIKit `UIViewController` + `CAMetalLayer` + `wgpu` Metal 渲染链路，零 WebView / 零 DOM；
- 移动端与 Rust 核心通过 58 符号分层 C-FFI（`platform-shells/ios/IronsideBridge.h` + 生成式 `IronsideControlPlane.swift`）交互；
- macOS 原生嵌入视图位于 `crates/platform/src/native_island/macos/`（AppKit `NSView` + Delegate 回调）。

---

## 1. 当前立即可用（服务 ADR-0025 iOS 真机闭环与发布加固）

| Skill | 本项目落点与对应验收项 | 前提 |
| :--- | :--- | :--- |
| **`xctrace`** | 命令行驱动 Instruments 剖析 CPU、内存、主线程卡顿（`triage --style hangs`）与帧时间；直接覆盖 **ADR-0025 验收第 3 项**（iPhone 17 Pro 120Hz ProMotion 帧步调与静态零无效重绘），并支撑 `ironside-render-gpu`、`cosmic-text` 热点排查与后续渲染线程解耦评估。 | Xcode CLI（立即可用） |
| **`device-interaction`** | 在模拟器或真机上自动安装运行、截屏、读取 UI/无障碍层级（含 `hitPoint` 坐标）并合成点击、滑动、多指缩放、软键盘输入与横竖屏旋转；自动化覆盖 **ADR-0025 验收第 2、4、5、6 项**（首帧/灵动岛安全区、1:1 触摸命中、VoiceOver `IronsideAccessibility.swift` 语义树映射、旋转与生命周期回归）。 | Xcode MCP（`xcrun mcpbridge`） |
| **`app-resizability`** | 针对 UIKit 的现代化审查：替换 `UIScreen.main` / `interfaceOrientation` / 对称安全区假设，规范 `SceneDelegate`、`traitCollection.displayScale` 与动态改尺寸；自动校验 `App/Info.plist` 启动屏与方向键（规避 iOS 27 `ITMS-90870` 提审拒绝），适配 iPad 分屏与折叠屏。 | 直接可用 |
| **`audit-xcode-security-settings`** | 审计 `platform-shells/ios/IronsideDemoApp.xcodeproj` 与 `.xcconfig` 的安全编译选项、Enhanced Security、`arm64e` Pointer Authentication、Hardware Memory Tagging 与 Entitlements，处理链接 `IronsideCore.xcframework` 静态库缺少 `arm64e` slice 时的精准兼容策略。 | Xcode MCP（`xcrun mcpbridge`） |
| **`adopt-c-bounds-safety`** | **已落地**：`platform-shells/ios/IronsideBridge.h` 已通过 header-only 注解接入 `IRONSIDE_COUNTED_BY` 约束成对 `(const uint8_t *ptr, size_t len)` FFI 缓冲区；后续新增 C-FFI 指针+长度接口时同步维护。 | 直接可用 |

---

## 2. 中后期按需启用（原生系统能力与测试演进）

| Skill | 在本项目的后续落点 |
| :--- | :--- |
| **`app-intents-specialist`** + **`app-intents-whats-new-27`** | 将无头 `AgentKernel` 的类型化 `Action` 与稳定 `SemanticKey` 桥接为 iOS/macOS 系统级 `AppIntent`、Shortcuts 与 Spotlight 索引（含 iOS 27 `supportedModes`、`IndexedEntityQuery` 等特性）。 |
| **`siri-app-integration`** + **`siri-evaluations`** | 通过 `@AppIntent(.tool)`、`@AppEntity(.generable)`、App 内置 `Skills.skillsbundle` 与 `sirimetadataanalyzer` 让 Apple Intelligence / Siri 模型直接调用应用能力并运行评估集，与现有 MCP `2026-07-28` 形成双通道。 |
| **`foundation-models-specialist`** | 在 iOS/macOS Swift 宿主中接入端侧 `FoundationModels`（`@Generable` 结构化输出 + Tool Calling），支撑零云端依赖的本地端侧 Agent 驱动 `KernelApp`。 |
| **`modernize-tests`** | 后续为 `platform-shells/ios/` 建立 Swift 宿主单测与 XCUIAutomation 端到端测试 target 时，按 Swift Testing（`@Test`、`@Suite`、`#expect`、`#require`）规范编写。 |
| **`macos-touch-gestures`** | 面向 AppKit 原生视图的触控与 `NSGestureRecognizer` 规范（含 iPad Sidecar），用于完善 `crates/platform/src/native_island/macos/` 中托管的原生 `NSView` 控件交互与触控热区。 |

---

## 3. SwiftUI 专属（当前按 ADR-0024 / ADR-0025 暂不适用）

- **`swiftui-specialist`**
- **`swiftui-whats-new-27`**
- **`building-document-based-swiftui-applications`**

主渲染链路坚持纯 UIKit `UIViewController` + `CAMetalLayer` + `wgpu` Metal；仅在未来编写独立的纯 SwiftUI 系统扩展（如 App Intent 交互式 Snippet、WidgetKit / Control Center 扩展）时按需启用。

---

## 4. Xcode CLI / MCP 与 Ironside CLI / MCP 的分工

| 工具面 | 命令 / 入口 | 职责范围 |
| :--- | :--- | :--- |
| **Xcode MCP** | `xcrun mcpbridge`（STDIO JSON-RPC 2.0，按需配 `MCP_XCODE_PID`） | 在 Agent 客户端中挂载后，向 `device-interaction` 与 `audit-xcode-security-settings` 提供工程读写、构建设置与 Entitlements 修改以及真机/模拟器交互能力（需 Xcode 打开 `platform-shells/ios/IronsideDemoApp.xcodeproj`）。 |
| **Xcode CLI** | `xcodebuild`、`xcrun xctrace`、`xcrun simctl`、`xcrun devicectl`、`swiftc -typecheck`、`xcrun sirimetadataanalyzer` | 构建 `IronsideCore.xcframework` 与 `.app`（已集成在 `platform-shells/scripts/build-ios.sh`）、录制/解析 Instruments `.trace`、部署与抓取真机/模拟器日志、类型检查 Swift 薄壳（已集成在 `check-mobile-env.sh`）及校验 Siri 元数据。 |
| **Ironside CLI / MCP** | `is` / `is mcp`（见 `skills/ironside-cli`、`skills/ironside-protocol`） | 离线环境诊断（`is doctor`）、JSON Schema Draft 2020-12 导出与校验、`.ironside-trace` / Perfetto 回放，以及在线附着 Debug Mode 桌面应用并暴露 14 个 `ironside_*` MCP `2026-07-28` 工具（含 3 个嵌入式硬件工具）。 |

### 推荐落地顺序

1. 当前 iOS 真机冲刺阶段：在 Agent 客户端接入 `xcrun mcpbridge`，启用 `xctrace`、`device-interaction`、`app-resizability` 与 `audit-xcode-security-settings` 完成 ADR-0025 验收；
2. 首个真实业务应用稳定后：逐步引入 `App Intents`、`Siri` 与 `FoundationModels` 系统能力（`adopt-c-bounds-safety` 已落地于 `IronsideBridge.h`，后续新增 FFI 时同步维护）。
