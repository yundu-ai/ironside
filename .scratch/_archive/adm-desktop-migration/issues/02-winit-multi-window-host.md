# 02: WinitHost 真实多系统窗口与子窗口属性控制

**What to build:** 将 `crates/ui/src/desktop_host/winit_host.rs` 从单窗口实现升级为真实操作系统多窗口宿主，并补齐 ADM 独立子窗口（悬浮拖放篮、**Download Offer** 确认窗、独立进度窗、下载完成窗）所需的平台窗口配置与控制接口。`WinitRunner` 以 `HashMap<winit::window::WindowId, ...>` 管理主窗口与动态打开的子窗口，接入每窗口独立的 `DesktopApp`、`GpuRenderer`、`WinitWindowController`、**ExternalDrop** 投递、光标与 **IME** 同步、可选 AccessKit 适配器以及每窗口 `CloseAction` 回调，并允许应用在运行期通过事件循环代理动态创建、聚焦、隐藏与关闭子窗口。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 扩展 `crates/platform` 中的 `WindowConfig`（保持 `Default` 与向后兼容）：支持 `min_width`/`min_height`、`always_on_top`、`decorations`、`start_minimized` 等窗口创建属性，并在 `WinitHost` 创建窗口时正确映射至 `winit::window::WindowAttributes`
- [x] 扩展 `crates/platform` 中的 `WindowController`（及 `WinitWindowController` / `WebWindowController`）：补充 `set_minimized`、`set_always_on_top`、`drag_window`（支撑无边框悬浮拖放窗拖动）；`WebWindowController` 对桌面专属能力返回 `WindowControlError::Unsupported`
- [x] 重构 `WinitRunner` 持有以 `winit::window::WindowId`（及逻辑 `WindowHandle` 映射）为键的多窗口表，每个窗口维护独立的 `Arc<Window>`、`WinitWindowController`、`GpuRenderer`、`DesktopApp`、`cursor_pos` 与 `a11y_adapter`，并在 `window_event` 中严格按 `window_id` 路由所有输入、**ExternalDrop**、缩放与重绘事件
- [x] 暴露多窗口宿主控制接口（经由 `DesktopEventProxy` 或专用 `WindowHostHandle`）：支持在运行期按 `WindowConfig` + 根 **Component** 创建子窗口、按 `WindowHandle` 聚焦/显示/隐藏/关闭子窗口、更新子窗口标题以及向指定窗口注入自定义更新
- [x] 支持按 `WindowHandle` 区分的 `on_close_requested` 回调与 `CloseAction`（`Close` / `Hide` / `Ignore`）：主窗口关闭可配置为隐藏到托盘，子窗口关闭仅销毁该子窗口并释放对应 `GpuRenderer` **Surface** 与 **Widget Tree**，仅在显式退出或主窗口关闭策略为退出时结束事件循环
- [x] 多窗口下正确维护全局 `ControlFlow`（取所有活跃窗口 `DesktopApp::next_deadline()` 的最早截止时间），确保每个窗口的光标闪烁与动画独立推进
- [x] 补充单元测试验证多窗口注册、按 `WindowHandle`/`WindowId` 精准事件与 **ExternalDrop** 路由、子窗口关闭资源清理、以及 `WindowConfig`/`WindowController` 新字段与错误契约；提供可运行的多窗口桌面验收场景（含置顶无边框子窗口）
- [x] 严守单文件 ≤ 500 行规范（必要时按 `winit_host/{mod,window_state,events}.rs` 拆分），并通过全套本机、Linux/Windows 交叉与 wasm32 门禁

## 关联下游

- 解除阻塞：`adownloadmanager/.scratch/ironside-desktop/issues/09-multi-window-and-drop-target.md`（**Download Offer**、悬浮拖放篮、独立进度窗、下载完成窗）
