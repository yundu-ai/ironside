# Ironside 项目全局上下文（CONTEXT.md）

> 本文档是 **跨 Agent / 跨 Session 的统一入场上下文**（当前版本：`v0.8.1`，Rust Edition 2024，`rust-version = 1.85`，22-crate 五层单向架构：19 个可发布 crate + 3 个 `publish = false` 内部/展示 crate）。
> 任何新开启的 Agent Session 在读完 `AGENTS.md` 后，先读本文件，再按需下钻 `.agents/rules/` 与 `docs/`。
>
> **🔁 会话成果沉淀铁律（防失忆规范）**：每次会话只要产出实质性成果（新增/修订 ADR、核心功能或架构重构落地、平台能力状态变化、关键工程缺陷修复、CI/门禁升级或新踩坑结论），**收尾前必须做一次成果沉淀，并主动检查是否需要同步更新本文件（`CONTEXT.md`）**，防止下一次开启新 Session 时遗忘最新架构边界、已修复问题与真实进度。

---

## 1. 项目定位与不可逾越的硬红线

1. **纯原生七端渲染框架（Agent-First + Human-First）**：
   - 官方生产渲染目标覆盖七大原生平台：**Windows / macOS / Linux / Android / iOS / HarmonyOS / Embedded MCU（ESP32-S3 / ESP32-C3 为首个参考实现，协议层 MCU 无关）**，外加 **Terminal TUI** 与 **Headless CLI / MCP**。
   - 核心与渲染器坚持 **零 Web 运行时、零 HTML / CSS / DOM / WebView**。
2. **生产零 Web 浏览器端与 Native Atom AOT 边界（ADR-0024 / ADR-0026）**：
   - **本项目不支持生产环境的 Web 浏览器端**。
   - 浏览器端 `wasm32` 仅允许处于默认关闭的 `wasm-debug-host` 调试特性门控之下用于开发态调试；**严禁生产打包构建上线后出现任何 Web 浏览器端 DOM、`web-sys`、`wasm-bindgen`、`js-sys`、WebView 主渲染或 `.html`/`.css`/`.js`/`.wasm` 胶水残留**（由 `ironside-xtask` 与 CI 强制守卫）。
   - 若未来支持类 Web DOM 声明式前端写法，唯一允许路径是 **编译期前端 → AOT 降低为各平台 Native Atom（GPU 渲染原子 + 平台原生控件原子）原生二进制**，绝不做 WebView DOM 第一支持。
   - `wasm32-wasip2` 仅用于无头 WASI 组件测试与 Wasmtime 插件沙箱（`ironside-plugins`）。
3. **语义优先（Semantic-First）**：
   - 应用状态、JSON Schema Draft 2020-12 类型化 `Action`、`Semantic Tree`（8 大标准语义族）、乐观并发 `Revision`、`EditLease`、Default-Deny `Capability` 与 `Approval` 全部沉淀在无 UI 的 `KernelApp` 中；人类交互与 AI Agent 调用统一收敛到 `Action`。
4. **工程纪律红线（最高优先级，详见 `AGENTS.md` 与 `.agents/rules/ironside-architecture.md` 第 2 节）**：
   - 22-crate 五层单向依赖，**第 4 层零横向依赖**（仅 `ironside-widget` -> `ironside-widget-macros` 依 ADR-0015 豁免）。
   - `crates/**/src/**/*.rs` 任何手写生产源文件严格 **`<= 500` 行**；零 `A/A.rs`（`module_inception`）；禁重复父目录前缀/后缀；禁同前缀平铺（同职责多文件必须收敛进子目录）；子目录单测统一放 `<module>/tests.rs`，单文件伴生测试放 `<file>_tests.rs`，全仓零 `#[path = "..."]`。
   - `platform-shells/{ios,android,harmonyos}` 非生成手写宿主文件（`.swift`/`.kt`/`.ets`/`.c`）严格 **`<= 600` 行**（建议 `<= 500` 行），通用 **Platform Embedder** 严禁硬编码示例/旗舰业务专属控件（由 `check-mobile-env.sh` 强制守卫，ADR-0054）。
   - 回答语言最高优先级：**全程使用简体中文**（代码注释可用英文）。
