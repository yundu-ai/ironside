//! Multi-style rich text paragraph shaping and quad emission (`DrawCall::RichText`) for GPU.

use cosmic_text::{
    Align, Attrs, Buffer, Family, Metrics, Shaping, Style as FontStyle, SubpixelBin, Weight, Wrap,
};
use ironside_core::geometry::{Point, Rect};
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::SceneTextStyle;
use ironside_core::style::{Color, TextModifiers};
use ironside_core::text::TextAlign;

use crate::renderer::color::color_to_f32_with_opacity;

use super::rich_cache::{
    CachedRichGlyph, CachedRichParagraph, CachedRichSegment, RichShapingLookup,
};
use super::shaping_cache::{
    align_code, resolve_cosmic_weight, resolve_font_family_chain, sanitize_font_size,
};
use super::{
    GlyphInstance, LINE_HEIGHT_RATIO, PreparedColoredRect, PreparedText, TextAffine,
    TextPipelineState, quantize_horizontal_subpixel_quarter, quarter_bin_to_cosmic,
};

fn map_text_align(align: TextAlign) -> Option<Align> {
    match align {
        TextAlign::Left => Some(Align::Left),
        TextAlign::Center => Some(Align::Center),
        TextAlign::Right => Some(Align::Right),
        TextAlign::Justify => Some(Align::Justified),
    }
}

impl TextPipelineState {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_rich_text(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        position: Point<f32>,
        spans: &[TextSpan],
        default_color: Color,
        default_font_size: f32,
        base_modifiers: TextModifiers,
        text_style: Option<&SceneTextStyle>,
        opacity: f32,
        scale: f32,
        viewport: [f32; 2],
        max_width: Option<f32>,
        affine: TextAffine,
    ) -> PreparedText {
        let mut out = PreparedText::default();
        if spans.is_empty()
            || opacity <= 0.0
            || !position.x.is_finite()
            || !position.y.is_finite()
            || !spans.iter().any(|s| !s.text.is_empty())
        {
            return out;
        }

        self.sync_registry();
        let base_fs = sanitize_font_size(Some(default_font_size));
        if self.font_system.db().is_empty() {
            self.prepare_fallback_rich_bitmap(
                device,
                queue,
                position,
                spans,
                default_color,
                base_fs,
                base_modifiers,
                opacity,
                scale,
                viewport,
                affine,
                &mut out,
            );
            return out;
        }

        let lh_ratio = text_style
            .and_then(|s| s.line_height)
            .filter(|v| v.is_finite() && *v > 0.5)
            .unwrap_or(LINE_HEIGHT_RATIO);
        let default_lh = (base_fs * lh_ratio).ceil();
        let letter_spacing = text_style
            .and_then(|s| s.letter_spacing)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
        let logical_wrap = if text_style.is_some_and(|s| s.no_wrap) {
            None
        } else {
            max_width
                .or_else(|| text_style.and_then(|s| s.box_width))
                .filter(|w| w.is_finite() && *w > 0.0)
                .map(|w| w.max(1.0))
        };
        let text_align = text_style
            .and_then(|s| s.text_align)
            .unwrap_or(TextAlign::Left);
        let cosmic_align = text_style
            .and_then(|s| s.text_align)
            .and_then(map_text_align);
        let base_weight =
            resolve_cosmic_weight(text_style.and_then(|s| s.font_weight), base_modifiers);

        let lookup = RichShapingLookup::new(
            spans,
            base_fs,
            lh_ratio,
            letter_spacing,
            logical_wrap,
            align_code(text_align),
            text_style.and_then(|s| s.font_family.as_deref()),
            base_weight.0,
            base_modifiers,
            scale,
            self.font_generation,
        );

        let cached = if let Some(hit) = self.rich_shaping_cache.get(&lookup) {
            hit
        } else {
            let shaped = std::sync::Arc::new(self.shape_rich_paragraph(
                spans,
                base_fs,
                default_lh,
                lh_ratio,
                letter_spacing,
                logical_wrap,
                cosmic_align,
                text_style.and_then(|s| s.font_family.as_deref()),
                base_weight,
                base_modifiers,
                scale,
            ));
            self.rich_shaping_cache
                .insert(&lookup, std::sync::Arc::clone(&shaped));
            shaped
        };

        let origin_x_f = position.x * scale;
        let origin_y_f = position.y * scale;
        let origin_y = origin_y_f.round() as i32;

        for glyph in &cached.glyphs {
            let Some(span) = spans.get(glyph.span_idx) else {
                continue;
            };
            let fg = span.style.color.unwrap_or(default_color);
            if fg.a == 0 {
                continue;
            }
            let is_dim = base_modifiers.dim || span.style.dim;
            let rgba = color_to_f32_with_opacity(
                fg,
                opacity * if is_dim { 0.65 } else { 1.0 },
                self.is_srgb,
            );
            let (whole_x, sub_bin) =
                quantize_horizontal_subpixel_quarter(origin_x_f + glyph.rel_x_px, scale);
            let mut key = glyph.cache_key;
            key.x_bin = quarter_bin_to_cosmic(sub_bin);
            if scale >= 2.0 {
                key.y_bin = SubpixelBin::Zero;
            }
            let Some(region) = self.atlas.get_or_upload_glyph(
                device,
                queue,
                &mut self.font_system,
                &mut self.swash_cache,
                key,
            ) else {
                continue;
            };
            let gx = (whole_x + region.left) as f32;
            let gy = (origin_y + glyph.rel_y_px - region.top) as f32;
            out.glyphs.push((
                region.page,
                GlyphInstance {
                    rect: [gx, gy, region.width as f32, region.height as f32],
                    uv: region.uv,
                    color: rgba,
                    params: [viewport[0], viewport[1], affine.tx_ty[0], affine.tx_ty[1]],
                    affine: affine.abcd,
                },
            ));
        }

        for seg in &cached.segments {
            let seg_w = seg.rel_x1_px - seg.rel_x0_px;
            if seg_w <= 0.0 {
                continue;
            }
            let Some(span) = spans.get(seg.span_idx) else {
                continue;
            };
            let seg_x0 = origin_x_f + seg.rel_x0_px;
            let line_top_px = origin_y_f + seg.line_top_rel_px;
            let baseline_y = (origin_y + seg.line_y_px) as f32;
            if let Some(bg) = span.style.background_color
                && bg.a > 0
            {
                out.backgrounds.push(PreparedColoredRect {
                    rect: Rect::new(seg_x0, line_top_px, seg_w, seg.line_h_px),
                    color: color_to_f32_with_opacity(bg, opacity, self.is_srgb),
                    corner_radius: 2.0 * scale,
                });
            }
            let fg = span.style.color.unwrap_or(default_color);
            if fg.a == 0 {
                continue;
            }
            let is_dim = base_modifiers.dim || span.style.dim;
            let deco_rgba = color_to_f32_with_opacity(
                fg,
                opacity * if is_dim { 0.65 } else { 1.0 },
                self.is_srgb,
            );
            let fs = if seg.font_size.is_finite() && seg.font_size > 0.0 {
                seg.font_size
            } else {
                base_fs
            };
            let bar_h = (fs * 0.08 * scale).max(1.0);
            if base_modifiers.underline || span.style.underline {
                out.decorations.push(PreparedColoredRect {
                    rect: Rect::new(seg_x0, baseline_y + fs * 0.12 * scale, seg_w, bar_h),
                    color: deco_rgba,
                    corner_radius: 0.0,
                });
            }
            if base_modifiers.strikethrough || span.style.strikethrough {
                out.decorations.push(PreparedColoredRect {
                    rect: Rect::new(seg_x0, baseline_y - fs * 0.30 * scale, seg_w, bar_h),
                    color: deco_rgba,
                    corner_radius: 0.0,
                });
            }
        }

        out
    }

