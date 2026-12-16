# Linux（X11/Wayland）与 Windows（Win32）真实 Native View Island 宿主（阶段 3A）

**Status:** ready-for-agent

---

## 问题陈述

POC-4 已在 `crates/platform` 落地跨平台 `NativeViewHost` Trait、`NativeIslandManager` 协调器以及 macOS 真实 `NSView`/`NSTextField` 宿主（`MacOsNativeViewHost`），并通过 `crates/ui/examples/native-island-macos.rs` 与 `crates/ui/tests/native_view_island.rs` 验证了 **Native View Island** 的坐标同步、防回环双向绑定与焦点独占契约（`ADR-0011`）。然而在 Windows 与 Linux 桌面平台上，当前实现仍存在五类核心缺口：

1. **Windows 与 Linux 宿主仅为内存占位骨架**：`crates/platform/src/native_island/windows.rs` 与 `linux.rs` 仅维护内存 `HashMap` 镜像，未绑定真实 Win32 `HWND` 或 X11 `Window`，无法在 Windows / Linux 桌面窗口中呈现真实原生子窗口与处理系统焦点切换。
2. **宿主契约缺少统一入站事件、视口刷新与能力查询入口**：`NativeViewHost` 当前仅有 5 个出站指令方法（`create_text_input` / `update_frame` / `update_text` / `blur` / `destroy`），导致 `native-island-macos.rs` 只能直接调用平台专有方法（`set_content_height`、`poll_texts`、`is_field_focused`），无法支撑无 `#[cfg(target_os)]` 的跨平台高层装配，也无法在 `ScaleFactorChanged` 时主动刷新物理像素坐标。
3. **Linux Wayland 协议能力边界尚未形式化**：Wayland 协议不允许外部原生控件按全局句柄跨客户端嵌入父 `wl_surface` 坐标系；现有 `LinuxNativeViewHost` 仅记录 `LinuxDisplayServer` 枚举，既未声明结构化能力受限错误，也未定义清晰的降级回退契约。
4. **跨端示例与安全销毁顺序缺失**：当前仅有 macOS 专属示例 `native-island-macos.rs`，且其 `Runner` 结构体字段声明顺序为 `window` 先于 `islands`，退出时存在父窗口先于原生子视图析构的句柄悬空风险。
5. **跨平台单测被 `#[cfg(target_os)]` 隔离**：现有 `windows.rs` 与 `linux.rs` 整体受目标 OS 门控，在 macOS / Linux 开发机与 CI 上无法离线执行另一平台的 DPI 换算、UTF-16 编解码、防回环与销毁顺序状态机回归测试。

## 解决方案

遵循 `ADR-0011` 层级与焦点契约以及 `.agents/rules/ironside-architecture.md` 第 4 层零横向依赖约束，在 `crates/platform` 与 `crates/ui` 完成阶段 3A 跨桌面 **Native View Island** 真实宿主闭环：

1. **演进向后兼容的 `NativeViewHost` 契约与能力模型**：将 `crates/platform/src/native_island.rs` 重组为 `native_island/mod.rs`，为 `NativeViewHost` 增量补充带默认实现的 `update_viewport`、`drain_events` 与 `capability` 方法，新增 `NativeIslandEvent`、`NativeIslandCapability`、`NativeIslandError` 与 `FallbackNativeViewHost`，并同步补齐 `MacOsNativeViewHost` 的事件拉取与 `Drop` 清理。
2. **落地 Windows Win32 真实 `EDIT` 子窗口宿主（`native_island/windows/`）**：通过 `raw-window-handle` 绑定 winit 父 `HWND`，以极简 `windows-sys`（零 C 编译脚本，支持三目标交叉 `clippy`）创建真实 `WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL` 子窗口，协调父窗口 `WS_CLIPCHILDREN`、HiDPI 物理坐标重映射、UTF-16 双向同步、父窗口子类化（`SetWindowSubclass`）拦截 `WM_COMMAND`/`EN_CHANGE` 与双层防回环、焦点互斥与安全 `DestroyWindow` 卸载回收。
3. **落地 Linux X11 真实子窗口宿主与 Wayland 显式降级契约（`native_island/linux/`）**：X11 路径基于纯 Rust `x11rb`（零 C 工具链依赖）建立独立 X11 连接，挂接父 `Window` 创建真实 `INPUT_OUTPUT` 子窗口并完成几何夹紧（宽高 ≥ 1）、按键/焦点事件轮询与销毁回收；Wayland 路径显式暴露 `NativeIslandCapability` 受限声明，提供严格错误（`UnsupportedOnWayland`）与显式安全降级（永不占有原生焦点，回退 GPU 自绘）双模式。
4. **提供统一跨端门面与共享示例**：新增 `DesktopNativeViewHost` 统一封装 macOS / Windows / Linux 宿主附着，在 `crates/ui/examples/` 新增跨平台 `native-island.rs`（保留既有 `native-island-macos.rs` 兼容），固化 `islands → gpu → window` 安全销毁顺序。
5. **构建全平台可运行的离线 Seam 测试与三目标门禁**：将 Win32 与 X11/Wayland 的纯逻辑状态机与真实 FFI 后端解耦为 `Win32Backend` / `X11Backend` Trait Seam，在非对应 OS 上也能 100% 离线回归 DPI 坐标、UTF-16/X11 编解码、防回环、焦点互斥与正常/父先毁双路径 `Drop` 顺序，并通过三目标 `clippy -D warnings` 门禁。

