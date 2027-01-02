//! On-device streaming tile rasterizer (`StreamingTileRenderer`) with zero full-screen RGBA8 RAM.
//!
//! Allocates only a single reusable tile buffer in the panel's native pixel format (for example
//! `32x32` RGB565Be = `2,048 bytes` = `2 KB` SRAM instead of `240x320x4 = 307 KB`), clips and
//! rasterizes each [`RenderScene`] tile directly into that buffer, and flushes immediately to
//! any [`EmbeddedDisplaySink`].

use ironside_core::geometry::Rect;
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::Color;
use ironside_render_embedded::pixel::{
    DisplaySpec, EmbeddedPixelFormat, TileRect, rgb8_to_luma_bt709, rgb8_to_rgb565, rgb565_to_rgb8,
};
use ironside_render_embedded::raster::compact_font::BUILTIN_COMPACT_ATLAS;
use ironside_render_embedded::sink::{DisplaySinkError, EmbeddedDisplaySink};

use crate::font::glyph_5x7;

/// Streaming tile-by-tile scene rasterizer requiring only `O(tile_w * tile_h)` SRAM.
#[derive(Debug, Clone)]
pub struct StreamingTileRenderer {
    spec: DisplaySpec,
    tile_width: u16,
    tile_height: u16,
    clear_color: Color,
    tile_buf: Vec<u8>,
}

impl StreamingTileRenderer {
    /// Creates a streaming renderer allocating only ONE native-format tile buffer of size
    /// `tile_width x tile_height` (automatically 8-row aligned for `Mono1VerticalPage`).
    pub fn new(spec: DisplaySpec, tile_width: u16, tile_height: u16) -> Self {
        let tw = tile_width.clamp(1, spec.width.max(1));
        let mut th = tile_height.clamp(1, spec.height.max(1));
        if spec.pixel_format == EmbeddedPixelFormat::Mono1VerticalPage {
            th = th.div_ceil(8).saturating_mul(8).min(spec.height.max(8));
        }
        let capacity = spec.pixel_format.tile_byte_len(tw, th);
        Self {
            spec,
            tile_width: tw,
            tile_height: th,
            clear_color: Color::rgb(0, 0, 0),
            tile_buf: vec![0u8; capacity],
        }
    }

    pub fn with_clear_color(mut self, color: Color) -> Self {
        self.clear_color = color;
        self
    }

    pub const fn display_spec(&self) -> DisplaySpec {
        self.spec
    }

    pub const fn tile_dimensions(&self) -> (u16, u16) {
        (self.tile_width, self.tile_height)
    }

    /// Exact heap byte footprint of the single reusable tile buffer (e.g. `2048` B for 32x32 RGB565).
    pub fn tile_buffer_bytes(&self) -> usize {
        self.tile_buf.capacity()
    }

    /// Streams the entire `scene` tile-by-tile onto `sink` without allocating a full framebuffer.
    /// Returns the total number of tiles flushed.
    pub fn render_to_sink<S: EmbeddedDisplaySink>(
        &mut self,
        scene: &RenderScene,
        sink: &mut S,
    ) -> Result<usize, DisplaySinkError> {
        let mut flushed = 0usize;
        let mut ty = 0u16;
        while ty < self.spec.height {
            let th = self.tile_height.min(self.spec.height - ty);
            let mut tx = 0u16;
            while tx < self.spec.width {
                let tw = self.tile_width.min(self.spec.width - tx);
                let tile = TileRect::new(tx, ty, tw, th);
                let needed = self.spec.pixel_format.tile_byte_len(tw, th);
                self.rasterize_tile(scene, tile, needed);
                sink.flush_tile(tile, self.spec.pixel_format, &self.tile_buf[..needed])?;
                flushed += 1;
                tx = tx.saturating_add(tw);
            }
            ty = ty.saturating_add(th);
        }
        Ok(flushed)
    }