5. **核心职责边界、拆包策略与 DevTools 规范（详见 `.agents/rules/ironside-scope-and-boundaries.md`）**：
   - 坚持 **四圈层边界模型**：OS/硬件能力与引擎原语（含 `Position::Sticky`、完整 `WindowInsets`/`SafeArea`/`SystemBars`/Window/Display/OS 服务）必须由框架核心提供；上层 UI 模板（骨架屏、`AdSlot`、`BentoGrid` 等）、网络协议（HTTP/SSE）与业务 SDK 严禁进入核心。
   - **目标演进方向**：保持 `ironside-core` 单包与 `render/*` 多后端独立；将 `platform` 按 OS 物理拆为 `platform/{core,macos,windows,linux,ios,android,harmonyos}` 并收回 `mobile_bridge` 与 `SafeAreaInsets`；将 `updater` 与重型组件（`markdown`/`editor`/`dock`/`charts`）剥离至 `crates/extras/*`。
   - **已完成（2026-12-31 P0 / P1 / P2 + Web DevTools 闭环）**：
     - **P0（消除层级倒挂 + System UI 一等契约）**：新建 `ironside-core::system_ui`（`WindowInsets` / `SafeAreaInsets` / `KeyboardInsets` / `SystemBarsConfig` / `EdgeToEdgeMode` / `WindowDecorations` / `TitleBarMode` / `SystemAppearance` / `DisplayInfo` / `ScreenOrientation` / `HapticFeedbackKind` / `PlatformCapabilities`），下沉替换 `crates/ui/src/app_controller` 中的重复定义，扩展 `AppController::{set_window_insets, set_system_bars_config, set_display_info}`，并在 `ironside-platform` 与 `ironside::prelude` 统一导出；
     - **P1（核心瘦身与生态扩展边界）**：将 `updater`（含 Ed25519 + `rustls` HTTPS）从 `ironside-platform` 彻底剥离为独立可选包 `crates/extras/updater`（`ironside-updater`），使 `ironside-platform` 零 TLS/更新器依赖并纳入 `xtask` 分层/零 Web 门禁；为 `ironside-widget` 建立 `extra-charts` / `extra-editor` / `extra-dock` / `extra-markdown` / `extra-templates` 特性隔离（`--no-default-features` 零编重型领域组件与业务模板）；
     - **P2（原语下沉：`Position::Sticky`）**：在 `ironside-core::style::Position` 新增 `Sticky`，在 `ironside-engine` 落地共享 `StickyContext`（Taffy 保持文档流占位、`SceneBuilder` 四向视口夹紧与剔除保护、`HitTest` 逆变换与默认堆叠提升）；
     - **7 面板实时热更新 Web DevTools**：在 `ironside-debug::providers` 补齐 `Reactivity` 依赖图/热点探针（已接入 `ironside-reactivity`）及 `CacheMetricsProvider` / `StorageInspectorProvider` / `NetworkTraceSink` 零依赖契约；在 `ironside-devtools::web_server` 落地纯标准库回环 HTTP + RFC 6455 WebSocket 服务端与内嵌 7 面板单页 UI；在 `is dev` 接入 `--devtools`（alias `--debug`）与 `--devtools-port` 并与 `is dev --qr` 热更新循环联动（`xtask audit` 生产零 Web/Debug 残留门禁通过）。
   - **类浏览器 DevTools / Inspector**：允许并鼓励在 Layer 5（`ironside-devtools` / `ironside-cli`）构建全功能多面板工具（Elements/LayoutTree/SemanticTree、Performance、Console+ActionLog、Reactivity、Cache、Storage、Network），严格保持 `#[cfg(feature = "debug")]` Release 零残留，且应用层 Network/Storage 仅通过观测 Provider Trait 接入，不倒逼核心引入网络/ORM 依赖。

---

## 2. 二十二包五层单向架构速查

