//! Stateful CPU [`SoftwareRenderer`] with dirty-region incremental redraws and full `RenderScene`
//! primitive coverage (ADR-0029 §3–4).

use std::collections::HashMap;

use ironside_core::geometry::Size;
use ironside_core::render::Renderer;
use ironside_core::scene::{ImageId, RenderScene};
use ironside_core::semantic::{MediaCapabilityMatrix, MediaRenderMode};
use ironside_core::types::Error;
use ironside_engine::dirty_diff::{DEFAULT_MAX_DIRTY_RECTS, DirtyRegions, diff_render_scenes};
use tiny_skia::{Pixmap, PremultipliedColorU8};

use crate::clip_layer::pixmap_to_straight_rgba;
use crate::dispatch::rasterize_scene_filtered;
use crate::text::SoftwareTextEngine;

/// Straight RGBA8 framebuffer output produced by [`SoftwareRenderer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoftwareFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl SoftwareFrame {
    /// Reads the RGBA8 pixel at `(x, y)` or `None` if out of bounds.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let off = ((y * self.width + x) as usize) * 4;
        Some([
            self.pixels[off],
            self.pixels[off + 1],
            self.pixels[off + 2],
            self.pixels[off + 3],
        ])
    }
}

/// Pure-Rust CPU software renderer backed by `tiny-skia` and `cosmic-text`.
pub struct SoftwareRenderer {
    text_engine: SoftwareTextEngine,
    images: HashMap<ImageId, Pixmap>,
    cached_pixmap: Option<Pixmap>,
    cached_size: (u32, u32),
    cached_scale: f32,
    last_scene: Option<RenderScene>,
    max_dirty_rects: usize,
    incremental_redraw_count: u64,
    full_redraw_count: u64,
}

impl SoftwareRenderer {
    /// Creates a new CPU software renderer with default dirty-rect limit (`8`).
    pub fn new() -> Self {
        Self {
            text_engine: SoftwareTextEngine::new(),
            images: HashMap::new(),
            cached_pixmap: None,
            cached_size: (0, 0),
            cached_scale: 1.0,
            last_scene: None,
            max_dirty_rects: DEFAULT_MAX_DIRTY_RECTS,
            incremental_redraw_count: 0,
            full_redraw_count: 0,
        }
    }

    /// Creates a deterministic CPU software renderer without loading host OS system fonts.
    ///
    /// Call [`Self::register_font_bytes`] to supply explicit embedded fonts so cross-OS rendering
    /// cannot drift with host `fontconfig` or installed system font families.
    pub fn new_without_system_fonts() -> Self {
        Self {
            text_engine: SoftwareTextEngine::new_without_system_fonts(),
            images: HashMap::new(),
            cached_pixmap: None,
            cached_size: (0, 0),
            cached_scale: 1.0,
            last_scene: None,
            max_dirty_rects: DEFAULT_MAX_DIRTY_RECTS,
            incremental_redraw_count: 0,
            full_redraw_count: 0,
        }
    }

    /// Overrides the maximum number of merged dirty rectangles before degrading to a full redraw.
    pub fn set_max_dirty_rects(&mut self, max_rects: usize) {
        self.max_dirty_rects = max_rects;
    }

    /// Registers custom font bytes (TTF/OTF/TTC) into the software text engine.
    pub fn register_font_bytes(&mut self, bytes: Vec<u8>) {
        self.text_engine.register_font_bytes(bytes);
        self.invalidate_cache();
    }

