# 03: Platform Host AccessKit 桌面适配层与无窗口双向协议转换

**What to build:** 在第 4 层 `crates/platform` 中以可选 Cargo feature `a11y-accesskit` 接入 `accesskit = "=0.25.0"` 与 `accesskit_winit = "=0.34.0"`（匹配 `winit 0.30` 与 workspace MSRV `1.85`），落地平台无关 `AccessibilityHost` / `MockAccessibilityHost`、纯无窗口 `accesskit::TreeUpdate` / `ActionRequest` 双向转换器与 `WinitAccessKitAdapter`，并确保 macOS / Linux / Windows 三目标纯 Rust 零 C 依赖交叉编译通过。

**Blocked by:** `01: 核心无障碍投影、稳定节点 ID、增量差分与跨端 DTO 契约`

**Status:** ready-for-agent

## 实现范围

- [ ] 在 `crates/platform/Cargo.toml` 新增可选 feature `a11y-accesskit = ["dep:accesskit", "dep:accesskit_winit"]`：
  - 锁定 `accesskit = "=0.25.0"` 与 `accesskit_winit = { version = "=0.34.0", default-features = false, features = ["accesskit_unix", "async-io", "rwh_06", "winit/x11", "winit/wayland"] }`（规避 `0.25.1+`/`0.34.1+` 抬升 MSRV 至 `1.87` 的问题，同时保证 Linux AT-SPI 走纯 Rust `zbus + async-io` 零 C 库依赖）
  - 确认 `crates/platform` 仅依赖 `ironside-core` + `winit` + 平台绑定 + 可选 AccessKit，严禁引入 `ironside-engine`、`ironside-kernel` 或其他第 4 层 Crate
- [ ] 新增 `crates/platform/src/a11y/mod.rs`（始终编译，零 AccessKit 强依赖）并通过 `crates/platform/src/lib.rs` 公开导出：
  - 定义平台无关 `AccessibilityHost` Trait（`is_active`、`push_update`、`drain_actions`）与记录全部推送增量及注入模拟动作的离线 `MockAccessibilityHost`，支撑无窗口 CI 回归
- [ ] 新增 `crates/platform/src/a11y/convert.rs`（`#[cfg(feature = "a11y-accesskit")]`，纯函数零 OS 窗口依赖）：
  - 实现 `to_accesskit_update(update: &AccessibilityTreeUpdate, scale_factor: f32) -> accesskit::TreeUpdate`：完整映射 8 大族 `Role`、`State`（`disabled`/`checked`/`Toggled`/`expanded`/`selected`/`readonly`/`modal`/`busy`/`heading_level`）、`LiveRegionPoliteness` → `accesskit::Live`、`supported_actions` → `Node::add_action`、逻辑→物理像素 `accesskit::Rect`（`x0, y0, x1, y1`），并使用 `accesskit::TreeInfo`（禁止使用已弃用的 `Tree` 以满足 `-D warnings`）与 `accesskit::TreeId::ROOT`
  - 实现 `from_accesskit_action(request: &accesskit::ActionRequest, tree: &AccessibilityTree) -> Option<A11yActionRequestDto>`：将 `Action::Focus`、`Blur`、`Click`、`SetValue`（`ActionData::Value`/`NumericValue`）、`Increment`、`Decrement`、`Expand`、`Collapse` 解析为带目标 **SemanticKey** 的平台无关请求
- [ ] 新增 `crates/platform/src/a11y/winit_adapter.rs`（`#[cfg(feature = "a11y-accesskit")]`）：
  - 封装 `WinitAccessKitAdapter`（内部持有 `accesskit_winit::Adapter` 与 `active: bool` 状态），要求调用方在窗口保持 `with_visible(false)` 时通过 `Adapter::with_event_loop_proxy` 完成挂载
  - 提供 `process_window_event(&mut self, window: &Window, event: &WinitWindowEvent)`、`handle_accesskit_event(...)`（响应 `InitialTreeRequested` / `AccessibilityDeactivated` / `ActionRequested`）与 `update_if_active` 增量推送封装

## 架构边界与关键文件

- **五层依赖红线**：第 4 层 `crates/platform` 仅单向依赖第 2 层 `ironside-core`，与 `crates/engine`、`crates/render-gpu`、`crates/render-terminal`、`crates/plugins`、`crates/protocol` 严格零依赖
- **重点锚定文件**：
  - `crates/platform/Cargo.toml`、`crates/platform/src/lib.rs`
  - `crates/platform/src/a11y/{mod,convert,winit_adapter,tests}.rs`

## 验收与测试标准

- [ ] 无窗口单元测试验证 `to_accesskit_update` 输出的真实 `accesskit::TreeUpdate`：首次推送含 `TreeInfo` 与 `TreeId::ROOT`，增量更新不含已移除节点、父子节点列表一致、HiDPI `scale_factor = 2.0` 下物理矩形坐标精确翻倍
- [ ] 无窗口单元测试验证 `from_accesskit_action` 准确转换全部 8 类辅助操作（含 `SetValue` 文本与数值载荷）并安全忽略未知节点 ID
- [ ] 在默认特性与 `--features a11y-accesskit` 两种组合下，macOS、`x86_64-unknown-linux-gnu` 与 `x86_64-pc-windows-msvc` 三目标 `clippy -D warnings` 全部 0 警告

## 门禁清单

- [ ] `cargo fmt --all -- --check`
- [ ] 默认特性与 `-p ironside-platform --features a11y-accesskit` 下的三目标 `cargo clippy --all-targets --locked -- -D warnings`
- [ ] `cargo test -p ironside-platform --locked` 与 `cargo test -p ironside-platform --features a11y-accesskit --locked`，且单文件 ≤ 500 行

## Comments