## User Stories

### 统一契约与能力协商

1. 作为应用开发者，我希望通过统一的 `DesktopNativeViewHost` 与 `NativeIslandManager` 在 macOS、Windows 与 Linux 上编写同一套混合渲染装配代码，以便应用逻辑不散布平台 `#[cfg]` 分支。
2. 作为跨端应用开发者，我希望通过 `NativeViewHost::capability()` 在运行期准确获知当前显示服务器是否支持原生嵌入与系统 IME，以便在 Wayland 等受限环境下确定性回退至 **GPU Renderer** 自绘输入框。

### Windows Win32 真实宿主

3. 作为 Windows 桌面用户，我希望在 GPU 渲染窗口中看到与 **Computed Geometry** 像素级对齐的真实 Win32 `EDIT` 输入框，且在拖动缩放窗口或跨不同 DPI 显示器移动时实时同步位置与尺寸。
4. 作为 Windows 中文输入法用户，我希望点击原生输入框后直接由系统原生 `EDIT` 与 Windows IME 接管选词、复制粘贴与全选，且键入 `Backspace` 等按键不误触 Rust **Runtime** 快捷键。
5. 作为 Windows 应用开发者，我希望原生输入框文本变动通过 `EN_CHANGE` 同步至绑定 **Signal**，且 Rust 侧调用 `SetWindowTextW` 回写文本时绝不触发同步回环。
6. 作为 Windows 应用用户，我希望点击原生输入框之外的 GPU 自绘按钮时，原生 `EDIT` 主动失焦并将键盘焦点归还给父窗口与 Rust **Runtime**，窗口关闭或组件卸载后零 `HWND` 与子类化回调泄漏。

### Linux X11 与 Wayland 边界

7. 作为 Linux X11 桌面用户，我希望在 GPU 窗口内嵌入真实 X11 原生子窗口并实时跟随布局同步，聚焦时独占键盘输入、点击外部 GPU 区域时主动将 X11 焦点归还父窗口。
8. 作为 Linux Wayland 桌面用户，我希望程序在检测到 Wayland 会话时不崩溃也不制造假焦点死锁，而是按明确的能力降级契约回退到 GPU 自绘文本编辑并清晰提示能力边界。
9. 作为框架维护者，我希望 Linux 宿主与 Windows 宿主均不依赖系统 C 头文件或 `pkg-config`，以便在 macOS 与 Ubuntu CI 上无额外 C 交叉工具链即通过三目标 `clippy -D warnings`。

### 安全生命周期与离线验证

10. 作为框架维护者，我希望所有 `unsafe` OS FFI 调用集中封装在平台内部 `ffi` 模块并附 `// SAFETY:` 不变式注释，且无论由应用主动销毁还是父窗口先被系统关闭，都不会发生 UAF、双重释放或句柄泄漏。
11. 作为 CI 与回归测试开发者，我希望在 macOS / Linux / Windows 任意单一主机上通过离线测试 Seam 验证 Win32 与 X11/Wayland 全部坐标换算、编解码、防回环、焦点与销毁顺序状态机。

## 实现决策

### 1. `NativeViewHost` 契约演进、事件通道与能力协商

