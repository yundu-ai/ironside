//! Opt-in `preview-client` C-FFI rendering seam for generic mobile `Preview Client` shells
//! (ADR-0042 / Ticket 07).
//!
//! Strictly gated behind `--features preview-client` (default OFF) and completely excluded from
//! production Release builds and from the 57-symbol stable declarative ABI (`abi_schema.rs`).
//! Zero dependency on `ironside-devtools` or `ironside-debug`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use ironside_core::scene::{DrawCall, ImageId, RenderScene};
use ironside_core::semantic::VectorGraphicData;
use ironside_core::types::Error;

use crate::app_controller::{AppController, AppLifecycleState};
use crate::mobile_bridge::IronsideAppHandle;

fn vector_cache() -> &'static Mutex<HashMap<u64, Arc<VectorGraphicData>>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, Arc<VectorGraphicData>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

impl AppController {
    /// Renders an externally decoded remote [`RenderScene`] directly through the attached local
    /// `GpuRenderer` (or optional `SoftwareRenderer`) without running the local component tree.
    pub fn render_external_scene(
        &mut self,
        scene: &RenderScene,
    ) -> Result<Option<ironside_render_gpu::HeadlessFrame>, Error> {
        if self.state() != AppLifecycleState::Active {
            return Ok(None);
        }
        let logical_size = self
            .app()
            .map(|a| a.logical_size())
            .unwrap_or_else(|| ironside_core::geometry::Size::new(393.0, 852.0));
        let scale = self.app().map_or(1.0, |a| a.scale_factor());
        self.render_scene_direct(scene, logical_size, scale)
    }

    /// Uploads a remote RGBA8 bitmap into the attached local renderer's texture cache.
    pub fn upload_external_image_rgba(
        &mut self,
        id: ImageId,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), Error> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| Error::PlatformError("image dimensions overflow".into()))?;
        if rgba.len() != expected {
            return Err(Error::PlatformError(format!(
                "invalid RGBA byte length: expected {expected}, got {}",
                rgba.len()
            )));
        }
        self.upload_image_direct(id, width, height, rgba)
    }
}

/// Registers a remote `VectorGraphicData` JSON payload in the preview client's vector cache
/// under `content_hash` so stripped `DrawCall::VectorGraphic` entries hydrate before rendering.
///
/// # Safety
/// `json_utf8` must be valid for reads of `json_len` bytes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_preview_register_vector_json(
    content_hash: u64,
    json_utf8: *const u8,
    json_len: usize,
) -> i32 {
    if json_utf8.is_null() || json_len == 0 {
        return -1;
    }
    // SAFETY: Caller guarantees `json_utf8` points to `json_len` readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(json_utf8, json_len) };
    let Ok(data) = serde_json::from_slice::<VectorGraphicData>(bytes) else {
        return -1;
    };
    if let Ok(mut cache) = vector_cache().lock() {
        cache.insert(content_hash, Arc::new(data));
        0
    } else {
        -2
    }
}

/// Uploads a remote RGBA8 bitmap asset directly into the attached renderer's texture table.
///
/// # Safety
/// `handle` must be a valid `IronsideAppHandle` pointer and `rgba_ptr` must be valid for
/// `rgba_len` bytes (`width * height * 4`).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_preview_upload_image_rgba(
    handle: *mut IronsideAppHandle,
    image_id: u64,
    width: u32,
    height: u32,
    rgba_ptr: *const u8,
    rgba_len: usize,
) -> i32 {
    if handle.is_null() || rgba_ptr.is_null() || width == 0 || height == 0 {
        return -1;
    }
    // SAFETY: Caller guarantees valid handle and readable RGBA buffer.
    let handle = unsafe { &mut *handle };
    let rgba = unsafe { std::slice::from_raw_parts(rgba_ptr, rgba_len) };
    match handle
        .controller
        .upload_external_image_rgba(ImageId::new(image_id), width, height, rgba)
    {
        Ok(()) => 0,
        Err(_) => -2,
    }
}

/// Decodes a remote `RenderScene` JSON payload (optionally hydrating stripped `vector_refs` from
/// the local vector cache) and renders it directly through the local GPU / Software renderer.
///
/// Accepts either a raw `RenderScene` JSON object or a wrapper object:
/// `{"scene": <RenderScene>, "vector_refs": [[idx, hash], ...]}`.
///
/// # Safety
/// `handle` must be a valid `IronsideAppHandle` pointer and `scene_json_utf8` must be valid for
/// `scene_json_len` readable bytes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_preview_render_scene_json(
    handle: *mut IronsideAppHandle,
    scene_json_utf8: *const u8,
    scene_json_len: usize,
) -> i32 {
    if handle.is_null() || scene_json_utf8.is_null() || scene_json_len == 0 {
        return -1;
    }
    // SAFETY: Caller guarantees valid handle and readable UTF-8 JSON buffer.
    let handle = unsafe { &mut *handle };
    let bytes = unsafe { std::slice::from_raw_parts(scene_json_utf8, scene_json_len) };

    #[derive(serde::Deserialize)]
    struct WrappedScene {
        scene: RenderScene,
        #[serde(default)]
        vector_refs: Vec<(usize, u64)>,
    }

    let (mut scene, vector_refs) =
        if let Ok(wrapped) = serde_json::from_slice::<WrappedScene>(bytes) {
            (wrapped.scene, wrapped.vector_refs)
        } else if let Ok(raw) = serde_json::from_slice::<RenderScene>(bytes) {
            (raw, Vec::new())
        } else {
            return -1;
        };

    if !vector_refs.is_empty()
        && let Ok(cache) = vector_cache().lock()
    {
        for (idx, hash) in vector_refs {
            if let Some(cached) = cache.get(&hash)
                && let Some(DrawCall::VectorGraphic { data, .. }) = scene.draw_calls.get_mut(idx)
            {
                *data = Arc::clone(cached);
            }
        }
    }

    match handle.controller.render_external_scene(&scene) {
        Ok(_) => 0,
        Err(_) => -2,
    }
}