    fn rasterize_tile(&mut self, scene: &RenderScene, tile: TileRect, needed: usize) {
        self.clear_tile(tile, needed);
        let mut clip_stack: Vec<TileRect> = Vec::with_capacity(8);

        for (idx, call) in scene.draw_calls.iter().enumerate() {
            let active_clip = clip_stack.last().copied().unwrap_or(tile);
            let opacity = scene.opacity_for(idx);
            match call {
                DrawCall::PushClip(clip) => {
                    let clip_tile = rect_to_tile(clip.rect, self.spec);
                    clip_stack.push(intersect_rect(active_clip, clip_tile));
                }
                DrawCall::PopClip => {
                    clip_stack.pop();
                }
                DrawCall::Rectangle {
                    rect,
                    color,
                    corner_radius,
                    border,
                } => {
                    if active_clip.is_empty() || !rect_overlaps_tile(*rect, active_clip) {
                        continue;
                    }
                    let c = apply_opacity(*color, opacity);
                    self.fill_rect(*rect, c, *corner_radius, tile, active_clip);
                    if let Some(b) = border
                        && b.width > 0.0
                    {
                        let bc = apply_opacity(b.color, opacity);
                        self.stroke_rect(
                            *rect,
                            b.width.ceil().max(1.0) as i32,
                            bc,
                            tile,
                            active_clip,
                        );
                    }
                }
                DrawCall::GradientRect { rect, gradient, .. } => {
                    if active_clip.is_empty() || !rect_overlaps_tile(*rect, active_clip) {
                        continue;
                    }
                    self.fill_gradient_rect(
                        *rect,
                        apply_opacity(gradient.start, opacity),
                        apply_opacity(gradient.end, opacity),
                        tile,
                        active_clip,
                    );
                }
                DrawCall::Text {
                    position,
                    text,
                    color,
                    font_size,
                } => {
                    if active_clip.is_empty() {
                        continue;
                    }
                    let scale = ((*font_size / 8.0).round() as i32).clamp(1, 4);
                    let start_x = position.x.round() as i32;
                    let start_y = position.y.round() as i32;
                    // Fast bounding rejection when the text origin is already below/right of the tile.
                    if start_y >= (active_clip.y as i32 + active_clip.height as i32) {
                        continue;
                    }
                    let c = apply_opacity(*color, opacity);
                    self.draw_text(start_x, start_y, text, scale, c, tile, active_clip);
                }
                _ => {}
            }
        }
    }

    fn clear_tile(&mut self, tile: TileRect, needed: usize) {
        let c = self.clear_color;
        match self.spec.pixel_format {
            EmbeddedPixelFormat::Rgb565Be | EmbeddedPixelFormat::Rgb565Le => {
                let px = rgb8_to_rgb565(c.r, c.g, c.b);
                let bytes = if self.spec.pixel_format == EmbeddedPixelFormat::Rgb565Be {
                    px.to_be_bytes()
                } else {
                    px.to_le_bytes()
                };
                for idx in (0..needed).step_by(2) {
                    self.tile_buf[idx] = bytes[0];
                    self.tile_buf[idx + 1] = bytes[1];
                }
            }
            EmbeddedPixelFormat::Gray8 => {
                let y = rgb8_to_luma_bt709(c.r, c.g, c.b);
                self.tile_buf[..needed].fill(y);
            }
            EmbeddedPixelFormat::Mono1Msb | EmbeddedPixelFormat::Mono1VerticalPage => {
                let on = rgb8_to_luma_bt709(c.r, c.g, c.b) >= 128;
                self.tile_buf[..needed].fill(if on { 0xFF } else { 0x00 });
                let _ = tile;
            }
        }
    }