在 `crates/platform/src/native_island/mod.rs` 保留既有 5 个必需方法零破坏兼容（`MockNativeViewHost` 与既有 `crates/ui/tests/native_view_island.rs` 无需改动即可继续编译通过），以带默认实现的方法增量补齐跨端协同契约：

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeIslandUnsupportedReason {
    WaylandNoForeignChildEmbed,
    UnsupportedWindowHandle,
    PlatformUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeIslandCapability {
    pub supported: bool,
    pub z_order_always_on_top: bool,
    pub native_ime: bool,
    pub unsupported_reason: Option<NativeIslandUnsupportedReason>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeIslandEvent {
    TextChanged { id: WidgetId, value: String },
    Focused { id: WidgetId },
    Blurred { id: WidgetId },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeIslandError {
    UnsupportedOnWayland { detail: String },
    UnsupportedWindowHandle { detail: String },
    HostCreationFailed { detail: String },
    PlatformCallFailed { op: &'static str, detail: String },
}

pub trait NativeViewHost {
    fn create_text_input(&mut self, id: WidgetId, frame: Rect<f32>, value: &str, placeholder: &str);
    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>);
    fn update_text(&mut self, id: WidgetId, value: &str);
    fn blur(&mut self, id: WidgetId);
    fn destroy(&mut self, id: WidgetId);

    fn update_viewport(&mut self, _logical_size: Size<f32>, _scale_factor: f32) {}
    fn drain_events(&mut self) -> Vec<NativeIslandEvent> { Vec::new() }
    fn capability(&self) -> NativeIslandCapability { NativeIslandCapability::full_native() }
}
```

- `NativeIslandManager<H>` 新增：
  - `update_viewport(&mut self, logical_size: Size<f32>, scale_factor: f32)`：转发视口高度/DPI 缩放给底层宿主；
  - `process_host_events(&mut self) -> Vec<(WidgetId, String)>`：调用 `host.drain_events()`，自动驱动 `on_native_focus` / `on_native_blur` / `on_native_text_changed`，并返回已完成防回环去重的文本变更列表；
  - `destroy_all(&mut self)`：显式按确定性顺序清空并销毁所有活跃原生岛（供窗口 `CloseRequested` 阶段先于父窗口释放调用），同时在 `Drop for NativeIslandManager<H>` 中兜底调用 `destroy_all()`。
- 同步升级 `MacOsNativeViewHost`：实现 `update_viewport`（更新 `content_height` 并按需重算活跃视图 Cocoa 坐标）、`drain_events`（复用既有 `poll_texts` + `is_field_focused` 差分）与 `Drop`（清理所有残留 `NSTextField`）。

### 2. Windows Win32 真实 `EDIT` 子窗口宿主（`native_island/windows/`）

#### 2.1 绑定选型与跨目标 `clippy` 评估

| 候选方案 | `x86_64-pc-windows-msvc` 交叉 `clippy` | 依赖体量与锁文件现状 | 结论 |
| :--- | :--- | :--- | :--- |
| **`windows-sys`（最小特性集）** | ✅ 纯 Rust `extern "system"` 声明，零 C 编译器与 Windows SDK 依赖 | `Cargo.lock` 已有 `0.61.2`（仅依赖 `windows-link`）与 `0.52.0` | **采用** |
| `windows`（高层 COM/WinRT 包装） | ✅ 可交叉检查 | 体积大且引入不需要的 COM/WinRT 抽象 | 放弃 |
| 手写原始 `extern "system"` FFI | ✅ 可交叉检查 | 易手误结构体布局与 ABI 常量，维护成本高 | 放弃 |

- 在 `crates/platform/Cargo.toml` 声明 `[target.'cfg(target_os = "windows")'.dependencies]`，仅启用最小特性集：`Win32_Foundation`、`Win32_Graphics_Gdi`、`Win32_UI_Controls`、`Win32_UI_Input_KeyboardAndMouse`、`Win32_UI_Shell`、`Win32_UI_WindowsAndMessaging`；并通过 `raw-window-handle = "0.6"`（已在 `Cargo.lock` 中为 `0.6.2`）提取 `RawWindowHandle::Win32(handle)` 的父 `HWND`。

#### 2.2 Win32 子窗口创建、DPI 同步、文本双向同步与生命周期不变式

- **子窗口创建与父窗口 `WS_CLIPCHILDREN` 协同**：
  - 首次附着父 `HWND` 时检查 `GetWindowLongPtrW(parent, GWL_STYLE)`，若缺少 `WS_CLIPCHILDREN` 则按位或补齐，防止父窗口重绘与 **GPU Renderer** **Surface** 刷新覆盖子窗口导致闪烁；
  - 调用 `CreateWindowExW` 创建系统 `"EDIT"` 类子窗口，样式为 `WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL | ES_LEFT`，分配唯一非零控制 ID（`Win32ControlIdAllocator`），挂载 `DEFAULT_GUI_FONT`（`WM_SETFONT`），并通过 `SendMessageW(hwnd, EM_SETCUEBANNER, ...)` 设置占位提示文本（UTF-16 空终止）。
- **高分屏 DPI 坐标同步**：
  - 复用并保留既有纯函数 `logical_to_win32_rect(rect: Rect<f32>, scale_factor: f32) -> (i32, i32, i32, i32)`（非法 `scale_factor` 回退 `1.0`，负宽高夹紧为 `0`）；
  - 当 `update_viewport` / `set_scale_factor` 收到新 `scale_factor` 时，即使 **Computed Geometry** 逻辑矩形未变，仍立即遍历所有活跃子窗口重新计算物理坐标并调用 `SetWindowPos(..., SWP_NOZORDER | SWP_NOACTIVATE)`，解决跨 DPI 显示器拖拽后位置错位问题。
- **UTF-16 双向同步与双层 `EN_CHANGE` 防回环**：
  - 纯逻辑提供 `encode_utf16_null(s: &str) -> Vec<u16>`（剔除内部 `\0` 以保证 C 字符串语义一致，完整支持 CJK 与非 BMP 代理对）与 `decode_utf16_slice(buf: &[u16]) -> String`（截断首 `\0` 后 `from_utf16_lossy`，绝不 panic）；
  - 因 Win32 `EDIT` 的 `WM_COMMAND(EN_CHANGE / EN_SETFOCUS / EN_KILLFOCUS)` 发送至**父窗口**而非子窗口自身，宿主在父 `HWND` 上通过 `SetWindowSubclass` 注册单个轻量级子类化过程（`uIdSubclass` 固定唯一 ID，所有消息通过 `DefSubclassProc` 透传，不破坏 `winit` 原有 `WNDPROC`）；
  - 因 `SetWindowTextW` 会在返回前**同步**触发 `WM_COMMAND(EN_CHANGE)`，写路径使用 RAII `EchoSuppressionGuard` 置位抑制标志；`EN_CHANGE` 命中抑制标志时直接忽略，未抑制时通过 `GetWindowTextLengthW` + `GetWindowTextW` 读取最新 UTF-16 文本入队 `NativeIslandEvent::TextChanged`，并配合外层 `NativeIslandManager` 的 `LiveIsland.value` 镜像去重构成双层防回环。
- **焦点互斥与事件唤醒**：
  - `WM_COMMAND(EN_SETFOCUS)` 入队 `NativeIslandEvent::Focused`，`EN_KILLFOCUS` 入队 `NativeIslandEvent::Blurred`；
  - `blur(id)` 检查 `GetFocus()` 若等于对应子 `HWND`，则调用 `SetFocus(parent_hwnd)`（而非 `SetFocus(null)`），将键盘焦点明确归还父 `winit` 窗口与 Rust **Runtime**；
  - 可选注册轻量唤醒回调（`on_wake: Option<Box<dyn Fn()>>`，在 `EN_CHANGE`/`EN_SETFOCUS`/`EN_KILLFOCUS` 发生时通过 `winit::event_loop::EventLoopProxy` 或 `InvalidateRect` 唤醒处于 `ControlFlow::Wait` 的桌面事件循环，使 GPU 实时预览随每次按键即时刷新）。
- **句柄销毁顺序与零泄漏不变量**：
  - 共享状态以 `Rc<RefCell<Win32SharedState>>` 管理，`SetWindowSubclass` 成功后向 `dwRefData` 移交 1 份强引用；
  - **正常析构路径（`Win32NativeViewHost::drop` 先于父窗口销毁）**：置 `tearing_down = true` 静默后续焦点/文本回调 → 若子窗口持焦则 `SetFocus(parent_hwnd)` → 按 `WidgetId` 确定性顺序对全部活跃子窗口调用 `DestroyWindow` → 调用 `RemoveWindowSubclass` → 仅当卸载成功后通过 `Rc::from_raw` 回收那 1 份强引用；
  - **父窗口先毁路径（系统直接关闭父 `HWND`）**：子类化过程收到 `WM_NCDESTROY` 时标记 `parent_alive = false`、`subclass_installed = false`，立刻调用 `RemoveWindowSubclass` 并通过 `Rc::from_raw` 精确回收 1 次；后续 `Win32NativeViewHost::drop` 见标志位直接跳过 `DestroyWindow` 与重复回收，彻底杜绝 UAF 与双释放。
- **`unsafe` 收敛边界与 Seam 抽象**：全部 Win32 `unsafe` FFI 严格收敛在 `windows/ffi.rs`（`#[cfg(target_os = "windows")]`），通过纯 Rust `Win32Backend` Trait 与 `Win32HostCore<B>` 解耦；局部 `#[allow(unsafe_code)]` 均附简洁 `// SAFETY:` 注释说明主线程亲和性、父/子 `HWND` 存活前提与 `dwRefData` 唯一回收不变量：

```rust
pub trait Win32Backend {
    type Handle: Copy + Eq + std::hash::Hash + std::fmt::Debug;

    fn ensure_parent_clip_children(&mut self) -> Result<(), NativeIslandError>;
    fn install_subclass(&mut self) -> Result<(), NativeIslandError>;
    fn remove_subclass(&mut self);
    fn create_edit(&mut self, control_id: u16, rect: (i32, i32, i32, i32), value_utf16: &[u16], placeholder_utf16: &[u16]) -> Result<Self::Handle, NativeIslandError>;
    fn move_edit(&mut self, handle: Self::Handle, rect: (i32, i32, i32, i32));
    fn set_edit_text(&mut self, handle: Self::Handle, value_utf16: &[u16]);
    fn get_edit_text(&self, handle: Self::Handle) -> Vec<u16>;
    fn is_focused(&self, handle: Self::Handle) -> bool;
    fn focus_parent(&mut self);
    fn destroy_edit(&mut self, handle: Self::Handle);
    fn drain_raw_events(&mut self) -> Vec<Win32RawEvent<Self::Handle>>;
}
```

### 3. Linux X11 真实子窗口宿主与 Wayland 显式降级边界（`native_island/linux/`）

#### 3.1 显示服务器判定与 X11 方案选型

通过 `raw-window-handle` 0.6 精确区分：`RawWindowHandle::Xlib` / `RawWindowHandle::Xcb` → `LinuxDisplayServer::X11`；`RawWindowHandle::Wayland` → `LinuxDisplayServer::Wayland`；其余返回 `NativeIslandError::UnsupportedWindowHandle`。

| X11 候选方案 | `x86_64-unknown-linux-gnu` 交叉 `clippy` | C 工具链 / 运行时风险 | 结论 |
| :--- | :--- | :--- | :--- |
| **`x11rb`（`default-features = false`，纯 Rust `RustConnection`）** | ✅ 100% 纯 Rust，零 `pkg-config` / C 头文件，`Cargo.lock` 已有 `0.13.2` | 零外部 `.so` 构建期依赖，独立连接不抢占 `winit` 事件循环 | **采用** |
| `x11-dl`（Xlib 动态加载 + 原始 FFI） | ⚠️ 含 `pkg-config` 与大面积 `unsafe` C ABI | 同样无内置输入框控件，状态与错误管理脆弱 | 放弃 |
| `gtk-rs`（GTK3/GTK4） | ❌ 需 `libgtk-*-dev` 与 `pkg-config`，macOS 交叉 `clippy` 失败 | GTK4 已移除 `GtkPlug`/`GtkSocket`，GLib 事件循环与 `winit` 冲突 | 放弃 |

#### 3.2 X11 路径实现设计（纯 Rust `x11rb`）

- **独立连接与父窗口挂接**：X11 协议中 `Window` XID 在同一 Display 服务端全局可见。`RealX11Backend` 通过 `x11rb::rust_connection::RustConnection::connect(None)` 建立独立连接，以 `parent = parent_xid`、`depth = COPY_FROM_PARENT`、`visual = COPY_FROM_PARENT`、`class = WindowClass::INPUT_OUTPUT` 创建真实 X11 子窗口并 `map_window`，确保匹配 `winit`/`wgpu` 32-bit ARGB 视觉（规避 `BadMatch`）且**不干扰 `winit` 主连接事件流**。
- **坐标同步与非零尺寸夹紧**：纯函数 `logical_to_x11_rect(rect: Rect<f32>, scale_factor: f32) -> (i16, i16, u16, u16)` 将逻辑矩形按 `scale_factor` 缩放为 X11 物理整型，同时强制 `width >= 1`、`height >= 1`（X11 `CreateWindow`/`ConfigureWindow` 传入 0 宽高会触发服务端 `BadValue` 错误），`update_viewport` 变更缩放比时重配所有活跃子窗口。
- **输入、绘制与焦点独占**：子窗口注册 `EventMask::EXPOSURE | BUTTON_PRESS | KEY_PRESS | FOCUS_CHANGE | STRUCTURE_NOTIFY`；`drain_events()` 以非阻塞 `poll_for_event()` 消费事件：
  - `ButtonPress` 触发 `set_input_focus(InputFocus::PARENT, child_xid, CURRENT_TIME)` 并上报 `Focused`；`FocusIn`/`FocusOut` 保持焦点状态同步；
  - `blur(id)` 调用 `set_input_focus(InputFocus::PARENT, parent_xid, CURRENT_TIME)` 归还键盘焦点至父窗口；
  - `KeyPress` 经纯逻辑键盘映射（`GetKeyboardMapping` + ASCII/Latin/UTF-8 编辑状态机，支持字符追加、`Backspace`、`Delete`、`Left`/`Right`/`Home`/`End`）更新缓冲并按防回环规则上报 `TextChanged`，同步通过 X11 GC 重绘边框、聚焦高亮、占位符、文本与光标；
  - 预留 `_XEMBED_INFO` 原子声明边界，便于后续阶段对接 XEmbed 外部宿主窗口。
  - **诚实能力边界标注**：裸 X11 协议本身不内置系统级文本控件与 CJK IME 候选框，因此 3A X11 宿主的 `NativeIslandCapability` 显式声明 `supported = true, z_order_always_on_top = true, native_ime = false`；完整 XIM / IBus / Fcitx CJK IME 集成归入后续阶段（阶段 3B）。
- **生命周期销毁与 `X11Backend` Seam**：收到父或子窗口 `DestroyNotify` 时移除句柄标记避免重复 `destroy_window`；正常 `Drop` 时按确定性顺序先归还焦点再逐一 `destroy_window` 并 `flush()`，确保服务端零孤儿窗口。纯逻辑状态机 `X11HostCore<B>` 通过 `X11Backend` Trait 与 `x11_ffi.rs` 解耦：

```rust
pub trait X11Backend {
    type WindowId: Copy + Eq + std::hash::Hash + std::fmt::Debug;

    fn create_child_window(&mut self, rect: (i16, i16, u16, u16)) -> Result<Self::WindowId, NativeIslandError>;
    fn configure_window(&mut self, window: Self::WindowId, rect: (i16, i16, u16, u16));
    fn redraw_text(&mut self, window: Self::WindowId, text: &str, placeholder: &str, caret: usize, focused: bool);
    fn focus_window(&mut self, window: Self::WindowId);
    fn focus_parent(&mut self);
    fn destroy_window(&mut self, window: Self::WindowId);
    fn flush(&mut self);
    fn poll_raw_events(&mut self) -> Vec<X11RawEvent<Self::WindowId>>;
}
```

#### 3.3 Wayland 路径显式降级契约（`ADR-0011`）

| 维度 | `LinuxDisplayServer::X11`（`x11rb`） | `LinuxDisplayServer::Wayland` |
| :--- | :--- | :--- |
| `NativeIslandCapability::supported` | `true` | `false` |
| `z_order_always_on_top` / `native_ime` | `true` / `false`（XIM/IBus 留至 3B） | `false` / `false` |
| 严格入口（`from_handles` / `attach`） | 成功挂接父 `Window` XID | 返回 `Err(NativeIslandError::UnsupportedOnWayland)` |
| 降级入口（`attach_or_fallback`） | 正常返回 X11 宿主 | 返回 `WaylandFallbackHost`（永不持焦，回退 GPU `TextEditor`） |

- **协议根因**：Wayland 刻意取消全局窗口 ID 寻址，不提供跨客户端将任意操作系统原生控件嵌入父 `wl_surface` 坐标系的协议机制（`wl_subsurface` 仅限同客户端自有缓冲），且桌面 Linux 原生控件由工具包自绘而非 OS 窗口管理器托管。
- **双模式显式契约**：
  1. **严格模式**（`LinuxNativeViewHost::from_handles` / `DesktopNativeViewHost::attach`）：检测到 `RawWindowHandle::Wayland` 时明确返回 `Err(NativeIslandError::UnsupportedOnWayland { detail })`，不静默吞错；
  2. **降级模式**（`LinuxNativeViewHost::from_handles_or_fallback` / `DesktopNativeViewHost::attach_or_fallback`）：返回持有 `WaylandFallbackHost` 的宿主实例，其 `capability()` 返回 `supported = false, unsupported_reason = Some(WaylandNoForeignChildEmbed)`；所有 `create_text_input` / `update_frame` / `update_text` / `blur` / `destroy` 均为幂等安全空操作，**永不发射 `Focused` 事件**，从而保证 `NativeIslandManager::should_route_keyboard_to_runtime()` 恒为 `true`，键盘输入无缝路由至上层回退的 GPU 自绘 `TextEditor` 控件。

### 4. 跨平台高层装配、安全销毁顺序与示例演进

- **统一门面 `DesktopNativeViewHost`（`crates/platform/src/native_island/desktop.rs`）**：按目标平台内部封装 `MacOsNativeViewHost`、`Win32NativeViewHost`、`LinuxNativeViewHost` 与 `FallbackNativeViewHost`，统一通过 `ironside-platform` 与 `ironside-ui` 重新导出。
- **跨平台示例 `crates/ui/examples/native-island.rs`**：
  - 使用 `DesktopNativeViewHost::attach_or_fallback` + `NativeIslandManager`，展示 GPU 实时同步预览、GPU「清空输入框」按钮、GPU 快捷键计数器（验证焦点独占下 `Backspace` 不误触）、`Resized` + `ScaleFactorChanged` 实时重同步；
  - 当 `!capability.supported`（例如 Wayland 会话）时，自动激活 GPU 自绘 `TextEditor` 回退输入并在标题栏展示能力受限提示，保持完整可交互闭环；
  - **严格销毁顺序**：在 `Runner` 结构体中强制按 `islands` → `gpu` → `window` 声明字段（Rust 按字段声明顺序执行 `Drop`），并在 `WindowEvent::CloseRequested` 显式调用 `islands.take()` 先于 `event_loop.exit()` 卸载所有原生子视图；
  - 保留 `crates/ui/examples/native-island-macos.rs` 入口与命令完全兼容，同时补齐其退出销毁顺序。

### 5. 模块化拆分与 500 行硬红线规划

所有手写生产与测试源文件严格控制在 ≤ 500 行，按高内聚子目录组织（无 `#[path = "..."]`）：

```text
crates/platform/src/native_island/
├── mod.rs           # NativeViewHost、NativeIslandManager、Event/Capability/Error、MockNativeViewHost (~290 行)
├── desktop.rs       # DesktopNativeViewHost 跨平台统一门面与 FallbackNativeViewHost (~180 行)
├── macos.rs         # MacOsNativeViewHost（补齐 update_viewport / drain_events / Drop，~210 行）
├── windows/
│   ├── mod.rs       # Win32NativeViewHost 与纯逻辑重导出 (~180 行)
│   ├── model.rs     # logical_to_win32_rect、UTF-16 编解码、Win32Backend Seam、Win32HostCore (~290 行)
│   ├── ffi.rs       # #[cfg(target_os = "windows")] windows-sys 真实 HWND/EDIT/Subclass 封装 (~320 行)
│   └── tests.rs     # 全平台可运行的 Win32 状态机与 FakeWin32Backend 单测 (~260 行)
└── linux/
    ├── mod.rs       # LinuxDisplayServer、LinuxNativeViewHost 与能力协商 (~190 行)
    ├── model.rs     # logical_to_x11_rect、X11Backend Seam、X11HostCore、WaylandFallbackHost (~300 行)
    ├── x11_ffi.rs   # #[cfg(target_os = "linux")] x11rb 纯 Rust 真实子窗口与事件轮询封装 (~340 行)
    └── tests.rs     # 全平台可运行的 X11/Wayland 状态机与 FakeX11Backend 单测 (~260 行)
```

## 测试决策

1. **核心离线跨平台测试 Seam（无显示器、无真实 OS 窗口依赖，三端全量执行）**：
   - 将 Win32 与 X11 的全部业务逻辑收敛进泛型核心 `Win32HostCore<B: Win32Backend>` 与 `X11HostCore<B: X11Backend>`，在 `windows/tests.rs`、`linux/tests.rs` 及 `crates/ui/tests/native_view_island.rs` 中分别注入 `FakeWin32Backend`、`FakeX11Backend` 与 `WaylandFallbackHost`，与真实 `DesktopApp` + `NativeIslandManager` 联调验证：
     - **DPI 坐标换算与缩放重同步**：常规/小数/非法 `scale_factor` 换算、跨显示器 DPI 变化（逻辑 `Rect` 不变）时自动下发物理重排、X11 零尺寸宽高夹紧至 ≥ 1；
     - **编解码与双层防回环**：UTF-16 含中文、emoji 代理对、空串、内部 `\0` 往返编解码；模拟 `SetWindowTextW` 同步触发 `EN_CHANGE` 时被抑制；外部原生编辑同步至 `Signal` 后下一次 `sync` 不回写；
     - **焦点互斥与 Wayland 降级不变量**：原生获焦屏蔽 `Runtime` 快捷键、点击外部 GPU 区域调用 `blur` 并把焦点归还父窗口；Wayland 降级宿主拒绝持焦，确保 `should_route_keyboard_to_runtime()` 恒为 `true`；
     - **句柄生命周期与双路径销毁顺序**：覆盖正常 `Drop`（先清焦 → 逐一 `DestroyWindow`/`destroy_window` → 卸载子类化 → 回收 `dwRefData` 恰好 1 次）与父先毁路径（先投递 `WM_NCDESTROY`/`DestroyNotify` 再 `Drop`，断言零二次销毁、零重复回收、活跃句柄计数归零）。
2. **自动化三目标质量门禁（必跑全绿）**：
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets --locked -- -D warnings`
   - `cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings`
   - `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`
   - `cargo test --workspace --locked`
   - `cargo build -p ironside-ui --examples --locked`
3. **真实 GUI 窗口手动 / 原生 OS Runner 验收清单（验收报告如实标记，不虚报）**：
   - **Windows 10/11 桌面真机**：运行 `native-island`，验证 `EDIT` 与 GPU 边框像素对齐、100%/150%/200% DPI 切换无偏移、微软拼音 IME 候选框定位准确、`WS_CLIPCHILDREN` 无闪烁、点击 GPU 清空按钮失焦且窗口关闭无句柄泄漏；
   - **Linux X11 桌面（或 Xvfb）**：运行 `native-island`，验证 X11 子窗口创建/缩放/聚焦/键入与点击外部 GPU 区域归还焦点、关闭退出无 X11 `BadWindow`/`BadMatch` 错误；
   - **Linux Wayland 会话**：运行 `native-island`，验证不崩溃、显示 Wayland 降级提示、GPU 自绘输入框可正常键入与清空。

## 范围之外

- 让 GPU 自绘浮层、弹窗或半透明遮罩叠放于 **Native View Island** 之上（违背 `ADR-0011` 硬性 Z-order 契约）。
- 除单行文本输入之外的完整桌面原生控件库（多行富文本、原生下拉菜单、日期选择、WebView、视频宿主等）。
- Linux X11 下完整系统级 CJK IME（XIM / IBus / Fcitx D-Bus 协议）与 GTK 嵌入插件适配器（留待阶段 3B 按独立能力演进）。
- Wayland 跨进程原生控件合成嵌入（受 Wayland 协议模型限制，无通用跨桌面标准）。
- 移动端（Android / iOS）与鸿蒙（HarmonyOS）原生控件岛集成。

## 待确认开放问题

1. **`windows-sys` 版本对齐**：推荐采用 `Cargo.lock` 中已存在的 `windows-sys = "0.61"`（基于更轻量的 `windows-link`），还是与 `winit 0.30` 对齐锁定 `0.52` 以减少锁文件多版本并存？
2. **Wayland 默认附着策略**：`DesktopNativeViewHost::attach` 在 Wayland 下默认返回 `Err(NativeIslandError::UnsupportedOnWayland)`、再由调用方按需选用 `attach_or_fallback` 的双入口设计是否符合预期，还是偏好单一 `attach` 始终返回带 `capability()` 的实例？
3. **Linux X11 CJK IME 边界确认**：是否确认阶段 3A 锁定纯 Rust `x11rb` 真实子窗口 + 基础键盘/UTF-8 文本缓冲与 XEmbed 预留（确保零 C 工具链交叉 `clippy`），将 XIM/IBus CJK IME 候选窗留至阶段 3B？
4. **CI 原生桌面 Runner 扩展**：阶段 3A 是否保持现有 `ubuntu-latest` 主 CI（三目标 `clippy` + 全量离线 Seam 单测），还是同步在 `.github/workflows/ci.yml` 增加 `windows-latest` 单元测试与 `ubuntu-latest` + `Xvfb` 真实 X11 冒烟测试 Job？

## 已批准决策记录（2026-12-16）

维护者已全部按推荐默认值批准进入 `ready-for-agent`：
1. `windows-sys` 选用锁文件已有的 `0.61`；
2. Wayland 采用双入口设计：`attach` 返回 `Err(NativeIslandError::UnsupportedOnWayland)`，`attach_or_fallback` 返回 `WaylandFallbackHost`；
3. Linux X11 本阶段锁定纯 Rust `x11rb` 子窗口 + 基础 UTF-8 键盘缓冲与 XEmbed 预留，XIM/IBus CJK IME 留至后续阶段；
4. CI 保持现有 `ubuntu-latest` 主 Job（三目标 `clippy` + 全量离线 Seam 回归）。
