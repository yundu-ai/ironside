//! Lightweight embedded bitmap fonts (`#![no_std]`) and standalone `RenderScene` rasterizer
//! (`scene` feature).
//!
//! Renders rectangles, borders, clip regions, 5x7 ASCII text, and RLE-compressed Unicode
//! subset glyphs directly into strip buffers and flushes them to any [`EmbeddedDisplaySink`]
//! without requiring `wgpu`, `winit`, or `cosmic-text`.

pub mod compact_font;
pub mod font5x7;

#[cfg(test)]
mod tests;

#[cfg(feature = "scene")]
mod scene_raster {
    use alloc::vec;
    use alloc::vec::Vec;

    use ironside_core::geometry::Rect;
    use ironside_core::rich_text::TextSpan;
    use ironside_core::scene::{DrawCall, RenderScene};
    use ironside_core::style::Color;

    use super::{compact_font, font5x7};
    use crate::pixel::{DisplaySpec, TileRect, encode_rgba8_tile};
    use crate::sink::{DisplaySinkError, EmbeddedDisplaySink, split_dirty_rect_to_tiles};

    /// Standalone pure-Rust embedded rasterizer converting a [`RenderScene`] into target-format tiles.
    #[derive(Debug, Clone)]
    pub struct EmbeddedSceneRasterizer {
        spec: DisplaySpec,
        clear_color: Color,
        rgba_buf: Vec<u8>,
        tile_buf: Vec<u8>,
    }

    impl EmbeddedSceneRasterizer {
        pub fn new(spec: DisplaySpec) -> Self {
            let len = (spec.width as usize) * (spec.height as usize) * 4;
            Self {
                spec,
                clear_color: Color::rgb(0, 0, 0),
                rgba_buf: vec![0u8; len],
                tile_buf: vec![0u8; (spec.max_tile_bytes as usize).max(64)],
            }
        }

        pub fn with_clear_color(mut self, color: Color) -> Self {
            self.clear_color = color;
            self
        }

        pub fn display_spec(&self) -> DisplaySpec {
            self.spec
        }

        pub fn rgba_buffer(&self) -> &[u8] {
            &self.rgba_buf
        }

        /// Rasterizes `scene` into the internal RGBA8 surface and flushes all strip tiles to `sink`.
        pub fn render_to_sink<S: EmbeddedDisplaySink>(
            &mut self,
            scene: &RenderScene,
            sink: &mut S,
        ) -> Result<usize, DisplaySinkError> {
            self.rasterize_scene(scene);
            let tiles = split_dirty_rect_to_tiles(self.spec.full_rect(), self.spec);
            for tile in &tiles {
                let needed = self
                    .spec
                    .pixel_format
                    .tile_byte_len(tile.width, tile.height);
                if self.tile_buf.len() < needed {
                    self.tile_buf.resize(needed, 0);
                }
                let written = encode_rgba8_tile(
                    &self.rgba_buf,
                    self.spec.width,
                    self.spec.height,
                    *tile,
                    self.spec.pixel_format,
                    &mut self.tile_buf[..needed],
                )
                .ok_or(DisplaySinkError::OutOfBounds)?;
                sink.flush_tile(*tile, self.spec.pixel_format, &self.tile_buf[..written])?;
            }
            Ok(tiles.len())
        }