| 层级 | Crate | 核心职责与约束 |
| :--- | :--- | :--- |
| **Layer 1** | `ironside-reactivity`、`ironside-debug` | 零外部依赖响应式图（`Signal`/`Scope`/`Memo`/`Effect`/`batch` 无毛刺调度，零拷贝 `with`/`update`）与零残留调试原语 |
| **Layer 2** | `ironside-core` | 纯数据结构与协议：逻辑方向 `start`/`end` 样式、几何、`system_ui`（`WindowInsets`/`SafeAreaInsets`/`SystemBarsConfig`/`DisplayInfo`/`HapticFeedbackKind`）、`hardware`（`DisplayTarget`/`PixelFormat`/`HardwareInputEvent`/`HardwareDeviceDescriptor`/`HardwareBridgeStatus`）、字形级 `ShapedParagraph` 协议、多模态 `Clipboard`、Unicode CLDR 6 档复数 `i18n` 与轻量/可选 `icu4x` 格式化、8 大 `os_capabilities` 与 `MobileIslandSpec` 纯协议、`AccessibilityPreferences` 与增量 `A11yTreeUpdateDto`、`ViewportClass`、`NativeControlDescriptor`、8 大语义族、`Actor`/`Action`/`Revision`/`EditLease`/`Capability`/`Approval`、`RenderScene`、`Renderer` trait |
| **Layer 3** | `ironside-kernel`、`ironside-engine` | Sans-I/O 确定性 `AgentKernel`（含 8 大 OS 能力 `Capability`/`Approval`/`ActionLog` 治理融合与 NDJSON/SQLite `Action Log`）；UI `Runtime`（托管局部状态槽、统一 `RuntimeDirtyFlags`、单调纳秒自适应高刷动效引擎与 `prefers-reduced-motion` 降级、`GestureArena`、`ImeSnapshot`）、Taffy 增量与 RTL 镜像布局、`Position::Sticky`（`StickyContext`）、视口剔除 `SceneBuilder`、帧间局部脏区差分 `dirty_diff`、Hit Test |
| **Layer 4** | `ironside-platform`、`ironside-render-gpu`、`ironside-render-software`、`ironside-render-pdf`、`ironside-render-embedded`、`ironside-render-terminal`、`ironside-widget`、`ironside-widget-macros`、`ironside-plugins`、`ironside-protocol`、`ironside-updater` | 彼此零横向依赖（仅 `widget` -> `widget-macros` 豁免）。`platform` 已拆分 `winit-host` 与 `wasm-debug-host`，具备零子进程 8 大桌面 OS 能力、`MobileNativeIslandCoordinator`、6 类 AppKit/Win32/X11 `.native()` 控件（零 TLS/更新器依赖）；`updater`（`crates/extras/updater`）为独立可选的 Ed25519 + `rustls` HTTPS 自动更新器；`render-gpu` 落地 `CosmicTextLayoutEngine`、`R8`+`RGBA8` 双通道彩色 Emoji 图集与低 DPI 1/4px 子像素、独立渲染线程、`PipelineCache`、`ExternalTextureHandle` 与软件 Vulkan（Mesa Lavapipe）跨线程生命周期串行守卫 `SoftwareDriverPermit`；`render-software` 为纯 Rust CPU 兜底后端；`render-pdf` 为可选纯 Rust 分页 `RenderScene` 可检索矢量 PDF 1.4 导出与原生打印桥接（仅依赖 `ironside-core`）；`render-embedded` 为纯 Rust `#![no_std]` 第七生产目标嵌入式渲染器与 `BinaryV1` COBS+CRC-32 硬件预览帧协议（零默认依赖，可选 `scene` 本地光栅化，ADR-0044）；`widget` 涵盖优先推荐的 `ironside-widget-macros` `rsx!` 过程宏（基于 `rstml`，零运行期开销直编译至原生控件树）+ `ui!` + 流畅 Builder、`.native()` 6 控件、`AdaptiveScaffold`/`AdaptiveSheet` 与 `extra-{charts,editor,dock,markdown,templates}` 特性隔离；`protocol` 实现 MCP `2026-07-28` 与 22 个核心 Draft 2020-12 Schema |
| **Layer 5** | `ironside`、`ironside-ui`、`ironside-devtools`、`ironside-testing`、`ironside-cli` (`is`)、`ironside-xtask` | 可发布顶层轻量单一公开入口 `ironside`（`ironside::prelude::*`、卫生宏 `rsx!`、`run_window`、`AppBuilder`、`DesktopSession`、`HeadlessSession`，默认桌面开启 `a11y-accesskit`，零 `publish = false` 传递依赖，支持 `Platform Slice` 裁剪）；仓内展示门面 `ironside-ui`（`DesktopHost`、`WindowRegistry` 多窗口协同、`AppController`、58 符号分层 ABI、交互式 `ironside-gallery`、`Daypulse`、`workspace-pilot`、可选 `--features hot-reload` Level 1 资产热载 + `Action Log` 状态保活重启）；Inspector/Perfetto/时间旅行/`WcagAuditor`/7 面板回环 Web DevTools 服务端/Remote & Hardware `Live Preview`；生产隔离的无头 `TestHarness`/视觉黄金/属性模糊/6 项性能预算与公开可复现基准套件；统一 CLI（含引用公开单包 `ironside` 的 `is new` 三模板、`is doctor` 三态真源探测、`is dev --devtools`/`--qr`/`--target esp32` / `is hardware` / `is mcp` 14 个工具）；零外部依赖发版/打包/`bindgen`/`budget`/`audit`（8 合 1）/`cargo gate:*` 本地 CI 门禁编排工具链 |

