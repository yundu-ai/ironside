//! Text and inline multi-span rich-text PDF content stream encoding.

use std::fmt::Write as _;

use ironside_core::geometry::{Point, Rect};
use ironside_core::rich_text::TextSpan;
use ironside_core::style::{Color, CornerRadii, TextModifiers};

use super::font::{approx_text_advance, write_text_decorations, write_text_draw};
use super::geometry::{write_fill_rgb, write_stroke_rgb};
use super::ops::PageEncoder;

impl PageEncoder<'_> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_text(
        &mut self,
        position: Point<f32>,
        text: &str,
        color: Color,
        font_size: f32,
        is_mono: bool,
        modifiers: TextModifiers,
        opacity: f32,
    ) {
        let size = font_size.max(1.0);
        let alpha = (f32::from(color.a) / 255.0) * opacity;
        let gs = self.register_gs(alpha, alpha);
        if let Some(name) = &gs {
            let _ = writeln!(self.out, "q {name} gs");
        }
        write_fill_rgb(&mut self.out, color);
        let baseline_y = self.page_h - position.y - size * 0.85;
        write_text_draw(
            &mut self.out,
            text,
            position.x,
            baseline_y,
            size,
            is_mono,
            &mut self.resources.used_cjk,
        );
        let underline = modifiers.underline;
        let strike = modifiers.strikethrough;
        if underline || strike {
            write_stroke_rgb(&mut self.out, color);
            write_text_decorations(
                &mut self.out,
                text,
                position.x,
                baseline_y,
                size,
                underline,
                strike,
            );
        }
        if gs.is_some() {
            let _ = writeln!(self.out, "Q");
        }
    }

    pub(super) fn encode_rich_text(
        &mut self,
        position: Point<f32>,
        spans: &[TextSpan],
        default_color: Color,
        font_size: f32,
        opacity: f32,
    ) {
        let mut x = position.x;
        for span in spans {
            if span.text.is_empty() {
                continue;
            }
            let sz = span.style.font_size.unwrap_or(font_size).max(1.0);
            let adv = approx_text_advance(&span.text, sz);
            if let Some(bg) = span.style.background_color {
                self.encode_rect(
                    Rect::new(x, position.y, adv, sz * 1.2),
                    bg,
                    CornerRadii::uniform(2.0),
                    None,
                    opacity,
                );
            }
            let c = span.style.color.unwrap_or(default_color);
            if c.a > 0 {
                self.encode_text(
                    Point::new(x, position.y),
                    &span.text,
                    c,
                    sz,
                    span.style.monospace,
                    span.style.modifiers(),
                    opacity,
                );
            }
            x += adv;
        }
    }
}
