//! Per-window GPU submission channel bridging [`DesktopApp`] to either the decoupled
//! [`RenderThreadHost`] 1-slot conflating mailbox (ADR-0029) or direct UI-thread [`GpuRenderer`].

use std::sync::Arc;

use ironside_core::geometry::Size;
use ironside_render_gpu::{
    GpuRenderer, RenderFrameSnapshot, RenderThreadHost, RenderThreadStats, RenderThreadStatus,
};

use crate::desktop_host::DesktopApp;

/// Active rendering backend owned by each [`super::window_state::HostWindow`].
pub(super) enum WindowRenderer {
    /// Decoupled dedicated render submission thread with 1-slot conflating mailbox (ADR-0029).
    Threaded {
        host: RenderThreadHost,
        next_frame_id: u64,
        textures_initialized: bool,
    },
    /// Direct UI-thread `GpuRenderer` (fallback if spawning the dedicated render thread is
    /// unavailable).
    Direct(Box<GpuRenderer>),
}

impl WindowRenderer {
    /// Creates a [`WindowRenderer`], preferring a decoupled [`RenderThreadHost`] unless the caller
    /// explicitly requires direct UI-thread rendering.
    pub(super) fn try_new_prefer_threaded(
        renderer: GpuRenderer,
        require_direct_textures: bool,
    ) -> Result<Self, ironside_core::types::Error> {
        if require_direct_textures {
            return Ok(Self::Direct(Box::new(renderer)));
        }
        let host = RenderThreadHost::spawn(renderer)?;
        Ok(Self::Threaded {
            host,
            next_frame_id: 0,
            textures_initialized: false,
        })
    }

    pub(super) fn resize(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        match self {
            Self::Threaded { host, .. } => {
                let _ = host.resize_barrier(logical_size, scale_factor);
            }
            Self::Direct(gpu) => {
                gpu.resize(logical_size, scale_factor);
            }
        }
    }

    pub(super) fn render_if_needed(&mut self, app: &mut DesktopApp) {
        match self {
            Self::Threaded {
                host,
                next_frame_id,
                textures_initialized,
            } => {
                if host.stats().status != RenderThreadStatus::Running {
                    return;
                }
                let need_initial = !*textures_initialized && !app.bitmap_registry().is_empty();
                if need_initial || app.has_pending_bitmap_sync() {
                    let (uploads, removals) = app.drain_gpu_texture_sync(need_initial);
                    if host.sync_textures(uploads, removals).is_ok() {
                        *textures_initialized = true;
                    } else {
                        app.request_redraw();
                    }
                }
                if let Some(scene) = app.take_scene_if_needed() {
                    *next_frame_id = next_frame_id.wrapping_add(1).max(1);
                    let snap = RenderFrameSnapshot::new(
                        Arc::new(scene),
                        app.logical_size(),
                        app.scale_factor(),
                        *next_frame_id,
                    );
                    let _ = host.submit_frame(snap);
                }
            }
            Self::Direct(gpu) => {
                if gpu.surface_lifecycle().needs_full_redraw() {
                    app.request_redraw();
                }
                let cache_empty =
                    gpu.texture_cache_stats().0 == 0 && !app.bitmap_registry().is_empty();
                if app.sync_gpu_textures(gpu, cache_empty).is_err() {
                    // Keep dirty so transient upload errors retry on the next redraw.
                    app.request_redraw();
                }
                if let Some(scene) = app.take_scene_if_needed() {
                    let _ = gpu.render_to_surface(&scene);
                }
            }
        }
    }

    #[allow(dead_code)]
    pub(super) fn is_threaded(&self) -> bool {
        matches!(self, Self::Threaded { .. })
    }

    #[allow(dead_code)]
    pub(super) fn stats(&self) -> Option<RenderThreadStats> {
        match self {
            Self::Threaded { host, .. } => Some(host.stats()),
            Self::Direct(_) => None,
        }
    }
}
