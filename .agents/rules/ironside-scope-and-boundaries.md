---
name: ironside-scope-and-boundaries
description: Ironside 核心职责边界（四圈层模型）、Workspace 拆包红线与 DevTools/Inspector 规范。
---

# Ironside 核心架构边界、拆包策略与 DevTools 规范

所有新增能力立项、Crate 拆分、平台接入、控件增删与 DevTools 设计必须遵守本规范。

## 1. 三条裁判法则

1. **OS / 硬件耦合**：涉及系统私有 API、窗口/显示管线、输入法、读屏器、内核权限 → **框架核心提供（Ring 1/2）**。
2. **引擎原语**：强依赖 Taffy 布局坐标、Scene 裁剪合成、HitTest、字形排版、零拷贝纹理 → **引擎层提供（Ring 1）**。
3. **机制而非策略**：框架只提供机制、原生桥接与无头语义契约；商业皮肤、业务模板、网络协议与领域 SDK → **外置生态或应用层（Ring 4）**。

## 2. 四圈层职责边界

- **Ring 1（引擎内核，必须做）**：布局与原生 `Position::Sticky`（下沉至 `core::style` + `engine`，禁止仅靠 Widget 估算高度模拟）；物理滚动与滚动条；字体/Shaping/CJK/BiDi/Emoji/SVG 直绘/位图解码；变高虚拟滚动与 `LazyRoute`/`LazyAsset`/插件懒激活；输入/手势竞技场/IME/快捷键；响应系统外观的 Token 机制；`AgentKernel`/`SemanticTree`/`Action`/`Approval`。
- **Ring 2（平台与 System UI，一等公民）**：Window/Display（多窗、装饰、`TitleBar`、多屏、DPI、高刷、屏幕方向）；完整 `WindowInsets`（`status_bar`/`navigation_bar`/`home_indicator`/`display_cutout`/`system_gestures`/`ime` `KeyboardInsets`/`caption_bar` → `SafeArea`）与 `SystemBars`/`EdgeToEdge`；`application`/`lifecycle`/`ime`/`clipboard`/`drag_drop`/`accessibility`/`appearance`/`cursor`/`haptics`/`notification`/`dialog`/`menu`/`permission`/`share`/`capability`；工程工具链（`cli`/`xtask` 零运行时渗透）与插件扩展点机制。
- **Ring 3（灰色地带，只做协议/原生桥接）**：音视频与字幕仅提供零拷贝纹理管线、`MediaProvider` 协议与字幕叠层（禁内置 FFmpeg/DRM）；表单/日期/颜色仅提供无头原语与 `.native()` 桥接；上传下载仅提供文件选择/拖拽句柄（禁 HTTP multipart/OSS SDK）；自动更新独立为 `crates/extras/updater`。
- **Ring 4（坚决不做）**：AI 对话 SSE 流/HTTP 客户端/ORM；骨架屏、`AdSlot`、`BentoGrid`、`Carousel`、`CardStack` 等上层模板；`CodeEditor`/`DockWorkspace`/`StreamingMarkdown`/`Charts` 归入可选生态包 `crates/extras/*`。

## 3. Workspace 拆包红线与演进路线

1. **禁止拆碎 `ironside-core`**（防 Rust 孤儿规则与 SemVer 爆炸）；`window`/`display`/`system_ui`/`insets`/`input`/`a11y` 收敛于零 OS SDK 依赖的 `platform/core`（目标演进形态）。
2. **按 OS 物理拆分平台后端（后续 P1 目标）**：规划将 `crates/platform` 按 OS 物理拆为 `crates/platform/{core,macos,windows,linux,ios,android,harmonyos}` 并收回 `mobile_bridge` 与 `SafeAreaInsets`；`terminal` 保持为 `crates/render/terminal`，多渲染后端（`gpu`/`software`/`embedded`/`terminal`/`pdf`）保持独立零横向依赖；`gesture` 留在 `engine`。
3. **分阶段演进状态**：
   - **已完成**：**P0**（`WindowInsets`/`SafeAreaInsets`/`SystemBarsConfig`/`DisplayInfo`/`HapticFeedbackKind` 等已下沉至 `ironside-core::system_ui`）、**P2**（原生 `Position::Sticky` 已下沉至 `ironside-core::style` + `ironside-engine` `StickyContext`），以及 **P1 首批**（`crates/extras/updater` 独立剥离与 `ironside-widget` `extra-{charts,editor,dock,markdown,templates}` 特性隔离）；
   - **后续 P1 目标拆分**：按 OS 物理拆分 `crates/platform/*` 并将重型组件（`markdown`/`editor`/`dock`/`charts`）进一步独立拆包至 `crates/extras/*`。

## 4. DevTools / Inspector 规范

1. **Release 零残留**：运行时仅通过 `ironside-debug`（`#[cfg(feature = "debug")]`）发射探针，Release 零开销零残留。
2. **探针分离**：禁止为做 Network/Storage 面板而在核心引入 HTTP/ORM 依赖，一律通过 `StorageInspectorProvider` / `NetworkTraceSink` / `CacheMetricsProvider` 接入。
3. **宿主机 Web DevTools 合法**：`is dev --devtools`（alias `--debug`）在开发机本地提供 `127.0.0.1` HTTP + WebSocket 热更新 7 面板网页（`Elements`/`Performance`/`Console & ActionLog`/`Reactivity`/`Cache`/`Storage`/`Network`），严格隔离于 Layer 5（`ironside-devtools`/`ironside-cli`），不违反目标 App 生产零 Web 红线。