    fn blend_pixel(&mut self, gx: i32, gy: i32, color: Color, tile: TileRect, clip: TileRect) {
        if color.a == 0
            || gx < clip.x as i32
            || gy < clip.y as i32
            || gx >= (clip.x as i32 + clip.width as i32)
            || gy >= (clip.y as i32 + clip.height as i32)
        {
            return;
        }
        let lx = (gx - tile.x as i32) as usize;
        let ly = (gy - tile.y as i32) as usize;
        let w = tile.width as usize;

        match self.spec.pixel_format {
            EmbeddedPixelFormat::Rgb565Be | EmbeddedPixelFormat::Rgb565Le => {
                let big = self.spec.pixel_format == EmbeddedPixelFormat::Rgb565Be;
                let off = (ly * w + lx) * 2;
                let (r, g, b) = if color.a == 255 {
                    (color.r, color.g, color.b)
                } else {
                    let prev_px = if big {
                        u16::from_be_bytes([self.tile_buf[off], self.tile_buf[off + 1]])
                    } else {
                        u16::from_le_bytes([self.tile_buf[off], self.tile_buf[off + 1]])
                    };
                    let (pr, pg, pb) = rgb565_to_rgb8(prev_px);
                    let a = color.a as u16;
                    let inv = 255 - a;
                    (
                        ((color.r as u16 * a + pr as u16 * inv) / 255) as u8,
                        ((color.g as u16 * a + pg as u16 * inv) / 255) as u8,
                        ((color.b as u16 * a + pb as u16 * inv) / 255) as u8,
                    )
                };
                let encoded = rgb8_to_rgb565(r, g, b);
                let bytes = if big {
                    encoded.to_be_bytes()
                } else {
                    encoded.to_le_bytes()
                };
                self.tile_buf[off] = bytes[0];
                self.tile_buf[off + 1] = bytes[1];
            }
            EmbeddedPixelFormat::Gray8 => {
                let off = ly * w + lx;
                let luma = rgb8_to_luma_bt709(color.r, color.g, color.b);
                if color.a == 255 {
                    self.tile_buf[off] = luma;
                } else {
                    let a = color.a as u16;
                    let inv = 255 - a;
                    self.tile_buf[off] =
                        ((luma as u16 * a + self.tile_buf[off] as u16 * inv) / 255) as u8;
                }
            }
            EmbeddedPixelFormat::Mono1Msb => {
                let row_bytes = w.div_ceil(8);
                let idx = ly * row_bytes + (lx / 8);
                let mask = 1u8 << (7 - (lx % 8));
                if rgb8_to_luma_bt709(color.r, color.g, color.b) >= 128 {
                    self.tile_buf[idx] |= mask;
                } else {
                    self.tile_buf[idx] &= !mask;
                }
            }
            EmbeddedPixelFormat::Mono1VerticalPage => {
                let page = ly / 8;
                let bit = ly % 8;
                let idx = page * w + lx;
                let mask = 1u8 << bit;
                if rgb8_to_luma_bt709(color.r, color.g, color.b) >= 128 {
                    self.tile_buf[idx] |= mask;
                } else {
                    self.tile_buf[idx] &= !mask;
                }
            }
        }
    }

    fn fill_rect(
        &mut self,
        rect: Rect<f32>,
        color: Color,
        corner_radius: f32,
        tile: TileRect,
        clip: TileRect,
    ) {
        let x0 = (rect.x.floor() as i32).max(clip.x as i32);
        let y0 = (rect.y.floor() as i32).max(clip.y as i32);
        let x1 = ((rect.x + rect.width).ceil() as i32).min(clip.x as i32 + clip.width as i32);
        let y1 = ((rect.y + rect.height).ceil() as i32).min(clip.y as i32 + clip.height as i32);
        let r = corner_radius.min(rect.width * 0.5).min(rect.height * 0.5);
        for y in y0..y1 {
            for x in x0..x1 {
                if r > 0.5 && !point_in_rounded_rect(x as f32 + 0.5, y as f32 + 0.5, rect, r) {
                    continue;
                }
                self.blend_pixel(x, y, color, tile, clip);
            }
        }
    }

    fn fill_gradient_rect(
        &mut self,
        rect: Rect<f32>,
        start: Color,
        end: Color,
        tile: TileRect,
        clip: TileRect,
    ) {
        let x0 = (rect.x.floor() as i32).max(clip.x as i32);
        let y0 = (rect.y.floor() as i32).max(clip.y as i32);
        let x1 = ((rect.x + rect.width).ceil() as i32).min(clip.x as i32 + clip.width as i32);
        let y1 = ((rect.y + rect.height).ceil() as i32).min(clip.y as i32 + clip.height as i32);
        let span = rect.height.max(1.0);
        for y in y0..y1 {
            let t = ((y as f32 - rect.y) / span).clamp(0.0, 1.0);
            let c = Color::rgba(
                lerp_u8(start.r, end.r, t),
                lerp_u8(start.g, end.g, t),
                lerp_u8(start.b, end.b, t),
                lerp_u8(start.a, end.a, t),
            );
            for x in x0..x1 {
                self.blend_pixel(x, y, c, tile, clip);
            }
        }
    }

