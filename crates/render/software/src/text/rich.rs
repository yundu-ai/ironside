//! Multi-style rich text CPU rasterization (`DrawCall::RichText`) with span backgrounds,
//! underline/strikethrough decorations, cross-span wrapping, and arbitrary 2D affine transforms.

use cosmic_text::{Attrs, Buffer, Family, Metrics, Shaping, Style as FontStyle, Weight, Wrap};
use ironside_core::geometry::Rect;
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::SceneTextStyle;
use ironside_core::style::{Color, CornerRadii, TextModifiers};
use ironside_core::text::DEFAULT_LINE_HEIGHT_RATIO;
use tiny_skia::{FillRule, Mask, Paint, Pixmap, Transform as SkTransform};

use crate::clip_layer::{build_rounded_rect_path, fill_solid_rect, to_skia_color};

use super::blit::is_pure_scale_translate;
use super::{SoftwareTextEngine, map_align, map_family, map_weight};

struct SpanSegment {
    span_idx: usize,
    x0: f32,
    x1: f32,
    phys_font_size: f32,
}

impl SoftwareTextEngine {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_rich_text(
        &mut self,
        pixmap: &mut Pixmap,
        spans: &[TextSpan],
        bounds: Rect<f32>,
        default_color: Color,
        default_font_size: f32,
        text_style: Option<&SceneTextStyle>,
        base_modifiers: TextModifiers,
        opacity: f32,
        scale: f32,
        transform: SkTransform,
        mask: Option<&Mask>,
    ) {
        if spans.is_empty()
            || opacity <= 0.0
            || !bounds.x.is_finite()
            || !bounds.y.is_finite()
            || !spans.iter().any(|s| !s.text.is_empty())
        {
            return;
        }

        let base_size = if default_font_size.is_finite() && default_font_size > 0.0 {
            default_font_size
        } else {
            14.0
        };
        let lh_ratio = text_style
            .and_then(|s| s.line_height)
            .filter(|v| v.is_finite() && *v > 0.5)
            .unwrap_or(DEFAULT_LINE_HEIGHT_RATIO);
        let logical_lh = (base_size * lh_ratio).ceil();
        let letter_spacing = text_style
            .and_then(|s| s.letter_spacing)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);

