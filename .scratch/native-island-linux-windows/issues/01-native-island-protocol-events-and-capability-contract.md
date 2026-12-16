# 01: 演进 NativeViewHost 契约、事件通道、能力协商与 macOS 适配对齐

**What to build:** 将 `crates/platform/src/native_island.rs` 迁移为高内聚的 `crates/platform/src/native_island/mod.rs`，在不破坏既有 `NativeViewHost` 五个必需方法的前提下，以带默认实现的方法增量补齐视口刷新（`update_viewport`）、入站事件拉取（`drain_events`）与能力查询（`capability`）；定义 `NativeIslandEvent`、`NativeIslandCapability`、`NativeIslandError`、`FallbackNativeViewHost` 及 `NativeIslandManager` 统一事件/销毁方法，并对齐既有 `MacOsNativeViewHost`。

**Blocked by:** None

**Status:** ready-for-agent

## 模块与接口设计

- **目录重组与依赖对齐**：
  - 将 `crates/platform/src/native_island.rs` 迁至 `crates/platform/src/native_island/mod.rs`；取消外层 `windows` / `linux` 模块的整体 `#[cfg(target_os)]` 门控，改为在各自子模块内部仅门控真实 FFI，确保纯逻辑单测全平台可运行且零告警。
  - 在 `crates/platform/Cargo.toml` 声明 `raw-window-handle = "0.6"`（复用 `Cargo.lock` 既有 `0.6.2` 与 `winit 0.30` 对齐，零新重依赖）。
- **契约与能力模型（`crates/platform/src/native_island/mod.rs`）**：
  - 定义 `NativeIslandUnsupportedReason`（`WaylandNoForeignChildEmbed` / `UnsupportedWindowHandle` / `PlatformUnavailable`）、`NativeIslandCapability`（`supported`、`z_order_always_on_top`、`native_ime`、`unsupported_reason`）、`NativeIslandEvent`（`TextChanged` / `Focused` / `Blurred`）与实现 `Display + std::error::Error` 的 `NativeIslandError`。
  - 在 `NativeViewHost` 增量添加默认方法：`update_viewport(&mut self, logical_size: Size<f32>, scale_factor: f32)`、`drain_events(&mut self) -> Vec<NativeIslandEvent>` 与 `capability(&self) -> NativeIslandCapability`（默认返回 `full_native()`）。
  - 实现 `FallbackNativeViewHost`：携带显式受限 `NativeIslandCapability`，所有写入/销毁方法安全幂等，且 `drain_events()` 永不发射 `Focused`。
- **`NativeIslandManager<H>` 与 `MacOsNativeViewHost` 对齐**：
  - 为 `NativeIslandManager` 新增 `update_viewport`、`process_host_events`（消费宿主事件、驱动 `on_native_focus` / `on_native_blur` / `on_native_text_changed` 并返回去重文本变更）、`destroy_all`（按 `WidgetId` 确定性顺序清理并归零焦点）及 `Drop` 兜底调用 `destroy_all()`。
  - 为 `MacOsNativeViewHost`（`crates/platform/src/native_island/macos.rs`）实现 `update_viewport`（更新 `content_height` 并同步活跃视图 Cocoa 矩形）、`drain_events`（基于既有 `poll_texts` 与 `is_field_focused` 追踪状态差分）与 `Drop`（遍历 `removeFromSuperview()` 消除残留视图）。
  - 在 `crates/platform/src/lib.rs` 重新导出新增公共类型；保持 `MockNativeViewHost` 与 `crates/ui/tests/native_view_island.rs` 零修改直接通过。

## 涉及文件

- `crates/platform/Cargo.toml`
- `crates/platform/src/lib.rs`
- `crates/platform/src/native_island/mod.rs`（取代 `native_island.rs`）
- `crates/platform/src/native_island/macos.rs`

## 验收清单

- [ ] `native_island/mod.rs` 目录重组完成，单文件 ≤ 500 行，无 `#[path = "..."]` 属性
- [ ] `NativeViewHost` 默认方法与 `NativeIslandEvent` / `Capability` / `Error` / `FallbackNativeViewHost` 定义完整并完成 `Display`/`Error` 实现
- [ ] `NativeIslandManager::process_host_events`、`destroy_all` 与 `Drop` 确定性销毁单测通过（覆盖焦点清理、`FallbackNativeViewHost` 永不持焦与 `MockNativeViewHost` 向后兼容）
- [ ] `MacOsNativeViewHost` 补齐 `update_viewport`、`drain_events` 与 `Drop` 清理，`native-island-macos` 示例零告警编译通过
- [ ] `cargo test --workspace --locked` 与三目标 `cargo clippy --workspace --all-targets --locked -- -D warnings` 全绿

## 实现与验证步骤

1. 迁移 `native_island.rs` → `native_island/mod.rs`，补充事件、能力、错误与 `FallbackNativeViewHost` 定义及单测。
2. 扩展 `NativeIslandManager` 与 `MacOsNativeViewHost`（含 `Drop` 清理）并更新 `crates/platform/src/lib.rs` 导出。
3. 执行本机测试与 macOS / Linux / Windows 三目标 `clippy -D warnings` 门禁验证。

## Comments

- 本 Issue 完成后，Issue 02（Windows Win32）与 Issue 03（Linux X11/Wayland）可并行推进。