    #[allow(clippy::too_many_arguments)]
    fn shape_rich_paragraph(
        &mut self,
        spans: &[TextSpan],
        base_fs: f32,
        default_lh: f32,
        lh_ratio: f32,
        letter_spacing: f32,
        logical_wrap: Option<f32>,
        cosmic_align: Option<Align>,
        font_family: Option<&str>,
        base_weight: Weight,
        base_modifiers: TextModifiers,
        scale: f32,
    ) -> CachedRichParagraph {
        let base_family = resolve_font_family_chain(self.font_system.db(), font_family);
        let base_style = if base_modifiers.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        let mut default_attrs = Attrs::new()
            .family(base_family)
            .weight(base_weight)
            .style(base_style);
        if letter_spacing != 0.0 {
            default_attrs = default_attrs.letter_spacing(letter_spacing / base_fs.max(1.0));
        }

        let rich_spans: Vec<(&str, Attrs<'_>)> = spans
            .iter()
            .enumerate()
            .filter(|(_, span)| !span.text.is_empty())
            .map(|(span_idx, span)| {
                let span_fs = span
                    .style
                    .font_size
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(base_fs);
                let span_lh = (span_fs * lh_ratio).ceil();
                let family = if span.style.monospace {
                    Family::Monospace
                } else {
                    base_family
                };
                let weight = if span.style.bold {
                    Weight::BOLD
                } else if span.style.dim && !base_modifiers.bold {
                    Weight::LIGHT
                } else {
                    base_weight
                };
                let style = if span.style.italic || base_modifiers.italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Normal
                };
                let mut attrs = Attrs::new()
                    .family(family)
                    .weight(weight)
                    .style(style)
                    .metadata(span_idx);
                if (span_fs - base_fs).abs() > 1e-3 || (span_lh - default_lh).abs() > 1e-3 {
                    attrs = attrs.metrics(Metrics::new(span_fs, span_lh));
                }
                if letter_spacing != 0.0 {
                    attrs = attrs.letter_spacing(letter_spacing / span_fs.max(1.0));
                }
                (span.text.as_str(), attrs)
            })
            .collect();

        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(base_fs, default_lh));
        buffer.set_wrap(
            &mut self.font_system,
            if logical_wrap.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            },
        );
        buffer.set_size(&mut self.font_system, logical_wrap, None);
        buffer.set_rich_text(
            &mut self.font_system,
            rich_spans,
            &default_attrs,
            Shaping::Advanced,
            cosmic_align,
        );
        buffer.shape_until_scroll(&mut self.font_system, false);

        let mut glyphs = Vec::new();
        let mut segments: Vec<CachedRichSegment> = Vec::new();

        for run in buffer.layout_runs() {
            let line_top_rel_px = run.line_top * scale;
            let line_h_px = (run.line_height * scale).max(1.0);
            let line_y_px = (run.line_y * scale).round() as i32;
            let seg_start = segments.len();

            for glyph in run.glyphs.iter() {
                let span_idx = glyph.metadata;
                if span_idx >= spans.len() {
                    continue;
                }
                let gx0 = glyph.x * scale;
                let gx1 = (glyph.x + glyph.w.max(0.0)) * scale;
                if let Some(last) = segments[seg_start..].last_mut()
                    && last.span_idx == span_idx
                    && gx0 <= last.rel_x1_px + 1.5 * scale
                {
                    last.rel_x0_px = last.rel_x0_px.min(gx0);
                    last.rel_x1_px = last.rel_x1_px.max(gx1);
                    last.font_size = last.font_size.max(glyph.font_size);
                } else {
                    segments.push(CachedRichSegment {
                        span_idx,
                        rel_x0_px: gx0,
                        rel_x1_px: gx1,
                        line_top_rel_px,
                        line_h_px,
                        line_y_px,
                        font_size: glyph.font_size,
                    });
                }

                let physical = glyph.physical((0.0, 0.0), scale);
                let x_offset = glyph.font_size * glyph.x_offset;
                let rel_x_px = (glyph.x + x_offset) * scale;
                glyphs.push(CachedRichGlyph {
                    span_idx,
                    cache_key: physical.cache_key,
                    rel_x_px,
                    rel_y_px: line_y_px + physical.y,
                });
            }
        }

        CachedRichParagraph { glyphs, segments }
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_fallback_rich_bitmap(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        position: Point<f32>,
        spans: &[TextSpan],
        default_color: Color,
        base_fs: f32,
        base_modifiers: TextModifiers,
        opacity: f32,
        scale: f32,
        viewport: [f32; 2],
        affine: TextAffine,
        out: &mut PreparedText,
    ) {
        let mut cursor_x = position.x * scale;
        let mut cursor_y = position.y * scale;
        let base_line_h = (base_fs * LINE_HEIGHT_RATIO * scale).max(2.0);
        for span in spans {
            let fs = span
                .style
                .font_size
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(base_fs);
            let cell_w = (fs * 0.6 * scale).max(2.0);
            let cell_h = (fs * scale).max(2.0);
            let fg = span.style.color.unwrap_or(default_color);
            let is_dim = base_modifiers.dim || span.style.dim;
            let rgba = color_to_f32_with_opacity(
                fg,
                opacity * if is_dim { 0.65 } else { 1.0 },
                self.is_srgb,
            );
            for (line_idx, seg) in span.text.split('\n').enumerate() {
                if line_idx > 0 {
                    cursor_x = position.x * scale;
                    cursor_y += base_line_h;
                }
                let seg_start_x = cursor_x;
                for ch in seg.chars() {
                    if !ch.is_whitespace()
                        && fg.a > 0
                        && let Some(region) = self.atlas.get_or_upload_fallback(device, queue, ch)
                    {
                        out.glyphs.push((
                            region.page,
                            GlyphInstance {
                                rect: [cursor_x, cursor_y, cell_w * 0.8, cell_h * 0.8],
                                uv: region.uv,
                                color: rgba,
                                params: [
                                    viewport[0],
                                    viewport[1],
                                    affine.tx_ty[0],
                                    affine.tx_ty[1],
                                ],
                                affine: affine.abcd,
                            },
                        ));
                    }
                    cursor_x += cell_w;
                }
                let seg_w = cursor_x - seg_start_x;
                if seg_w > 0.0
                    && let Some(bg) = span.style.background_color
                    && bg.a > 0
                {
                    out.backgrounds.push(PreparedColoredRect {
                        rect: Rect::new(seg_start_x, cursor_y, seg_w, cell_h),
                        color: color_to_f32_with_opacity(bg, opacity, self.is_srgb),
                        corner_radius: 2.0 * scale,
                    });
                }
            }
        }
    }
}