> 发布边界：`ironside-ui`、`ironside-testing`、`ironside-xtask` 为 `publish = false`；其余 19 个可发布 crate（含顶层单一公开入口 `ironside`、`ironside-plugins`、`ironside-updater`）均已纳入三档 1.0 SemVer 稳定度契约（详见 `docs/STABILITY.md`），且已于 `v0.7.0` 全量发布至 crates.io，严禁反向依赖 `ironside-ui`。
>
> 通信边界：进程内 crate 之间保持 Rust 原生类型、trait 与内存通道（如 `KernelHandle`）直接调用；JSON-RPC 2.0（已于 `ironside-protocol` 落地，用于本机 IPC / CLI / MCP / Debug Mode）与未来的 gRPC 专用于跨进程、跨语言或远程接入边界，后续需要 gRPC 时在 `crates/protocol` 中以独立可选 Cargo feature 扩展。

---

## 3. 当前跨端真实进度与关键里程碑（详见 `FEATURE_MATRIX.md`）

> **当前优先级（2027-01-01）**　公网 `crates.io` **`0.7.0` 已全量发布（全部 19 个可发布 crate，含 `ironside`、`ironside-plugins`、`ironside-updater` 与 `ironside-cli`）**；HarmonyOS 已在物理 API 26 真机完成交互、中文 IME、键盘避让与屏幕朗读签收并晋升 `Verified`。当前优先推进 [iOS 真机终验](.scratch/native-release-validation/issues/08-ios-device.md)（按 [iOS 专项规格](.scratch/ios-daypulse-acceptance/spec.md) 完成手动触控、VoiceOver、后台恢复与实际呈现签收），Android TalkBack/`.native()` 终验与 ESP32 实板验证按设备就绪顺延。

### 各平台真实状态摘要

- **已验证（`Verified`，Tier 1）**：
  - **Headless / CLI / MCP**（`is`、`ironside-protocol`，MCP `2026-07-28` + 22 个核心 Draft 2020-12 Schema）、**Terminal TUI**（`ironside-render-terminal`）、**Headless WebAssembly**（`wasm32-wasip2`）。
  - **桌面三端（macOS / Linux / Windows）**：`wgpu`（Metal/DX12/Vulkan）+ `cosmic-text` + `winit` + 三端 6 类 `.native()` 控件与 `Native View Island` + 默认启用 `a11y-accesskit` + 8 大零子进程桌面 OS 能力 + 多模态 `Clipboard` + 双向拖放 + 全局 F12 Inspector + Debug Mode（Unix Socket & Win32 Named Pipe）+ 六端可分发打包（`ironside-xtask`）。
- **HarmonyOS（`Verified`，Tier 2）**：
  - 主嵌入路径为 ArkUI C-API `NodeContent` + `ContentSlot`（ADR-0048，`XComponent` Surface 保留为纹理/媒体与回退）；物理 **HUAWEI nova 16 (`EMA-AL00U`, API 26)** 已完成渲染、触控/滚动、中文九键拼音 IME、31s 后台恢复、键盘避让与系统屏幕朗读原生语义浮层全项签收（证据归档 `.scratch/harmonyos-arkui-node-embedding/evidence/physical-*.jpeg`）；`@ironside/shell` 本地 ohpm HAR 构建与 `is new --template six-platform` 工程闭环已完成（公开 ohpm 发布待凭据）。
