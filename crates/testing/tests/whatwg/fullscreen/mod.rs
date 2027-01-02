//! WHATWG Fullscreen API Living Standard conformance tests.
//!
//! Specification: <https://fullscreen.spec.whatwg.org/>
//!
//! Active tests (`active.rs`) strictly exercise shipped Ironside production APIs:
//! - `ironside_core::system_ui` (`SystemBarsConfig`, `EdgeToEdgeMode`, `SystemBarStyle`,
//!   `WindowDecorations`, `TitleBarMode`, `WindowInsets`, `SafeAreaInsets`, `KeyboardInsets`,
//!   `DisplayInfo`, `ScreenOrientation`, `PlatformCapabilities`)
//! - `ironside_core::component::WindowEvent::FullscreenChanged` & `Runtime::dispatch_event`
//! - `ironside_platform::window_control` (`WindowController`, `WindowControlError`,
//!   `TaskbarProgressState`)
//!
//! Browser-specific DOM fullscreen APIs (`Element.requestFullscreen(options)`, fullscreen
//! element ready check, top-layer element stack, `Document`/`ShadowRoot.fullscreenElement`
//! retargeting, `::backdrop` & `:fullscreen`, `Document.exitFullscreen()`, removing steps,
//! and `fullscreenchange`/`fullscreenerror` dispatch) are tracked as WPT-grade table-driven
//! Option A `#[ignore = "spec gap: ..."]` tests in `top_layer.rs`.

mod active;
mod top_layer;
