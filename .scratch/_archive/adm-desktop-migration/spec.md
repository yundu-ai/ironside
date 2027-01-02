# ADM 桌面端完全迁移至 Ironside：框架能力缺口与补齐计划

**Status:** done

关联项目：`adownloadmanager`（`/Users/cyrus/codes/hubs/adownloadmanager`）的桌面端迁移计划（`.scratch/ironside-desktop/spec.md` 与 `docs/adr/0014-strangler-migration-desktop-to-ironside.md`）。

---

## 问题陈述

`.scratch/adm-adoption/` 中的 46 张工单已全部完成，Ironside 0.5 已经具备文本编辑与 **IME**、虚拟化 `DataTable`、模态浮层与右键菜单、**ExternalDrop**（`WindowEvent::DroppedFile`）、安全 SVG 子集解析（**VectorGraphic**）、运行时 `ThemeTokens` 以及 `HostExtensionHooks::on_close_requested`。基于当前底座，`adownloadmanager` 已跑通试点壳 `apps/desktop-ironside`。

对照 `adownloadmanager/apps/desktop` 全量桌面能力逐项核对后，Ironside 仍存在三项具体能力缺口，直接影响 ADM 桌面端的缩略图/二维码展示、独立子窗口体系以及系统主题自适应与视口响应：

1. **位图解码与运行时纹理同步**：`crates/core` 已有 `ImageId`、`WidgetNode::image_with_alt` 与 `DrawCall::Image`，`crates/render-gpu` 已有 `GpuRenderer::upload_rgba_texture` 与 `remove_rgba_texture`，但缺少内置的 PNG/JPEG 位图解码入口，且 `DesktopApp` / `WinitHost` 尚未向应用暴露将 RGBA8 位图同步至 **GPU Renderer** 的通道。ADM 的站点抓取缩略图网格与发布账号扫码登录弹窗依赖此能力。
2. **`WinitHost` 真实多系统窗口**：`crates/ui/src/desktop_host/window_registry.rs` 仅提供内存级逻辑注册表；`crates/ui/src/desktop_host/winit_host.rs` 中的 `WinitRunner` 目前只持有单个 `Option<Arc<Window>>`，在 `window_event` 中忽略 `_window_id`。同时 `WindowConfig` 与 `WindowController` 缺少置顶、无边框、最小尺寸、启动最小化与窗口拖拽等配置。ADM 的悬浮拖放篮、**Download Offer** 确认窗、独立进度窗与下载完成窗需要真实 OS 多窗口。
3. **宿主系统主题跟随与窗口尺寸事件**：`WinitHost` 尚未将 `WindowEvent::ThemeChanged` 与启动时系统色板同步到 `ironside_widget::set_system_color_scheme`，`ThemeState` 仅支持单一 `custom: Option<ThemeTokens>`，在 `ThemeMode::System` 下切换系统主题时无法自动在应用自定义的浅色/深色色板之间切换；此外 `WinitHost` 缺少窗口尺寸变更回调，导致试点壳依赖 500ms 定时 `Tick` 轮询 `app.logical_size()`。

## 解决方案与架构边界

- **严守五层单向依赖（`.agents/rules/ironside-architecture.md`）**：
  - 第 2 层 `ironside-core` 保持极简纯数据依赖，仅承载 `ImageId`、RGBA8 图像数据描述及 `WidgetNode::image_with_alt`。
  - 位图解码（将依赖树中已存在的 `image` 0.25.9 提升为直接依赖，启用 `default-features = false` 与 `png`、`jpeg` 特性）放在第 3 层 `ironside-engine` 的可选 `bitmap` feature 下，与既有 `svg` feature 的组织方式保持一致。
  - 运行时纹理上传与生命周期同步在 `ironside-ui` 的 `DesktopApp` / `WinitHost` 完成，桥接至 `GpuRenderer::upload_rgba_texture` 与 `remove_rgba_texture`；**Terminal Renderer** 继续按既有 alt-text 语义降级呈现。
