//! Pure-Rust CPU text shaping, measurement, and dual-channel (`R8` mask + `RGBA8` color)
//! antialiased glyph blitting via `cosmic-text` with `< 2.0x` quarter-px subpixel caching
//! (ADR-0029 / ADR-0036 §2).

mod blit;
mod cache;
mod measurer;
mod rich;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use cosmic_text::{
    Align, Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, Style as FontStyle,
    SubpixelBin, SwashCache, SwashContent, Weight, Wrap,
};
use ironside_core::geometry::Rect;
use ironside_core::scene::SceneTextStyle;
use ironside_core::style::{Color, FontWeight, TextModifiers};
use ironside_core::text::{DEFAULT_LINE_HEIGHT_RATIO, TextAlign};
use tiny_skia::{Mask, Pixmap, Transform as SkTransform};

use crate::clip_layer::{fill_solid_rect, to_skia_color};
use blit::{
    blit_color_rgba8, blit_color_rgba8_transformed, blit_mask_r8, blit_mask_r8_transformed,
    glyph_affine_transform, is_pure_scale_translate,
};
use cache::{
    CachedColorGlyph, CachedMaskGlyph, ChannelLruCache, DEFAULT_COLOR_CACHE_CAPACITY,
    DEFAULT_MASK_CACHE_CAPACITY,
};

pub use measurer::SoftwareTextMeasurer;

/// Quantizes horizontal glyph placement into `(whole_px, quarter_bin)`:
/// - `< 2.0x` scale: 4 quarter-pixel bins (`0..=3`, 1/4 logical px steps) for crisp low-DPI text
/// - `>= 2.0x` scale: whole-pixel (`bin == 0`) to conserve atlas cache footprint
pub fn quantize_horizontal_subpixel_quarter(x_px: f32, scale_factor: f32) -> (i32, u8) {
    if !x_px.is_finite() {
        return (0, 0);
    }
    if !scale_factor.is_finite() || scale_factor >= 2.0 {
        return (x_px.round() as i32, 0);
    }
    let quarters = (x_px * 4.0).round() as i64;
    (quarters.div_euclid(4) as i32, quarters.rem_euclid(4) as u8)
}

pub(super) fn quarter_bin_to_cosmic(bin: u8) -> SubpixelBin {
    match bin & 3 {
        0 => SubpixelBin::Zero,
        1 => SubpixelBin::One,
        2 => SubpixelBin::Two,
        _ => SubpixelBin::Three,
    }
}

pub(super) fn map_family(fam: &str) -> Family<'_> {
    match fam {
        "serif" => Family::Serif,
        "monospace" => Family::Monospace,
        "sans-serif" => Family::SansSerif,
        other => Family::Name(other),
    }
}

pub(super) fn map_align(align: TextAlign) -> Option<Align> {
    match align {
        TextAlign::Left => Some(Align::Left),
        TextAlign::Center => Some(Align::Center),
        TextAlign::Right => Some(Align::Right),
        TextAlign::Justify => Some(Align::Justified),
    }
}

/// Software text rasterizer with physically separated bounded `R8` mask and `RGBA8` color LRU caches.
pub(crate) struct SoftwareTextEngine {
    font_system: FontSystem,
    swash_cache: SwashCache,
    mask_cache: ChannelLruCache<Option<CachedMaskGlyph>>,
    color_cache: ChannelLruCache<CachedColorGlyph>,
    extra_fonts: Vec<Arc<Vec<u8>>>,
}

impl SoftwareTextEngine {
    pub(crate) fn new() -> Self {
        Self::with_cache_limits(DEFAULT_MASK_CACHE_CAPACITY, DEFAULT_COLOR_CACHE_CAPACITY)
    }

    pub(crate) fn new_without_system_fonts() -> Self {
        let db = cosmic_text::fontdb::Database::new();
        Self {
            font_system: FontSystem::new_with_locale_and_db("en-US".to_string(), db),
            swash_cache: SwashCache::new(),
            mask_cache: ChannelLruCache::new(DEFAULT_MASK_CACHE_CAPACITY),
            color_cache: ChannelLruCache::new(DEFAULT_COLOR_CACHE_CAPACITY),
            extra_fonts: Vec::new(),
        }
    }

    pub(crate) fn with_cache_limits(mask_capacity: usize, color_capacity: usize) -> Self {
        Self {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            mask_cache: ChannelLruCache::new(mask_capacity),
            color_cache: ChannelLruCache::new(color_capacity),
            extra_fonts: Vec::new(),
        }
    }

    pub(crate) fn register_font_bytes(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        let arc = Arc::new(bytes);
        self.font_system.db_mut().load_font_data((*arc).clone());
        self.extra_fonts.push(arc);
        self.mask_cache.clear();
        self.color_cache.clear();
    }

    #[cfg(test)]
    pub(crate) fn cache_counts(&self) -> (usize, usize) {
        let masks = self.mask_cache.count_matching(Option::is_some);
        let colors = self.color_cache.count_matching(|_| true);
        (masks, colors)
    }