        let base_family = text_style
            .and_then(|s| s.font_family.as_deref())
            .map(map_family)
            .unwrap_or(Family::SansSerif);
        let base_weight = if let Some(w) = text_style.and_then(|s| s.font_weight) {
            map_weight(w)
        } else if base_modifiers.bold {
            Weight::BOLD
        } else if base_modifiers.dim {
            Weight::LIGHT
        } else {
            Weight::NORMAL
        };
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
            default_attrs = default_attrs.letter_spacing(letter_spacing / base_size.max(1.0));
        }

        let phys_size = (base_size * scale).max(1.0);
        let phys_lh = (logical_lh * scale).max(1.0);
        let max_w = (bounds.width > 0.0).then_some(bounds.width * scale);
        let cosmic_align = text_style.and_then(|s| s.text_align).and_then(map_align);

        let rich_spans: Vec<(&str, Attrs<'_>)> = spans
            .iter()
            .enumerate()
            .filter(|(_, span)| !span.text.is_empty())
            .map(|(span_idx, span)| {
                let span_size = span
                    .style
                    .font_size
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(base_size);
                let span_phys_size = (span_size * scale).max(1.0);
                let span_phys_lh = ((span_size * lh_ratio).ceil() * scale).max(1.0);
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
                if (span_phys_size - phys_size).abs() > 1e-3
                    || (span_phys_lh - phys_lh).abs() > 1e-3
                {
                    attrs = attrs.metrics(Metrics::new(span_phys_size, span_phys_lh));
                }
                if letter_spacing != 0.0 {
                    attrs = attrs.letter_spacing(letter_spacing / span_size.max(1.0));
                }
                (span.text.as_str(), attrs)
            })
            .collect();

        let mut buf = Buffer::new(&mut self.font_system, Metrics::new(phys_size, phys_lh));
        buf.set_wrap(
            &mut self.font_system,
            if max_w.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            },
        );
        buf.set_size(&mut self.font_system, max_w, None);
        buf.set_rich_text(
            &mut self.font_system,
            rich_spans,
            &default_attrs,
            Shaping::Advanced,
            cosmic_align,
        );
        buf.shape_until_scroll(&mut self.font_system, false);

        let pure_translate = is_pure_scale_translate(transform, scale);
        let mut origin = tiny_skia::Point::from_xy(bounds.x, bounds.y);
        transform.map_point(&mut origin);
        let (ox, oy) = (origin.x, origin.y);
        let inv_scale = 1.0 / scale.max(1e-4);

        // Pass 1: Collect contiguous span segments per line and paint span backgrounds beneath glyphs.
        let mut line_segments: Vec<(f32, Vec<SpanSegment>)> = Vec::new();
        for run in buf.layout_runs() {
            let mut segments: Vec<SpanSegment> = Vec::new();
            for glyph in run.glyphs.iter() {
                let span_idx = glyph.metadata;
                if span_idx >= spans.len() {
                    continue;
                }
                let gx0 = glyph.x;
                let gx1 = glyph.x + glyph.w.max(0.0);
                if let Some(last) = segments.last_mut()
                    && last.span_idx == span_idx
                    && gx0 <= last.x1 + 1.5 * scale
                {
                    last.x0 = last.x0.min(gx0);
                    last.x1 = last.x1.max(gx1);
                    last.phys_font_size = last.phys_font_size.max(glyph.font_size);
                } else {
                    segments.push(SpanSegment {
                        span_idx,
                        x0: gx0,
                        x1: gx1,
                        phys_font_size: glyph.font_size,
                    });
                }
            }
            for seg in &segments {
                let seg_w = seg.x1 - seg.x0;
                if seg_w <= 0.0 {
                    continue;
                }
                if let Some(bg) = spans[seg.span_idx].style.background_color
                    && bg.a > 0
                {
                    let bg_rect = Rect::new(
                        bounds.x + seg.x0 * inv_scale,
                        bounds.y + run.line_top * inv_scale,
                        seg_w * inv_scale,
                        (run.line_height * inv_scale).max(1.0),
                    );
                    if let Some(path) = build_rounded_rect_path(bg_rect, CornerRadii::uniform(2.0))
                    {
                        let mut paint = Paint::default();
                        paint.set_color(to_skia_color(bg, opacity));
                        paint.anti_alias = true;
                        pixmap.fill_path(&path, &paint, FillRule::Winding, transform, mask);
                    }
                }
            }
            line_segments.push((run.line_y, segments));
        }

        // Pass 2: Rasterize glyphs in exact per-span foreground color.
        let mut drew_any = false;
        for run in buf.layout_runs() {
            let baseline_y = oy + run.line_y;
            for glyph in run.glyphs.iter() {
                let Some(span) = spans.get(glyph.metadata) else {
                    continue;
                };
                let fg = span.style.color.unwrap_or(default_color);
                if fg.a == 0 {
                    continue;
                }
                let eff_op = if base_modifiers.dim || span.style.dim {
                    opacity * 0.65
                } else {
                    opacity
                };
                let alpha_scale = (f32::from(fg.a) / 255.0) * eff_op.clamp(0.0, 1.0);
                if self.blit_layout_glyph(
                    pixmap,
                    glyph,
                    run.line_y,
                    bounds,
                    ox,
                    baseline_y,
                    fg,
                    alpha_scale,
                    scale,
                    pure_translate,
                    transform,
                    mask,
                ) {
                    drew_any = true;
                }
            }
        }

        // Pass 3: Paint per-span underline and strikethrough bars above glyphs.
        for (line_y, segments) in line_segments {
            for seg in segments {
                let seg_w = seg.x1 - seg.x0;
                if seg_w <= 0.0 {
                    continue;
                }
                let span = &spans[seg.span_idx];
                let fg = span.style.color.unwrap_or(default_color);
                if fg.a == 0 {
                    continue;
                }
                let eff_op = if base_modifiers.dim || span.style.dim {
                    opacity * 0.65
                } else {
                    opacity
                };
                let span_phys_fs = if seg.phys_font_size.is_finite() && seg.phys_font_size > 0.0 {
                    seg.phys_font_size
                } else {
                    phys_size
                };
                let span_logical_fs = span_phys_fs * inv_scale;
                let bar_h = 1.0_f32.max(span_logical_fs * 0.07);
                let deco_color = to_skia_color(fg, eff_op);

                if base_modifiers.underline || span.style.underline {
                    let bar = Rect::new(
                        bounds.x + seg.x0 * inv_scale,
                        bounds.y + (line_y + span_phys_fs * 0.12) * inv_scale,
                        seg_w * inv_scale,
                        bar_h,
                    );
                    fill_solid_rect(pixmap, bar, deco_color, transform, mask);
                }
                if base_modifiers.strikethrough || span.style.strikethrough {
                    let bar = Rect::new(
                        bounds.x + seg.x0 * inv_scale,
                        bounds.y + (line_y - span_phys_fs * 0.32) * inv_scale,
                        seg_w * inv_scale,
                        bar_h,
                    );
                    fill_solid_rect(pixmap, bar, deco_color, transform, mask);
                }
            }
        }

        if !drew_any {
            self.draw_rich_fallback(
                pixmap,
                spans,
                bounds,
                default_color,
                base_size,
                logical_lh,
                opacity,
                transform,
                mask,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_rich_fallback(
        &self,
        pixmap: &mut Pixmap,
        spans: &[TextSpan],
        bounds: Rect<f32>,
        default_color: Color,
        base_size: f32,
        logical_lh: f32,
        opacity: f32,
        transform: SkTransform,
        mask: Option<&Mask>,
    ) {
        let mut cursor_x = bounds.x;
        let mut cursor_y = bounds.y;
        for span in spans {
            let fs = span
                .style
                .font_size
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(base_size);
            let step = (fs * 0.55).max(3.0);
            let fg = span.style.color.unwrap_or(default_color);
            for ch in span.text.chars() {
                if ch == '\n' {
                    cursor_x = bounds.x;
                    cursor_y += logical_lh;
                    continue;
                }
                if let Some(bg) = span.style.background_color
                    && bg.a > 0
                {
                    let bg_r = Rect::new(cursor_x, cursor_y, step, logical_lh);
                    fill_solid_rect(pixmap, bg_r, to_skia_color(bg, opacity), transform, mask);
                }
                if !ch.is_whitespace() && fg.a > 0 {
                    let g = Rect::new(cursor_x, cursor_y + fs * 0.15, step * 0.7, fs * 0.7);
                    fill_solid_rect(pixmap, g, to_skia_color(fg, opacity), transform, mask);
                }
                cursor_x += step;
            }
        }
    }
}