    fn stroke_rect(
        &mut self,
        rect: Rect<f32>,
        thickness: i32,
        color: Color,
        tile: TileRect,
        clip: TileRect,
    ) {
        let rx0 = rect.x.floor() as i32;
        let ry0 = rect.y.floor() as i32;
        let rx1 = (rect.x + rect.width).ceil() as i32;
        let ry1 = (rect.y + rect.height).ceil() as i32;
        let x0 = rx0.max(clip.x as i32);
        let y0 = ry0.max(clip.y as i32);
        let x1 = rx1.min(clip.x as i32 + clip.width as i32);
        let y1 = ry1.min(clip.y as i32 + clip.height as i32);
        for y in y0..y1 {
            for x in x0..x1 {
                let on_edge = x < rx0 + thickness
                    || x >= rx1 - thickness
                    || y < ry0 + thickness
                    || y >= ry1 - thickness;
                if on_edge {
                    self.blend_pixel(x, y, color, tile, clip);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        start_x: i32,
        start_y: i32,
        text: &str,
        scale: i32,
        color: Color,
        tile: TileRect,
        clip: TileRect,
    ) {
        let mut cursor_x = start_x;
        let mut cursor_y = start_y;
        let clip_x1 = clip.x as i32 + clip.width as i32;
        let clip_y1 = clip.y as i32 + clip.height as i32;
        for ch in text.chars() {
            if ch == '\n' {
                cursor_x = start_x;
                cursor_y += 8 * scale;
                continue;
            }
            if let Some(glyph) = BUILTIN_COMPACT_ATLAS.lookup(ch) {
                let gw = (glyph.width as i32) * scale;
                let gh = (glyph.height as i32) * scale;
                if cursor_x + gw > clip.x as i32
                    && cursor_x < clip_x1
                    && cursor_y + gh > clip.y as i32
                    && cursor_y < clip_y1
                {
                    BUILTIN_COMPACT_ATLAS.rasterize_glyph(
                        glyph,
                        cursor_x,
                        cursor_y,
                        scale,
                        |px, py| self.blend_pixel(px, py, color, tile, clip),
                    );
                }
                cursor_x += (glyph.advance_x as i32) * scale;
                continue;
            }
            if cursor_x + 5 * scale > clip.x as i32
                && cursor_x < clip_x1
                && cursor_y + 7 * scale > clip.y as i32
                && cursor_y < clip_y1
            {
                let glyph = glyph_5x7(ch);
                for (col_idx, &bits) in glyph.iter().enumerate() {
                    for row_idx in 0..7 {
                        if ((bits >> row_idx) & 1) != 0 {
                            for sy in 0..scale {
                                for sx in 0..scale {
                                    self.blend_pixel(
                                        cursor_x + (col_idx as i32) * scale + sx,
                                        cursor_y + row_idx * scale + sy,
                                        color,
                                        tile,
                                        clip,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            cursor_x += 6 * scale;
        }
    }
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t)
        .round()
        .clamp(0.0, 255.0) as u8
}

fn apply_opacity(color: Color, opacity: f32) -> Color {
    let a = ((color.a as f32) * opacity.clamp(0.0, 1.0)).round() as u8;
    Color::rgba(color.r, color.g, color.b, a)
}

fn rect_overlaps_tile(rect: Rect<f32>, clip: TileRect) -> bool {
    let rx0 = rect.x.floor() as i32;
    let ry0 = rect.y.floor() as i32;
    let rx1 = (rect.x + rect.width).ceil() as i32;
    let ry1 = (rect.y + rect.height).ceil() as i32;
    rx1 > clip.x as i32
        && ry1 > clip.y as i32
        && rx0 < (clip.x as i32 + clip.width as i32)
        && ry0 < (clip.y as i32 + clip.height as i32)
}

fn rect_to_tile(rect: Rect<f32>, spec: DisplaySpec) -> TileRect {
    let x0 = rect.x.floor().clamp(0.0, spec.width as f32) as u16;
    let y0 = rect.y.floor().clamp(0.0, spec.height as f32) as u16;
    let x1 = (rect.x + rect.width)
        .ceil()
        .clamp(x0 as f32, spec.width as f32) as u16;
    let y1 = (rect.y + rect.height)
        .ceil()
        .clamp(y0 as f32, spec.height as f32) as u16;
    TileRect::new(x0, y0, x1 - x0, y1 - y0)
}

fn intersect_rect(a: TileRect, b: TileRect) -> TileRect {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = a.x.saturating_add(a.width).min(b.x.saturating_add(b.width));
    let y1 =
        a.y.saturating_add(a.height)
            .min(b.y.saturating_add(b.height));
    TileRect::new(x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
}

fn point_in_rounded_rect(px: f32, py: f32, rect: Rect<f32>, radius: f32) -> bool {
    let left = rect.x + radius;
    let right = rect.x + rect.width - radius;
    let top = rect.y + radius;
    let bottom = rect.y + rect.height - radius;
    let cx = px.clamp(left, right);
    let cy = py.clamp(top, bottom);
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy <= radius * radius
}