    #[cfg(test)]
    pub(crate) fn eviction_counts(&self) -> (u64, u64) {
        (self.mask_cache.evictions(), self.color_cache.evictions())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_text(
        &mut self,
        pixmap: &mut Pixmap,
        content: &str,
        bounds: Rect<f32>,
        color: Color,
        font_size: f32,
        text_style: Option<&SceneTextStyle>,
        modifiers: TextModifiers,
        opacity: f32,
        scale: f32,
        transform: SkTransform,
        mask: Option<&Mask>,
    ) {
        if content.is_empty() || color.a == 0 || opacity <= 0.0 {
            return;
        }
        let size = if font_size.is_finite() {
            font_size.max(1.0)
        } else {
            14.0
        };
        let lh_ratio = text_style
            .and_then(|s| s.line_height)
            .filter(|v| v.is_finite() && *v > 0.5)
            .unwrap_or(DEFAULT_LINE_HEIGHT_RATIO);
        let logical_lh = (size * lh_ratio).ceil();

        let mut attrs = Attrs::new();
        if let Some(style) = text_style {
            if let Some(fam) = style.font_family.as_deref() {
                attrs = attrs.family(map_family(fam));
            }
            if let Some(weight) = style.font_weight {
                attrs = attrs.weight(map_weight(weight));
            }
        }
        if modifiers.bold {
            attrs = attrs.weight(Weight::BOLD);
        }
        if modifiers.italic {
            attrs = attrs.style(FontStyle::Italic);
        }

        let eff_opacity = if modifiers.dim {
            opacity * 0.65
        } else {
            opacity
        };
        let phys_size = (size * scale).max(1.0);
        let phys_lh = (logical_lh * scale).max(1.0);
        let max_w = (bounds.width > 0.0).then_some(bounds.width * scale);

        let mut buf = Buffer::new(&mut self.font_system, Metrics::new(phys_size, phys_lh));
        buf.set_wrap(&mut self.font_system, Wrap::WordOrGlyph);
        buf.set_size(&mut self.font_system, max_w, None);
        buf.set_text(
            &mut self.font_system,
            content,
            &attrs,
            Shaping::Advanced,
            None,
        );
        buf.shape_until_scroll(&mut self.font_system, false);

        let pure_translate = is_pure_scale_translate(transform, scale);
        let mut origin = tiny_skia::Point::from_xy(bounds.x, bounds.y);
        transform.map_point(&mut origin);
        let ox = origin.x;
        let oy = origin.y;

        let alpha_scale = (f32::from(color.a) / 255.0) * eff_opacity.clamp(0.0, 1.0);
        let mut drew_any = false;
        for run in buf.layout_runs() {
            let baseline_y = oy + run.line_y;
            for glyph in run.glyphs.iter() {
                if self.blit_layout_glyph(
                    pixmap,
                    glyph,
                    run.line_y,
                    bounds,
                    ox,
                    baseline_y,
                    color,
                    alpha_scale,
                    scale,
                    pure_translate,
                    transform,
                    mask,
                ) {
                    drew_any = true;
                }
            }
            if modifiers.underline && run.line_w > 0.0 {
                let line_rect = Rect::new(
                    bounds.x,
                    bounds.y + (run.line_y + phys_size * 0.12) / scale,
                    run.line_w / scale,
                    (1.0_f32).max(size * 0.07),
                );
                fill_solid_rect(
                    pixmap,
                    line_rect,
                    to_skia_color(color, eff_opacity),
                    transform,
                    mask,
                );
            }
            if modifiers.strikethrough && run.line_w > 0.0 {
                let line_rect = Rect::new(
                    bounds.x,
                    bounds.y + (run.line_y - phys_size * 0.32) / scale,
                    run.line_w / scale,
                    (1.0_f32).max(size * 0.07),
                );
                fill_solid_rect(
                    pixmap,
                    line_rect,
                    to_skia_color(color, eff_opacity),
                    transform,
                    mask,
                );
            }
        }

        if !drew_any {
            let step = (size * 0.55).max(3.0);
            let mut cursor_x = bounds.x;
            let mut cursor_y = bounds.y;
            for ch in content.chars() {
                if ch == '\n' {
                    cursor_x = bounds.x;
                    cursor_y += logical_lh;
                    continue;
                }
                if !ch.is_whitespace() {
                    let g = Rect::new(cursor_x, cursor_y + size * 0.15, step * 0.7, size * 0.7);
                    fill_solid_rect(
                        pixmap,
                        g,
                        to_skia_color(color, eff_opacity),
                        transform,
                        mask,
                    );
                }
                cursor_x += step;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn blit_layout_glyph(
        &mut self,
        pixmap: &mut Pixmap,
        glyph: &cosmic_text::LayoutGlyph,
        run_line_y: f32,
        bounds: Rect<f32>,
        ox: f32,
        baseline_y: f32,
        color: Color,
        alpha_scale: f32,
        scale: f32,
        pure_translate: bool,
        transform: SkTransform,
        mask: Option<&Mask>,
    ) -> bool {
        if pure_translate {
            let physical = glyph.physical((ox, baseline_y), 1.0);
            let phys_x = ox + glyph.x + glyph.font_size * glyph.x_offset;
            let (whole_x, quarter_bin) = quantize_horizontal_subpixel_quarter(phys_x, scale);
            let mut key = physical.cache_key;
            key.x_bin = quarter_bin_to_cosmic(quarter_bin);
            if scale >= 2.0 {
                key.y_bin = SubpixelBin::Zero;
            }
            self.ensure_glyph_cached(key);
            if let Some(cg) = self.color_cache.get_and_touch(&key) {
                blit_color_rgba8(
                    pixmap,
                    whole_x + cg.left,
                    physical.y - cg.top,
                    cg.width,
                    cg.height,
                    &cg.rgba8,
                    alpha_scale,
                    mask,
                );
                return true;
            } else if let Some(Some(mg)) = self.mask_cache.get_and_touch(&key) {
                blit_mask_r8(
                    pixmap,
                    whole_x + mg.left,
                    physical.y - mg.top,
                    mg.width,
                    mg.height,
                    &mg.alpha_r8,
                    color,
                    alpha_scale,
                    mask,
                );
                return true;
            }
            return false;
        }

        let rel_x_px = glyph.x + glyph.font_size * glyph.x_offset;
        let physical = glyph.physical((0.0, run_line_y), 1.0);
        let mut key = physical.cache_key;
        key.x_bin = SubpixelBin::Zero;
        key.y_bin = SubpixelBin::Zero;
        self.ensure_glyph_cached(key);
        if let Some(cg) = self.color_cache.get_and_touch(&key) {
            let xform = glyph_affine_transform(
                transform,
                scale,
                bounds.x,
                bounds.y,
                rel_x_px,
                physical.y as f32,
                cg.left,
                cg.top,
            );
            blit_color_rgba8_transformed(
                pixmap,
                cg.width,
                cg.height,
                &cg.rgba8,
                alpha_scale,
                xform,
                mask,
            );
            true
        } else if let Some(Some(mg)) = self.mask_cache.get_and_touch(&key) {
            let xform = glyph_affine_transform(
                transform,
                scale,
                bounds.x,
                bounds.y,
                rel_x_px,
                physical.y as f32,
                mg.left,
                mg.top,
            );
            blit_mask_r8_transformed(
                pixmap,
                mg.width,
                mg.height,
                &mg.alpha_r8,
                color,
                alpha_scale,
                xform,
                mask,
            );
            true
        } else {
            false
        }
    }

    pub(super) fn ensure_glyph_cached(&mut self, key: CacheKey) {
        if self.color_cache.contains_key(&key) || self.mask_cache.contains_key(&key) {
            return;
        }
        let Some(img) = self
            .swash_cache
            .get_image_uncached(&mut self.font_system, key)
        else {
            self.mask_cache.insert(key, None);
            return;
        };
        if img.placement.width == 0 || img.placement.height == 0 {
            self.mask_cache.insert(key, None);
            return;
        }
        match img.content {
            SwashContent::Color => {
                self.color_cache.insert(
                    key,
                    CachedColorGlyph {
                        width: img.placement.width,
                        height: img.placement.height,
                        left: img.placement.left,
                        top: img.placement.top,
                        rgba8: img.data,
                    },
                );
            }
            SwashContent::Mask => {
                self.mask_cache.insert(
                    key,
                    Some(CachedMaskGlyph {
                        width: img.placement.width,
                        height: img.placement.height,
                        left: img.placement.left,
                        top: img.placement.top,
                        alpha_r8: img.data,
                    }),
                );
            }
            SwashContent::SubpixelMask => {
                let mut alpha_r8 = Vec::with_capacity(img.data.len() / 4);
                for px in img.data.chunks_exact(4) {
                    let a = ((u16::from(px[0]) + u16::from(px[1]) + u16::from(px[2])) / 3) as u8;
                    alpha_r8.push(a);
                }
                self.mask_cache.insert(
                    key,
                    Some(CachedMaskGlyph {
                        width: img.placement.width,
                        height: img.placement.height,
                        left: img.placement.left,
                        top: img.placement.top,
                        alpha_r8,
                    }),
                );
            }
        }
    }
}

pub(super) fn map_weight(w: FontWeight) -> Weight {
    match w {
        FontWeight::Thin => Weight::THIN,
        FontWeight::ExtraLight => Weight::EXTRA_LIGHT,
        FontWeight::Light => Weight::LIGHT,
        FontWeight::Normal => Weight::NORMAL,
        FontWeight::Medium => Weight::MEDIUM,
        FontWeight::SemiBold => Weight::SEMIBOLD,
        FontWeight::Bold => Weight::BOLD,
        FontWeight::ExtraBold => Weight::EXTRA_BOLD,
        FontWeight::Black => Weight::BLACK,
    }
}