        /// Rasterizes `scene` directly into `self.rgba_buf`.
        pub fn rasterize_scene(&mut self, scene: &RenderScene) {
            for px in self.rgba_buf.chunks_exact_mut(4) {
                px[0] = self.clear_color.r;
                px[1] = self.clear_color.g;
                px[2] = self.clear_color.b;
                px[3] = 255;
            }

            let full = TileRect::new(0, 0, self.spec.width, self.spec.height);
            let mut clips: Vec<TileRect> = Vec::new();

            for (idx, call) in scene.draw_calls.iter().enumerate() {
                let active_clip = clips.last().copied().unwrap_or(full);
                let opacity = scene.opacity_for(idx);
                match call {
                    DrawCall::PushClip(clip) => {
                        let next = intersect_rect(active_clip, rect_to_tile(clip.rect, self.spec));
                        clips.push(next);
                    }
                    DrawCall::PopClip => {
                        clips.pop();
                    }
                    DrawCall::Rectangle {
                        rect,
                        color,
                        border,
                        ..
                    } => {
                        let c = apply_opacity(*color, opacity);
                        self.fill_rect(*rect, c, active_clip);
                        if let Some(b) = border
                            && b.width > 0.0
                        {
                            let bc = apply_opacity(b.color, opacity);
                            self.stroke_rect(
                                *rect,
                                b.width.ceil().max(1.0) as i32,
                                bc,
                                active_clip,
                            );
                        }
                    }
                    DrawCall::GradientRect { rect, gradient, .. } => {
                        let c = apply_opacity(gradient.start, opacity);
                        self.fill_rect(*rect, c, active_clip);
                    }
                    DrawCall::Text {
                        position,
                        text,
                        color,
                        font_size,
                    } => {
                        let scale = ((*font_size / 8.0).round() as i32).clamp(1, 4);
                        let c = apply_opacity(*color, opacity);
                        self.draw_text(
                            position.x.round() as i32,
                            position.y.round() as i32,
                            text,
                            scale,
                            c,
                            active_clip,
                        );
                    }
                    DrawCall::RichText {
                        position,
                        spans,
                        default_color,
                        font_size,
                    } => {
                        self.draw_rich_text(
                            position.x.round() as i32,
                            position.y.round() as i32,
                            spans,
                            *default_color,
                            *font_size,
                            opacity,
                            active_clip,
                        );
                    }
                    _ => {}
                }
            }
        }

        fn blend_pixel(&mut self, x: i32, y: i32, color: Color, clip: TileRect) {
            if x < clip.x as i32
                || y < clip.y as i32
                || x >= (clip.x as i32 + clip.width as i32)
                || y >= (clip.y as i32 + clip.height as i32)
                || color.a == 0
            {
                return;
            }
            let off = ((y as usize) * (self.spec.width as usize) + (x as usize)) * 4;
            if color.a == 255 {
                self.rgba_buf[off] = color.r;
                self.rgba_buf[off + 1] = color.g;
                self.rgba_buf[off + 2] = color.b;
                self.rgba_buf[off + 3] = 255;
                return;
            }
            let a = color.a as u16;
            let inv = 255 - a;
            self.rgba_buf[off] =
                ((color.r as u16 * a + self.rgba_buf[off] as u16 * inv) / 255) as u8;
            self.rgba_buf[off + 1] =
                ((color.g as u16 * a + self.rgba_buf[off + 1] as u16 * inv) / 255) as u8;
            self.rgba_buf[off + 2] =
                ((color.b as u16 * a + self.rgba_buf[off + 2] as u16 * inv) / 255) as u8;
            self.rgba_buf[off + 3] = 255;
        }

        fn fill_rect(&mut self, rect: Rect<f32>, color: Color, clip: TileRect) {
            let x0 = (rect.x.floor() as i32).max(clip.x as i32);
            let y0 = (rect.y.floor() as i32).max(clip.y as i32);
            let x1 = ((rect.x + rect.width).ceil() as i32).min(clip.x as i32 + clip.width as i32);
            let y1 = ((rect.y + rect.height).ceil() as i32).min(clip.y as i32 + clip.height as i32);
            for y in y0..y1 {
                for x in x0..x1 {
                    self.blend_pixel(x, y, color, clip);
                }
            }
        }