- **iOS（`Partial`，Tier 1）**：
  - 6+1 模块化 `Platform Embedder` + CoreText `hvgl` 字体光栅化 + 8 大真原生 OS 能力 + 6 类 `.native()` UIKit 控件 + Apple Metal `IOSurface` `VerifiedZeroCopy` 硬件媒体 + Debug `IRONSIDE_PREVIEW_CLIENT`；物理 **iPhone 17 Pro (`iPhone18,1`, iOS 27.2.1)** 已实证 Release `.app` 零 WebKit、`xctrace Metal System Trace` 稳态 `ironside-scene-pass` **`61.17 µs`**（120Hz ProMotion、静止 `0` 空转帧、`0 Hitches`）与 6/6 Debug 自测全绿。
  - **升级 `Verified` 条件**：完成物理真机现场手动触控、中文拼音软键盘输入、VoiceOver 音频遍历、锁屏后台恢复与 USB/`iproxy` 扫码 **Live Preview** 终验签收。
- **Android（`Scaffold`，Tier 2）**：
  - 多模块 Gradle（`:app` APK + `:ironside-shell` AAR）、58 符号 JNI/Kotlin 声明式绑定、8 大 OS 能力回调与 `NotoSansCJK` 内存映射已落地；HONOR 90 GT（Android 16）已完成 Todo Demo 与 Daypulse 全链路真机冒烟。
  - **升级门禁**：补齐完整 TalkBack 签收、`.native()` 控件与 QR 预览实机签收及 Daypulse 状态持久化。
- **Embedded MCU — ESP32-S3 / ESP32-C3（`Partial`，Tier 3）**：
  - `#![no_std]` `ironside-render-embedded`（COBS+CRC-32 `BinaryV1`、MIPI DBI-2 RGB565 / SSD1306 Mono1、触摸驱动与紧凑位图字体）、`HardwarePreviewRelay`、`is hardware` / 3 个硬件 MCP 工具及 `bridge-esp-hal` / `standalone-esp-idf`（2 KB tile SRAM）已在宿主机全量验通；板端二进制入口保留 `compile_error!` 门控，待物理开发板 `espflash` 实机验证后逐板认证。

### 近期关键里程碑（2026-12-30 ~ 2027-01-01）

- **2026-12-30（ADR-0052 – ADR-0054 架构收口与工程治理）**：落地可发布 Layer 5 轻量单包入口 `crates/ironside` 与仓外 `is new` 三模板；确立桌面默认 `a11y-accesskit` 与 `Platform Slice` 裁剪（iOS 最小切片 134 传递依赖）；明确硬件媒体 `VerifiedZeroCopy`（Apple `IOSurface`）与 `ExplicitUploadFallback`（非 Apple）公开分级；收回自研 `dylib` Level 2 热补丁，收口为 Level 1 `<= 50ms` 资产热载 + `Action Log` 状态保活重启；落地通用 `Platform Embedder` `<= 600` 行硬门禁与 `xtask audit` 8 合 1 守卫；打通 **Live Preview** Fail-Loud 握手、多视口共享内核与 iOS Debug `preview-client` 接线；交付 4 模式 Agent-First 旗舰样板 `crates/ui/examples/workspace-pilot/` 与 `Daypulse` 单一真源。
- **2026-12-31（HarmonyOS 晋升 `Verified` + P0/P1/P2 边界收口 + 7 面板 Web DevTools）**：完成 HUAWEI nova 16 物理真机交互与屏幕朗读签收及 `@ironside/shell` 本地 HAR 闭环；落地 `ironside-core::system_ui`、`crates/extras/updater` 独立剥离、`ironside-widget` `extra-*` 特性隔离、引擎级 `Position::Sticky`（`StickyContext`）与 `is dev --devtools` 纯标准库回环 HTTP+WebSocket 7 面板 Web DevTools。
- **2027-01-01（`v0.7.0` 全量发布 + `cargo gate:*` + Lavapipe 并发 `SIGSEGV` 根治）**：全部 19 个可发布 crate 经 7 道统一发版门禁发布至 crates.io（`fc68b0c` / `v0.7.0`）；在 `ironside-xtask` 新增 `cargo gate:{crates,web,docs,native,android,ci,all}` 本地 CI 门禁编排器；在 `crates/render/gpu/src/renderer/software_guard.rs` 落地可重入且支持跨线程 `Drop` 的 `SoftwareDriverPermit`，彻底根除无头 Linux Mesa Lavapipe 并发 `SIGSEGV`。