    /// Uploads or replaces a straight RGBA8 bitmap texture for `DrawCall::Image`.
    pub fn upload_rgba_texture(
        &mut self,
        id: ImageId,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), Error> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| Error::RenderError("software texture size overflow".into()))?;
        if width == 0 || height == 0 || rgba.len() != expected {
            return Err(Error::RenderError(format!(
                "invalid RGBA8 texture dimensions {width}x{height} (len={})",
                rgba.len()
            )));
        }
        let mut pm = Pixmap::new(width, height)
            .ok_or_else(|| Error::RenderError("failed to allocate software image pixmap".into()))?;
        for (dst, src) in pm.pixels_mut().iter_mut().zip(rgba.chunks_exact(4)) {
            let a = src[3];
            let premul = if a == 255 {
                PremultipliedColorU8::from_rgba(src[0], src[1], src[2], 255)
            } else {
                let r = ((u16::from(src[0]) * u16::from(a) + 127) / 255) as u8;
                let g = ((u16::from(src[1]) * u16::from(a) + 127) / 255) as u8;
                let b = ((u16::from(src[2]) * u16::from(a) + 127) / 255) as u8;
                PremultipliedColorU8::from_rgba(r, g, b, a)
            };
            *dst = premul.unwrap_or(PremultipliedColorU8::TRANSPARENT);
        }
        self.images.insert(id, pm);
        self.invalidate_cache();
        Ok(())
    }

    /// Removes a previously uploaded bitmap texture.
    pub fn remove_texture(&mut self, id: ImageId) {
        if self.images.remove(&id).is_some() {
            self.invalidate_cache();
        }
    }

    /// Clears cached frame state so the next render performs a full redraw.
    pub fn invalidate_cache(&mut self) {
        self.last_scene = None;
    }

    /// Number of partial dirty-rect redraws performed since creation.
    pub const fn incremental_redraw_count(&self) -> u64 {
        self.incremental_redraw_count
    }

    /// Number of full-frame redraws performed since creation.
    pub const fn full_redraw_count(&self) -> u64 {
        self.full_redraw_count
    }

    /// Reports media rendering capabilities for CPU software rendering.
    pub fn media_capabilities(&self, has_media_provider: bool) -> MediaCapabilityMatrix {
        MediaCapabilityMatrix {
            video: if has_media_provider {
                MediaRenderMode::GpuTexture
            } else {
                MediaRenderMode::FallbackSummary
            },
            audio: if has_media_provider {
                MediaRenderMode::NativeHardware
            } else {
                MediaRenderMode::FallbackSummary
            },
            vector_graphic: if cfg!(feature = "vector") {
                MediaRenderMode::GpuTexture
            } else {
                MediaRenderMode::FallbackSummary
            },
            canvas: MediaRenderMode::GpuTexture,
        }
    }

    /// Renders a full `RenderScene` into a fresh RGBA8 framebuffer without reusing cached pixels.
    pub fn render_to_rgba(
        &mut self,
        scene: &RenderScene,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<SoftwareFrame, Error> {
        let (pw, ph, scale) = physical_dimensions(logical_size, scale_factor)?;
        let mut pixmap = Pixmap::new(pw, ph)
            .ok_or_else(|| Error::RenderError(format!("failed to allocate {pw}x{ph} pixmap")))?;
        rasterize_scene_filtered(
            &mut pixmap,
            scene,
            scale,
            None,
            &mut self.text_engine,
            &self.images,
        );
        Ok(SoftwareFrame {
            width: pw,
            height: ph,
            pixels: pixmap_to_straight_rgba(&pixmap),
        })
    }

    /// Renders `scene` incrementally using frame-to-frame [`DirtyRegions`] differencing.
    pub fn render_to_rgba_incremental(
        &mut self,
        scene: &RenderScene,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Result<(SoftwareFrame, DirtyRegions), Error> {
        let (pw, ph, scale) = physical_dimensions(logical_size, scale_factor)?;
        let size_or_scale_changed = self.cached_pixmap.is_none()
            || self.cached_size != (pw, ph)
            || (self.cached_scale - scale).abs() > 1e-4;

        let dirty = if size_or_scale_changed {
            DirtyRegions::FullFrame
        } else {
            diff_render_scenes(
                self.last_scene.as_ref(),
                scene,
                logical_size,
                self.max_dirty_rects,
            )
        };

        match &dirty {
            DirtyRegions::Clean => {}
            DirtyRegions::FullFrame => {
                let mut pixmap = Pixmap::new(pw, ph).ok_or_else(|| {
                    Error::RenderError(format!("failed to allocate {pw}x{ph} pixmap"))
                })?;
                rasterize_scene_filtered(
                    &mut pixmap,
                    scene,
                    scale,
                    None,
                    &mut self.text_engine,
                    &self.images,
                );
                self.cached_pixmap = Some(pixmap);
                self.cached_size = (pw, ph);
                self.cached_scale = scale;
                self.full_redraw_count += 1;
            }
            DirtyRegions::Regions(rects) => {
                let mut pixmap = self
                    .cached_pixmap
                    .take()
                    .ok_or_else(|| Error::RenderError("missing cached software pixmap".into()))?;
                let mut scratch = Pixmap::new(pw, ph).ok_or_else(|| {
                    Error::RenderError(format!("failed to allocate {pw}x{ph} scratch pixmap"))
                })?;
                rasterize_scene_filtered(
                    &mut scratch,
                    scene,
                    scale,
                    Some(rects),
                    &mut self.text_engine,
                    &self.images,
                );
                let dst = pixmap.data_mut();
                let src = scratch.data();
                for &r in rects {
                    let x0 = (r.x * scale).floor().clamp(0.0, pw as f32) as u32;
                    let y0 = (r.y * scale).floor().clamp(0.0, ph as f32) as u32;
                    let x1 = ((r.x + r.width) * scale).ceil().clamp(0.0, pw as f32) as u32;
                    let y1 = ((r.y + r.height) * scale).ceil().clamp(0.0, ph as f32) as u32;
                    if x1 <= x0 || y1 <= y0 {
                        continue;
                    }
                    let byte_len = ((x1 - x0) as usize) * 4;
                    for row in y0..y1 {
                        let off = ((row * pw + x0) as usize) * 4;
                        dst[off..off + byte_len].copy_from_slice(&src[off..off + byte_len]);
                    }
                }
                self.cached_pixmap = Some(pixmap);
                self.incremental_redraw_count += 1;
            }
        }

        self.last_scene = Some(scene.clone());
        let pm = self
            .cached_pixmap
            .as_ref()
            .ok_or_else(|| Error::RenderError("missing cached software pixmap".into()))?;
        Ok((
            SoftwareFrame {
                width: pw,
                height: ph,
                pixels: pixmap_to_straight_rgba(pm),
            },
            dirty,
        ))
    }
}

impl Default for SoftwareRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer for SoftwareRenderer {
    fn name(&self) -> &'static str {
        "SoftwareRenderer"
    }

    fn supports(&self, capability: &str) -> bool {
        let base = matches!(
            capability,
            "rectangle"
                | "corner_radius"
                | "border"
                | "clip"
                | "text"
                | "hidpi"
                | "headless"
                | "image"
                | "gradient"
                | "shadow"
                | "layer"
                | "dirty_rects"
                | "software_fallback"
        );
        base || (cfg!(feature = "vector") && matches!(capability, "path" | "vector_graphic"))
    }

    fn render(&mut self, scene: &RenderScene) {
        self.last_scene = Some(scene.clone());
    }
}

fn physical_dimensions(logical: Size<f32>, scale: f32) -> Result<(u32, u32, f32), Error> {
    if !logical.width.is_finite()
        || !logical.height.is_finite()
        || !scale.is_finite()
        || logical.width <= 0.0
        || logical.height <= 0.0
        || scale <= 0.0
    {
        return Err(Error::RenderError(format!(
            "invalid software viewport {}x{} @ scale {scale}",
            logical.width, logical.height
        )));
    }
    let pw = (logical.width * scale).round().max(1.0) as u32;
    let ph = (logical.height * scale).round().max(1.0) as u32;
    Ok((pw, ph, scale))
}
