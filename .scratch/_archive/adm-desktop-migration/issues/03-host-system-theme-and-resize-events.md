# 03: 宿主系统主题同步、自定义双色板与窗口尺寸变更回调

**What to build:** 补齐 `WinitHost` 与 `ironside-widget` 主题系统的两项桌面宿主缺口，使应用能够原生支持自定义配色（如 ADM 的 Forest & Pale-Lime）在 `ThemeMode::System` 下实时跟随操作系统浅色/深色外观切换，并消除应用通过后台定时轮询获取窗口尺寸的变通代码。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 在 `crates/core/src/theme.rs` 与 `crates/widget/src/theme.rs` 中支持注册成对的自定义调色板（如 `ThemePalette { light: ThemeTokens, dark: ThemeTokens }` 与 `set_custom_theme_palette`），保留既有 `set_custom_theme(ThemeTokens)` 兼容；当设置了自定义调色板时，`ThemeMode::Light`、`ThemeMode::Dark` 与 `ThemeMode::System` 均按自定义浅色/深色令牌解析，`set_theme_mode` 切换模式时保留已注册的自定义调色板
- [x] 在 `WinitHost` 窗口创建完成时读取 `window.theme()` 初始化 `ironside_widget::set_system_color_scheme`，并在收到 `winit::event::WindowEvent::ThemeChanged(theme)` 时实时更新 `SystemColorScheme` 并触发受影响窗口重绘
- [x] 在 `HostExtensionHooks` 中补充窗口尺寸变更通知钩子（如 `on_window_resized` 或在 `DesktopApp` 上暴露响应式视口尺寸 **Signal**），使应用在窗口缩放或 DPI 变化时即刻同步内部布局参数（如 `DataTable` 可视高度），无需使用定时 `Tick` 轮询
- [x] 单元测试覆盖：自定义浅色/深色双色板在 `Light` / `Dark` / `System` 及 `SystemColorScheme` 变化时的令牌解析与 **Signal** 通知；窗口缩放时的回调或视口尺寸更新
- [x] 通过全套质量门禁（`fmt`、本机/Linux/Windows/wasm32 `clippy`、`cargo test --workspace`）

## 关联下游

- 供 `adownloadmanager/.scratch/ironside-desktop/issues/01-theme-i18n-and-shell-foundation.md` 接入实时系统主题跟随并移除试点壳中 `AppEvent::Tick` 的 500ms 尺寸轮询
