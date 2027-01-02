//! Bitmap texture registry attachment and GPU upload synchronization for [`DesktopApp`].

use ironside_core::types::Error;
use ironside_engine::bitmap::BitmapTextureRegistry;
use ironside_render_gpu::GpuRenderer;

use super::DesktopApp;

impl DesktopApp {
    pub fn bitmap_registry(&self) -> BitmapTextureRegistry {
        self.bitmap_registry.clone()
    }

    pub fn set_bitmap_registry(&mut self, registry: BitmapTextureRegistry) {
        self.bitmap_registry = registry;
        self.bitmap_sync.mark_registry_switched();
        self.mark_needs_redraw();
    }

    pub fn has_pending_bitmap_sync(&self) -> bool {
        self.bitmap_registry.has_pending_sync(&self.bitmap_sync)
    }

    /// Drains pending bitmap texture uploads and removals into a decoupled render-thread batch.
    #[cfg(all(feature = "desktop-winit", not(target_arch = "wasm32")))]
    pub(crate) fn drain_gpu_texture_sync(
        &mut self,
        reupload_all: bool,
    ) -> (
        Vec<ironside_render_gpu::RgbaTextureUpload>,
        Vec<ironside_core::scene::ImageId>,
    ) {
        let plan = self
            .bitmap_registry
            .plan_sync(&self.bitmap_sync, reupload_all);
        if plan.is_empty() && !reupload_all {
            self.bitmap_sync.mark_synced(plan.target_revision);
            return (Vec::new(), Vec::new());
        }
        let mut removals = Vec::with_capacity(plan.removals.len());
        for id in plan.removals {
            self.bitmap_sync.mark_removed(id);
            removals.push(id);
        }
        let mut uploads = Vec::with_capacity(plan.uploads.len());
        for (id, revision, bitmap) in plan.uploads {
            self.bitmap_sync.mark_uploaded(id, revision);
            uploads.push(ironside_render_gpu::RgbaTextureUpload {
                id,
                width: bitmap.width(),
                height: bitmap.height(),
                rgba: bitmap.rgba().to_vec(),
            });
        }
        self.bitmap_sync.mark_synced(plan.target_revision);
        if !uploads.is_empty() || !removals.is_empty() {
            self.mark_needs_redraw();
        }
        (uploads, removals)
    }

    /// Synchronizes pending bitmap texture uploads and removals into `renderer`.
    pub fn sync_gpu_textures(
        &mut self,
        renderer: &mut GpuRenderer,
        reupload_all: bool,
    ) -> Result<usize, Error> {
        let plan = self
            .bitmap_registry
            .plan_sync(&self.bitmap_sync, reupload_all);
        let mut applied = 0;
        for id in plan.removals {
            renderer.remove_rgba_texture(id);
            self.bitmap_sync.mark_removed(id);
            applied += 1;
        }
        for (id, revision, bitmap) in plan.uploads {
            renderer.upload_rgba_texture(id, bitmap.width(), bitmap.height(), bitmap.rgba())?;
            self.bitmap_sync.mark_uploaded(id, revision);
            applied += 1;
        }
        self.bitmap_sync.mark_synced(plan.target_revision);
        if applied > 0 {
            self.mark_needs_redraw();
        }
        Ok(applied)
    }
}
