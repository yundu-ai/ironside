# ironside-platform

**English** | [简体中文](README.zh-CN.md)

Platform window host traits, normalized input/lifecycle events, `winit` mappers, and cross-platform Native View Island bindings for the [Ironside](https://github.com/yundu-ai/ironside) framework.

`ironside-platform` sits at **Layer 4** of the Ironside workspace architecture with zero lateral dependencies on rendering backends, plugins, or protocol adapters. Its core depends only on `ironside-core`, `raw-window-handle`, and pure-Rust platform-gated bindings (`objc2-app-kit` on macOS, minimal `windows-sys` on Windows, pure-Rust `x11rb` on Linux). The `winit` desktop windowing integration is controlled by the default `winit-host` feature, so mobile, embedded, and headless targets can compile with `--no-default-features` with zero `winit` dependency.

## Feature Flags

| Feature             | Default | Dependencies                                                    | Description                                                                                             |
| ------------------- | ------- | --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `winit-host`        | Yes     | `winit`                                                         | Enables desktop `winit` windowing host and input mapping (`--no-default-features` compiles sans `winit`) |
| `wasm-debug-host`   | No      | `js-sys`, `wasm-bindgen`, `wasm-bindgen-futures`, `web-sys`     | Enables the browser debug host shim on `wasm32-unknown-unknown` (development/debug use only)            |
| `a11y-accesskit`    | No      | `accesskit`, `accesskit_winit`, `winit-host`                    | Enables OS screen-reader accessibility tree integration via AccessKit                                   |
| `desktop-clipboard` | No      | `arboard`                                                       | Enables native desktop clipboard read/write via `arboard`                                               |
| `desktop-dialogs`   | No      | `rfd`, `tokio`                                                  | Enables native desktop file/folder/message dialogs via `rfd`                                            |
| `desktop-menus`     | No      | `muda`                                                          | Enables native desktop application & context menus on macOS/Windows via `muda`                          |
| `desktop-tray`      | No      | `tray-icon`                                                     | Enables native desktop system tray icon integration on macOS/Windows via `tray-icon`                    |
| `desktop-services`  | No      | `desktop-clipboard`, `desktop-dialogs`                          | Convenience umbrella feature enabling both `desktop-clipboard` and `desktop-dialogs`                    |

## Key Capabilities

- **Platform host abstraction**: `PlatformHost`, `WindowConfig`, `WindowHandle`, and normalized `Event` (`WindowEvent`, `InputEvent`, `PointerEvent`, `KeyboardEvent`, `Modifiers`, `LifecycleEvent`) decoupling OS event loops from the renderer.
- **`winit` mapping helpers**: `map_winit_mouse_button` and `map_winit_modifiers` translate `winit` input primitives into Ironside platform types.
- **Native View Island (`native_island`)**:
  - Platform-agnostic `NativeViewHost` trait (with `update_viewport`, `drain_events`, and `capability`), `NativeIslandManager`, `NativeIslandEvent`, `NativeIslandCapability`, `NativeIslandError`, and `FallbackNativeViewHost`.
  - Unified cross-platform facade `DesktopNativeViewHost` (`attach` / `attach_or_fallback`) hiding OS-specific host attachment with zero `#[cfg(target_os)]` in application code.
- **Platform Matrix & Capability Boundaries (`ADR-0011`)**:
  - **macOS (`native_island::macos::MacOsNativeViewHost`)**: Real `NSView` / `NSTextField` via `objc2-app-kit` (`supported = true`, `z_order_always_on_top = true`, `native_ime = true`).
  - **Windows (`native_island::windows::Win32NativeViewHost`)**: Real Win32 `EDIT` child windows via minimal `windows-sys` with parent `WS_CLIPCHILDREN`, HiDPI reflow, UTF-16 bidirectional sync, single parent `SetWindowSubclass` with synchronous `EN_CHANGE` echo suppression, and dual-path teardown (`supported = true`, `z_order_always_on_top = true`, `native_ime = true`).
  - **Linux X11 (`native_island::linux::LinuxNativeViewHost`)**: Real X11 `INPUT_OUTPUT` child windows via pure-Rust `x11rb` (`default-features = false`, zero C toolchain) with non-zero extent clamping, dedicated connection polling, UTF-8 editing buffer, and `_XEMBED_INFO` reservation (`supported = true`, `z_order_always_on_top = true`, `native_ime = false`; XIM/IBus CJK IME deferred to phase 3B).
  - **Linux Wayland (`WaylandFallbackHost`)**: Wayland disallows cross-client foreign child-window embedding (`supported = false`, `WaylandNoForeignChildEmbed`). `attach` / `from_handles` returns `Err(NativeIslandError::UnsupportedOnWayland)`, while `attach_or_fallback` returns an idempotent fallback host that never claims native focus so input stays routed to GPU `TextEditor`.
- **Cross-platform offline test seams**: `Win32HostCore<FakeWin32Backend>`, `X11HostCore<FakeX11Backend>`, `WaylandFallbackHost`, and `MockNativeViewHost` run on every host OS without a display server.

## Usage

```rust
use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;
use ironside_platform::{MockNativeViewHost, NativeIslandManager, NativeTextInputState};

let mut manager = NativeIslandManager::new(MockNativeViewHost::default());
manager.update_viewport(Size::new(640.0, 360.0), 1.0);

let input_id = WidgetId::new(1);
manager.sync(&[NativeTextInputState {
    id: input_id,
    frame: Rect::new(16.0, 48.0, 240.0, 32.0),
    value: "Hello".into(),
    placeholder: "Enter text...".into(),
    visible: true,
}]);

assert!(manager.should_route_keyboard_to_runtime());
```

Run the unified cross-platform hybrid rendering example (macOS / Windows / Linux X11 & Wayland fallback):

```bash
cargo run -p ironside-ui --example native-island
```

## Testing & Cross-Target Checks

Run host unit tests (including full Win32 & X11/Wayland offline state-machine seams) plus three-target Clippy checks:

```bash
cargo test -p ironside-platform
cargo clippy -p ironside-platform --all-targets -- -D warnings
cargo clippy -p ironside-platform --all-targets --target x86_64-unknown-linux-gnu -- -D warnings
cargo clippy -p ironside-platform --all-targets --target x86_64-pc-windows-msvc -- -D warnings
```

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
