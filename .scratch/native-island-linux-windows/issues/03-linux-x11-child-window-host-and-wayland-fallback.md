# 03: Linux X11 真实子窗口宿主（纯 Rust `x11rb`）与 Wayland 显式降级契约

**What to build:** 将 `crates/platform/src/native_island/linux.rs` 拆分为 `linux/{mod,model,x11_ffi,tests}.rs`，基于纯 Rust `x11rb`（零 C 工具链依赖）在 `#[cfg(target_os = "linux")]` 下实现真实 X11 `INPUT_OUTPUT` 嵌入子窗口宿主，同时按 `ADR-0011` 为 Wayland 定义严格能力报错（`UnsupportedOnWayland`）与显式安全降级（`WaylandFallbackHost`）双模式契约，并暴露全平台可测的 `X11HostCore<B>` 离线 Seam。

**Blocked by:** `01: 演进 NativeViewHost 契约、事件通道、能力协商与 macOS 适配对齐`

**Status:** ready-for-agent

## 模块与接口设计

- **纯 Rust 依赖与显示服务器判定（`crates/platform/Cargo.toml`、`linux/mod.rs`）**：
  - 在 `[target.'cfg(target_os = "linux")'.dependencies]` 声明 `x11rb = { version = "0.13", default-features = false }`（复用 `Cargo.lock` 既有 `0.13.2`，零 `pkg-config` / C 头文件，保障 macOS 上 `x86_64-unknown-linux-gnu` 交叉 `clippy` 零告警）。
  - 通过 `raw-window-handle` 0.6 将 `Xlib`/`Xcb` 判定为 `LinuxDisplayServer::X11`、`Wayland` 判定为 `LinuxDisplayServer::Wayland`，其余返回 `NativeIslandError::UnsupportedWindowHandle`。
- **跨平台纯逻辑与测试 Seam（`linux/model.rs`）**：
  - 实现 `logical_to_x11_rect(rect, scale_factor) -> (i16, i16, u16, u16)`：按 `scale_factor` 缩放并强制 `width >= 1`、`height >= 1`（防止 X11 服务端对 0 尺寸报错 `BadValue`），安全夹紧溢出与非法浮点。
  - 定义 `X11Backend` Trait、`X11RawEvent<W>` 与 `X11HostCore<B: X11Backend>`：管理子窗口映射、缩放重同步、UTF-8 键盘文本编辑缓冲（字符追加/`Backspace`/`Delete`/`Left`/`Right`/`Home`/`End`）、防回环同步、聚焦/失焦归还父窗口以及 `DestroyNotify` 与正常 `Drop` 双路径清理。
  - 定义 `WaylandFallbackHost`：`capability()` 显式声明 `supported = false` 与 `WaylandNoForeignChildEmbed`，所有方法幂等空操作且永不发射 `Focused`，保障焦点不锁死与 `Drop` 安全。
- **真实 X11 协议绑定（`linux/x11_ffi.rs`，`#[cfg(target_os = "linux")]`）**：
  - 通过独立 `x11rb::rust_connection::RustConnection::connect(None)` 连接 X11 服务端（不抢占 `winit` 主连接事件循环），以 `parent = parent_xid`、`depth = COPY_FROM_PARENT`、`visual = COPY_FROM_PARENT` 创建并映射 `INPUT_OUTPUT` 子窗口，预留 `_XEMBED_INFO` 原子边界。
  - 实现 `configure_window`、`set_input_focus(InputFocus::PARENT, ...)`、`poll_for_event`（处理 `Expose`/`ButtonPress`/`KeyPress`/`FocusIn`/`FocusOut`/`DestroyNotify`）、GC 边框/文本/光标重绘与 `destroy_window` + `flush()`；`capability()` 明确声明 `supported = true, z_order_always_on_top = true, native_ime = false`。
  - `LinuxNativeViewHost` 提供 `from_handles`（Wayland 返回 `Err(UnsupportedOnWayland)`）与 `from_handles_or_fallback`（Wayland 返回 `WaylandFallbackHost`）双入口。

## 涉及文件

- `crates/platform/Cargo.toml`
- `crates/platform/src/native_island/linux/mod.rs`（取代 `linux.rs`）
- `crates/platform/src/native_island/linux/model.rs`
- `crates/platform/src/native_island/linux/x11_ffi.rs`
- `crates/platform/src/native_island/linux/tests.rs`

## 验收清单

- [ ] `linux/{mod,model,x11_ffi,tests}.rs` 拆分完成，每个文件严格 ≤ 500 行，无任何 C 工具链依赖
- [ ] `linux/tests.rs` 基于 `FakeX11Backend` 与 `WaylandFallbackHost` 全平台离线通过：DPI 换算与 ≥ 1 宽高夹紧、UTF-8 按键编辑与防回环、焦点互斥与归还父窗口、`DestroyNotify` 与正常 `Drop` 零孤儿窗口、Wayland 严格报错与降级永不持焦不变量
- [ ] `cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings` 0 告警通过
- [ ] 本机 `cargo test -p ironside-platform --locked` 全绿

## 实现与验证步骤

1. 在 `crates/platform/Cargo.toml` 添加 Linux 目标门控的纯 Rust `x11rb` 依赖。
2. 拆分 `linux/` 子目录，先实现并测通全平台 `model.rs` 与 `tests.rs`（`FakeX11Backend` + `WaylandFallbackHost` Seam）。
3. 编写 `#[cfg(target_os = "linux")]` `x11_ffi.rs` 与 `LinuxNativeViewHost`，运行 `x86_64-unknown-linux-gnu` 交叉 `clippy -D warnings` 与本机测试。

## Comments

- 待 triage 确认 `spec.md` 开放问题 2（Wayland 双构造入口策略）与开放问题 3（X11 XIM/IBus CJK IME 留至阶段 3B）。