---

## 4. 全仓单一真源（SSOT）总指挥索引表

> 每类事实仅在一个权威文档维护，由 `cargo gate:docs`（`check-quickstart.py` + `check-docs-ssot.py`）自动对账。其余文档只做摘要引用，禁止重复拷贝全量清单。

| 事实领域 | 唯一权威真源（SSOT） | 何时读取 |
| :--- | :--- | :--- |
| **版本号 / Crate 清单 / Feature** | 根 `Cargo.toml` + `crates/*/Cargo.toml` | 新增/拆分 Crate 或发版核对 |
| **全部命令（门禁 / CLI / 发版 / 平台脚本）** | [`docs/COMMANDS.md`](docs/COMMANDS.md) | 查任何 `cargo gate:*`、`is`、`xtask` 或构建脚本命令 |
| **架构分层、500 行红线与编码规范** | [`.agents/rules/ironside-architecture.md`](.agents/rules/ironside-architecture.md) & [`ironside-scope-and-boundaries.md`](.agents/rules/ironside-scope-and-boundaries.md) | 修改 `crates/` 前必读 |
| **官网与文档站规范** | [`.agents/rules/web-architecture.md`](.agents/rules/web-architecture.md) | 修改 `apps/web/` 前必读 |
| **平台支持状态与验收进度** | [`FEATURE_MATRIX.md`](FEATURE_MATRIX.md) | 评估或升级平台状态时必核对 |
| **领域术语与命名口径** | [`GLOSSARY.md`](GLOSSARY.md) | 设计 API、写文档/ADR 时核对 |
| **1.0 稳定度契约与发版流程** | [`docs/STABILITY.md`](docs/STABILITY.md) & [`docs/RELEASE.md`](docs/RELEASE.md) | 评估公共 API 兼容性与发版时核对 |
| **公开 Agent Skills（`rsx!` / 架构 / CLI / 硬件 / 协议）** | `skills/`（软链至 `.agents/skills` & `.claude/skills`）：`ironside-rsx`、`ironside`、`ironside-cli`、`ironside-hardware`、`ironside-protocol` | 写 `rsx!` 界面、跑 CLI、调试 ESP32 或 MCP 时按需读取 |
| **历史 ADR 与踩坑避坑指南** | Git 历史 `3856a9a^:docs/adr/`（`001`–`0054`）与 [`docs/avoiding-pitfalls-guide/`](docs/avoiding-pitfalls-guide/) | 追溯历史决策或排查构建/CI/契约坑时查阅 |
| **原生平台宿主与本地 Issue 跟踪** | [`platform-shells/`](platform-shells/) 与 `docs/agents/` / `.scratch/<feature>/` | 移动端/鸿蒙开发或拆解多步骤验收任务时查阅 |

---

## 5. 高频质量门禁速查（完整命令清单见 [`docs/COMMANDS.md`](docs/COMMANDS.md)）

```bash
cargo gate:crates      # 对应 ci.yml `check`（fmt / 8/8 audit / 全平台+WASM Clippy / 全测试 / 示例 / bindgen）
cargo gate:web         # 对应 web.yml `web`（apps/web: typecheck / test / build，本地额外执行 oxlint）
cargo gate:docs        # 对应 ci.yml `docs-check`（单源元数据 + 零死链 + 命令/版本对账）
cargo gate:native      # 对应 ci.yml `native-desktop`（含 budget 与 macOS iOS Sim 静态库）
cargo gate:android     # 对应 ci.yml `android-check`（自动探测 ANDROID_HOME/NDK）
cargo gate             # 完整复刻 ci.yml（docs + crates + native + android）
cargo gate:all         # 全仓门禁（ci.yml + web.yml）
```
