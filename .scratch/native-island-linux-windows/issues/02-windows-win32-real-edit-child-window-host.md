# 02: Windows Win32 真实 EDIT 子窗口宿主与跨平台离线状态机

**What to build:** 将 `crates/platform/src/native_island/windows.rs` 拆分为高内聚的 `windows/{mod,model,ffi,tests}.rs`，在 `#[cfg(target_os = "windows")]` 下基于极简 `windows-sys` 实现挂接父 `HWND` 的真实 Win32 `EDIT` 子窗口宿主（`WS_CLIPCHILDREN` 协同、HiDPI 物理坐标重排、UTF-16 双向同步、父窗口子类化 `EN_CHANGE` 双层防回环、焦点互斥与安全 `DestroyWindow`/子类化卸载），并暴露全平台可运行的 `Win32HostCore<B>` 离线测试 Seam。

**Blocked by:** `01: 演进 NativeViewHost 契约、事件通道、能力协商与 macOS 适配对齐`

**Status:** ready-for-agent

## 模块与接口设计

- **极简依赖与交叉编译保障（`crates/platform/Cargo.toml`）**：
  - 在 `[target.'cfg(target_os = "windows")'.dependencies]` 引入 `windows-sys` 最小特性集（`Win32_Foundation`、`Win32_Graphics_Gdi`、`Win32_UI_Controls`、`Win32_UI_Input_KeyboardAndMouse`、`Win32_UI_Shell`、`Win32_UI_WindowsAndMessaging`），纯 Rust FFI 声明、零 C 编译脚本。
- **跨平台纯逻辑与测试 Seam（`windows/model.rs`）**：
  - 保留并加固 `logical_to_win32_rect(rect, scale_factor)`；实现 `encode_utf16_null`（剥离内部 `\0`，完整支持 CJK 与非 BMP 代理对）与 `decode_utf16_slice`（截断首 `\0` 后 `from_utf16_lossy`，永不 panic）。
  - 定义 `Win32Backend` Trait、`Win32RawEvent<H>` 与 `Win32HostCore<B: Win32Backend>`：管理非零控制 ID 分配、逻辑 `Rect` 缓存、`update_viewport`/`set_scale_factor` 触发活跃子窗口全量物理重排、RAII `EchoSuppressionGuard` 屏蔽 `SetWindowTextW` 同步 `EN_CHANGE` 回环、焦点归还父窗口及「正常 `Drop` vs 父先毁 `WM_NCDESTROY`」双路径零泄漏回收状态机。
- **真实 Win32 FFI 封装（`windows/ffi.rs`，`#[cfg(target_os = "windows")]`）**：
  - 从 `RawWindowHandle::Win32` 提取父 `HWND`；检查 `GWL_STYLE` 并按需补齐父窗口 `WS_CLIPCHILDREN`；通过 `CreateWindowExW` 创建 `"EDIT"` 子窗口（`WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL | ES_LEFT`），绑定 `DEFAULT_GUI_FONT`（`WM_SETFONT`）并通过 `EM_SETCUEBANNER` 设置占位文本。
  - 在父 `HWND` 安装单实例 `SetWindowSubclass`（所有消息经 `DefSubclassProc` 透传给 `winit`），拦截 `WM_COMMAND`（`EN_CHANGE` / `EN_SETFOCUS` / `EN_KILLFOCUS`）与 `WM_NCDESTROY`；通过唯一状态标志确保 `dwRefData` 中的 `Rc` 强引用经 `Rc::from_raw` 精确回收一次；`blur()` 通过 `SetFocus(parent_hwnd)` 归还焦点；支持可选事件循环唤醒回调。
  - 所有 `unsafe` 严格收敛于 `windows/ffi.rs`，局部 `#[allow(unsafe_code)]` 逐一附简洁 `// SAFETY:` 注释。

## 涉及文件

- `crates/platform/Cargo.toml`
- `crates/platform/src/native_island/windows/mod.rs`（取代 `windows.rs`）
- `crates/platform/src/native_island/windows/model.rs`
- `crates/platform/src/native_island/windows/ffi.rs`
- `crates/platform/src/native_island/windows/tests.rs`

## 验收清单

- [ ] `windows/{mod,model,ffi,tests}.rs` 拆分完成，每个文件严格 ≤ 500 行，非 Windows 目标编译零告警
- [ ] `windows/tests.rs` 基于 `FakeWin32Backend` 全平台离线通过：DPI 换算与 `ScaleFactorChanged` 重排、UTF-16（中文/emoji/内部 `\0`/非法代理）编解码、`SetWindowTextW` 同步 `EN_CHANGE` 抑制、焦点归还父窗口、正常 `Drop` 与父先毁 `WM_NCDESTROY` 零泄漏及零重复回收
- [ ] `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` 0 告警通过
- [ ] 本机 `cargo test -p ironside-platform --locked` 全绿，所有 `unsafe` 均附清晰 `// SAFETY:` 不变式注释

## 实现与验证步骤

1. 在 `crates/platform/Cargo.toml` 添加 Windows 目标门控的最小 `windows-sys` 特性依赖。
2. 拆分 `windows/` 子目录，先实现并测通全平台 `model.rs` 与 `tests.rs`（`FakeWin32Backend` Seam）。
3. 编写 `#[cfg(target_os = "windows")]` `ffi.rs` 与 `Win32NativeViewHost`，运行 `x86_64-pc-windows-msvc` 交叉 `clippy -D warnings` 与本机测试。

## Comments

- 待 triage 确认 `spec.md` 开放问题 1（`windows-sys` 采用 `0.61` 还是与 `winit 0.30` 对齐 `0.52`）。
