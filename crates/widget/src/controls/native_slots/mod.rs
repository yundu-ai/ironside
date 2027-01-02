//! Commercial-grade `.native()` widget bindings built atop Ironside's Native Control Binding
//! (ADR-0041) and Native View Island (ADR-0011/0035) contracts.
//!
//! Provides:
//! - [`SearchBar`]: instant search field with `.native()` OS input & clear affordance.
//! - [`NativeAdSlot`]: zero-WebView native ad container with deterministic GPU House-Ad fallback.
//! - [`MediaPicker`]: photo/camera/file picker trigger with `.native()` host island binding.

#[cfg(feature = "extra-templates")]
mod ad_slot;
mod media_picker;
mod search_bar;
#[cfg(all(test, feature = "extra-templates"))]
mod tests;

#[cfg(feature = "extra-templates")]
pub use ad_slot::NativeAdSlot;
pub use media_picker::{MediaKind, MediaPicker};
pub use search_bar::SearchBar;
