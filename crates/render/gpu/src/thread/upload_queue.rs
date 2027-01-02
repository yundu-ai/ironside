//! Per-frame byte-budgeted RGBA8 texture upload queue for the dedicated render thread.
//!
//! Prevents burst image decoding from starving the single `wgpu::Queue` during active 120 Hz
//! animations by pacing `queue.write_texture` uploads across frames while still guaranteeing
//! forward progress for single textures larger than the per-frame budget.

#[cfg(any(not(target_arch = "wasm32"), test))]
use std::collections::VecDeque;

#[cfg(any(not(target_arch = "wasm32"), test))]
use ironside_core::scene::ImageId;

#[cfg(any(not(target_arch = "wasm32"), test))]
use super::RgbaTextureUpload;

/// Default per-frame GPU texture upload budget (4 MiB) before deferring remaining uploads to
/// subsequent frames.
pub const DEFAULT_TEXTURE_UPLOAD_BUDGET_BYTES: usize = 4 * 1024 * 1024;

/// FIFO upload queue with per-`ImageId` coalescing and per-frame byte budgeting.
#[cfg(any(not(target_arch = "wasm32"), test))]
#[derive(Debug)]
pub(crate) struct TextureUploadQueue {
    pending: VecDeque<RgbaTextureUpload>,
    budget_bytes: usize,
}

#[cfg(any(not(target_arch = "wasm32"), test))]
impl TextureUploadQueue {
    pub(crate) fn new(budget_bytes: usize) -> Self {
        Self {
            pending: VecDeque::new(),
            budget_bytes: budget_bytes.max(1),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.pending.len()
    }

    /// Appends `uploads`, coalescing duplicate `ImageId` entries in-place so stale revisions are
    /// never uploaded to the GPU.
    pub(crate) fn enqueue(&mut self, uploads: Vec<RgbaTextureUpload>) {
        for upload in uploads {
            if let Some(existing) = self.pending.iter_mut().find(|item| item.id == upload.id) {
                *existing = upload;
            } else {
                self.pending.push_back(upload);
            }
        }
    }

    /// Removes any queued upload for `id` (e.g. when a texture removal supersedes a pending upload).
    pub(crate) fn remove(&mut self, id: ImageId) {
        self.pending.retain(|item| item.id != id);
    }

    /// Drops all queued uploads (used on device loss or shutdown).
    pub(crate) fn clear(&mut self) {
        self.pending.clear();
    }

    /// Uploads queued textures until the per-frame byte budget is reached.
    ///
    /// Always uploads at least one texture when the queue is non-empty so a single texture larger
    /// than `budget_bytes` can never starve indefinitely.
    pub(crate) fn drain_frame_budget(
        &mut self,
        mut upload_fn: impl FnMut(&RgbaTextureUpload),
    ) -> usize {
        let mut uploaded_count = 0usize;
        let mut uploaded_bytes = 0usize;
        while let Some(front) = self.pending.front() {
            let next_bytes = front.rgba.len();
            if uploaded_count > 0 && uploaded_bytes.saturating_add(next_bytes) > self.budget_bytes {
                break;
            }
            let Some(item) = self.pending.pop_front() else {
                break;
            };
            upload_fn(&item);
            uploaded_count += 1;
            uploaded_bytes = uploaded_bytes.saturating_add(next_bytes);
        }
        uploaded_count
    }

    /// Uploads all remaining queued textures unconditionally (used before synchronous readback
    /// or flush barriers so callers observe complete, deterministic state).
    pub(crate) fn drain_all(&mut self, mut upload_fn: impl FnMut(&RgbaTextureUpload)) -> usize {
        let mut count = 0usize;
        while let Some(item) = self.pending.pop_front() {
            upload_fn(&item);
            count += 1;
        }
        count
    }

    /// Applies queued uploads directly to `renderer`, either bounded by one frame's byte budget
    /// (`all == false`) or draining all pending items (`all == true`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn drain_into_renderer(
        &mut self,
        renderer: &mut crate::renderer::GpuRenderer,
        all: bool,
    ) -> usize {
        let mut upload = |tex: &RgbaTextureUpload| {
            let _ = renderer.upload_rgba_texture(tex.id, tex.width, tex.height, &tex.rgba);
        };
        if all {
            self.drain_all(&mut upload)
        } else {
            self.drain_frame_budget(&mut upload)
        }
    }
}