- **真实 OS 多窗口收敛到 `WinitHost` 与 `ironside-platform`**：
  - 在 `ironside-platform` 扩展 `WindowConfig` 与 `WindowController`，支持最小尺寸、置顶、无装饰、启动最小化与无边框窗口拖拽；`WebWindowController` 对桌面专属能力继续返回显式 `WindowControlError::Unsupported`。
  - `WinitHost` 以 `HashMap<winit::window::WindowId, ...>` 管理主窗口与子窗口，每个窗口拥有独立的 `Arc<Window>`、`WinitWindowController`、`GpuRenderer`、`DesktopApp`、**ExternalDrop** 与可选 AccessKit 适配器，并通过 `DesktopEventProxy` 暴露动态打开、聚焦、隐藏与关闭子窗口的能力。
- **系统主题与尺寸通知**：
  - `ThemeState` 支持注册成对的自定义浅色/深色 `ThemeTokens` 调色板，`ThemeMode::System` 根据宿主 `SystemColorScheme` 自动在自定义双色板间解析。
  - `WinitHost` 在窗口就绪及收到 `WindowEvent::ThemeChanged` 时同步 `SystemColorScheme`，并在窗口尺寸变更时通过宿主钩子通知应用。
- **发版节奏**：
  - Ironside 先完成 0.5.1 发版（包含已本地提交的 `3b9dae0` 浮层命中测试/光标修复与 `70ea9aa` `on_close_requested` 钩子）；后续每补齐一批缺口即发布一个新版本，供 ADM 迁移分支解除临时 `[patch]` 并回落到正式发布版本。

## 不在范围内

- ADM 的移动端（iOS / Android）与鸿蒙（HarmonyOS NEXT）宿主能力。
- Ironside 内置国际化/locale 管理（ADM 复用自身纯 Rust `i18n` 模块，通过 **Signal** 驱动重建）。
- 文件拖放（`WindowEvent::DroppedFile` 已接入 `WinitHost`）与 SVG 图标子集（`adm-adoption` 工单 36 已交付）。

## 工单清单

| 工单 | 主题 | 解除 ADM 侧阻塞 |
|---|---|---|
| [01](issues/01-bitmap-decode-and-texture-sync.md) | PNG/JPEG 位图解码与 `DesktopApp`/`WinitHost` 纹理同步 | `adownloadmanager/.scratch/ironside-desktop/issues/07-site-grabber.md`、`08-creator-publish-and-accounts.md` |
| [02](issues/02-winit-multi-window-host.md) | `WinitHost` 真实多系统窗口与子窗口属性控制 | `adownloadmanager/.scratch/ironside-desktop/issues/09-multi-window-and-drop-target.md` |
| [03](issues/03-host-system-theme-and-resize-events.md) | 宿主系统主题同步、自定义双色板与窗口尺寸回调 | `adownloadmanager/.scratch/ironside-desktop/issues/01-theme-i18n-and-shell-foundation.md`（OS 实时 `System` 主题与去除轮询） |

## 测试决策

- 位图解码：在 `ironside-engine` 单元测试中验证 PNG/JPEG 内存字节解码、尺寸/像素上限保护与损坏输入错误返回；在 `ironside-render-gpu` 无头测试与 `ironside-ui` `DesktopApp` 测试中验证 `ImageId` 纹理注册、更新、移除与 `WidgetNode::image_with_alt` 的 **RenderScene** 输出。
- 多窗口：在 `WindowRegistry` 与 `WinitHost` 路由逻辑的单元测试中验证多窗口创建、按 `WindowId` 分发输入与 **ExternalDrop**、独立 `CloseAction` 策略以及子窗口关闭后的资源清理；补充桌面多窗口手动验收示例或脚本。
- 系统主题与尺寸事件：在 `ironside-widget` 测试自定义浅色/深色色板在 `Light`、`Dark`、`System` 切换时的解析结果；在 `ironside-ui` 测试 `DesktopApp` 尺寸变更通知。
- 所有提交均通过 `.agents/rules/ironside-architecture.md` 规定的全套质量门禁（`fmt`、本机/Linux/Windows/wasm32 `clippy` 与 `test`、`cargo build -p ironside-ui --examples`）。
