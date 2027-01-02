//! Decoupled render submission thread and 1-slot conflating mailbox (ADR-0029).
//!
//! Isolates UI-thread reactive updates and layout from `wgpu` command encoding and presentation
//! behind an immutable `Arc<RenderScene>` snapshot boundary, preventing frame-queue latency
//! accumulation while providing deterministic synchronous barriers for window resize, mobile
//! background suspension, headless pixel readback, and clean shutdown.

#[cfg(not(target_arch = "wasm32"))]
mod host;
mod mailbox;
#[cfg(test)]
mod tests;
mod upload_queue;

use std::sync::Arc;

use ironside_core::geometry::Size;
use ironside_core::scene::{ImageId, RenderScene};

#[cfg(not(target_arch = "wasm32"))]
pub use host::RenderThreadHost;
pub use mailbox::ConflatingMailbox;
pub use upload_queue::DEFAULT_TEXTURE_UPLOAD_BUDGET_BYTES;

/// Decoded RGBA8 bitmap payload queued for upload on the dedicated render thread.
#[derive(Debug, Clone)]
pub struct RgbaTextureUpload {
    pub id: ImageId,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Immutable frame payload delivered from the UI thread to the dedicated render thread.
#[derive(Debug, Clone)]
pub struct RenderFrameSnapshot {
    pub scene: Arc<RenderScene>,
    pub logical_size: Size<f32>,
    pub scale_factor: f32,
    pub frame_id: u64,
}

impl RenderFrameSnapshot {
    /// Creates a new immutable frame snapshot.
    pub fn new(
        scene: Arc<RenderScene>,
        logical_size: Size<f32>,
        scale_factor: f32,
        frame_id: u64,
    ) -> Self {
        Self {
            scene,
            logical_size,
            scale_factor,
            frame_id,
        }
    }
}

/// Lifecycle state reported by the decoupled render thread to the platform host.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RenderThreadStatus {
    /// Actively accepting and rendering frame snapshots.
    #[default]
    Running,
    /// Suspended after draining in-flight GPU work and releasing the active presentation surface.
    Suspended,
    /// Entered unrecoverable GPU failure / device loss; host should degrade to software fallback.
    DeviceLost,
    /// Render thread has exited cleanly.
    ShutDown,
}

/// Cumulative frame counters and status snapshot for a [`ConflatingMailbox`] or [`RenderThreadHost`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RenderThreadStats {
    pub submitted_frames: u64,
    pub rendered_frames: u64,
    pub dropped_frames: u64,
    pub last_rendered_frame_id: Option<u64>,
    pub status: RenderThreadStatus,
}