        fn stroke_rect(&mut self, rect: Rect<f32>, thickness: i32, color: Color, clip: TileRect) {
            let x0 = rect.x.floor() as i32;
            let y0 = rect.y.floor() as i32;
            let x1 = (rect.x + rect.width).ceil() as i32;
            let y1 = (rect.y + rect.height).ceil() as i32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let on_edge = x < x0 + thickness
                        || x >= x1 - thickness
                        || y < y0 + thickness
                        || y >= y1 - thickness;
                    if on_edge {
                        self.blend_pixel(x, y, color, clip);
                    }
                }
            }
        }

        fn draw_text(
            &mut self,
            start_x: i32,
            start_y: i32,
            text: &str,
            scale: i32,
            color: Color,
            clip: TileRect,
        ) {
            let mut cursor_x = start_x;
            let mut cursor_y = start_y;
            for ch in text.chars() {
                if ch == '\n' {
                    cursor_x = start_x;
                    cursor_y += 8 * scale;
                    continue;
                }
                if let Some(glyph) = compact_font::BUILTIN_COMPACT_ATLAS.lookup(ch) {
                    compact_font::BUILTIN_COMPACT_ATLAS.rasterize_glyph(
                        glyph,
                        cursor_x,
                        cursor_y,
                        scale,
                        |px, py| self.blend_pixel(px, py, color, clip),
                    );
                    cursor_x += (glyph.advance_x as i32) * scale;
                    continue;
                }
                let glyph = font5x7::glyph_5x7(ch);
                for (col_idx, &bits) in glyph.iter().enumerate() {
                    for row_idx in 0..7 {
                        if ((bits >> row_idx) & 1) != 0 {
                            for sy in 0..scale {
                                for sx in 0..scale {
                                    self.blend_pixel(
                                        cursor_x + (col_idx as i32) * scale + sx,
                                        cursor_y + row_idx * scale + sy,
                                        color,
                                        clip,
                                    );
                                }
                            }
                        }
                    }
                }
                cursor_x += 6 * scale;
            }
        }

        #[allow(clippy::too_many_arguments)]
        fn draw_rich_text(
            &mut self,
            start_x: i32,
            start_y: i32,
            spans: &[TextSpan],
            default_color: Color,
            default_font_size: f32,
            opacity: f32,
            clip: TileRect,
        ) {
            let mut cursor_x = start_x;
            let mut cursor_y = start_y;
            let base_scale = ((default_font_size / 8.0).round() as i32).clamp(1, 4);

            for span in spans {
                let fs = span
                    .style
                    .font_size
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(default_font_size);
                let scale = ((fs / 8.0).round() as i32).clamp(1, 4);
                let fg = apply_opacity(span.style.color.unwrap_or(default_color), opacity);
                let bg = span
                    .style
                    .background_color
                    .map(|c| apply_opacity(c, opacity))
                    .filter(|c| c.a > 0);
                let step_x = 6 * scale;
                let line_h = 8 * scale.max(base_scale);

                for ch in span.text.chars() {
                    if ch == '\n' {
                        cursor_x = start_x;
                        cursor_y += line_h;
                        continue;
                    }
                    if let Some(bg_color) = bg {
                        self.fill_rect(
                            Rect::new(
                                cursor_x as f32,
                                cursor_y as f32,
                                step_x as f32,
                                (8 * scale) as f32,
                            ),
                            bg_color,
                            clip,
                        );
                    }
                    let glyph = font5x7::glyph_5x7(ch);
                    for (col_idx, &bits) in glyph.iter().enumerate() {
                        for row_idx in 0..7 {
                            if ((bits >> row_idx) & 1) != 0 {
                                for sy in 0..scale {
                                    for sx in 0..scale {
                                        self.blend_pixel(
                                            cursor_x + (col_idx as i32) * scale + sx,
                                            cursor_y + row_idx * scale + sy,
                                            fg,
                                            clip,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    if span.style.underline {
                        self.fill_rect(
                            Rect::new(
                                cursor_x as f32,
                                (cursor_y + 7 * scale) as f32,
                                step_x as f32,
                                scale as f32,
                            ),
                            fg,
                            clip,
                        );
                    }
                    if span.style.strikethrough {
                        self.fill_rect(
                            Rect::new(
                                cursor_x as f32,
                                (cursor_y + 3 * scale) as f32,
                                step_x as f32,
                                scale as f32,
                            ),
                            fg,
                            clip,
                        );
                    }
                    cursor_x += step_x;
                }
            }
        }
    }

    fn apply_opacity(color: Color, opacity: f32) -> Color {
        let a = ((color.a as f32) * opacity.clamp(0.0, 1.0)).round() as u8;
        Color::rgba(color.r, color.g, color.b, a)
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
}

#[cfg(feature = "scene")]
pub use scene_raster::EmbeddedSceneRasterizer;
