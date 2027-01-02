//! macOS `NSView` / `NSTextField` native view island host and cross-platform state machine (ADR-0011).

#[cfg(target_os = "macos")]
mod appkit;
mod backend;
#[cfg(target_os = "macos")]
mod control_views;
#[cfg(target_os = "macos")]
mod controls;
#[cfg(target_os = "macos")]
mod delegate;
pub mod fake;
pub mod model;

#[cfg(test)]
mod tests;

#[cfg(target_os = "macos")]
pub use appkit::MacOsNativeViewHost;
pub use fake::{
    FakeMacOsBackend, FakeMacOsCustomView, FakeMacOsField, FakeMacOsOp, FakeMacOsState,
};
pub use model::{
    MacOsBackend, MacOsHostCore, MacOsRawEvent, logical_to_cocoa_rect, logical_to_view_rect,
};
