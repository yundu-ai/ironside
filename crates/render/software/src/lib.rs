//! Pure-Rust CPU software rendering backend for Ironside powered by `tiny-skia` and `cosmic-text`
//! (ADR-0029 §3–4).
//!
//! Consumes the exact same [`ironside_core::scene::RenderScene`] as `ironside-render-gpu`,
//! maintains Layer 4 zero-lateral-dependency isolation, supports frame-to-frame dirty-region partial
//! redraws, and serves as an automatic fallback when GPU adapters are unavailable or suffer
//! unrecoverable `DeviceLost`.
//!
//! **Stability Tier:** Tier 3 (evolving backend/platform layer — experimental items marked in rustdoc; see `docs/STABILITY.md`).

mod clip_layer;
mod dispatch;
mod primitives;
mod renderer;
mod text;
#[cfg(feature = "vector")]
mod vector;

pub use renderer::{SoftwareFrame, SoftwareRenderer};
pub use text::{SoftwareTextMeasurer, quantize_horizontal_subpixel_quarter};
