//! End-to-end widget glyph hit-testing, drag selection, horizontal scrolling, and visual-X
//! vertical arrow movement tests for `TextInput`, `CodeEditor`, `SelectableText`, and
//! `MarkdownView` (ADR-0036).

mod rich_and_code;
mod text_input;

use std::sync::Arc;

use ironside_core::component::{
    Event, Key, KeyboardEvent, Modifiers, PointerButton, PointerEvent, PointerEventKind,
};
use ironside_core::text::{
    BaseDirection, GlyphClusterBox, GlyphRunBox, LineBox, ParagraphLayout, ParagraphSpec,
    TextDirection, TextLayoutEngine, WrapMode, base_direction, is_strong_ltr, is_strong_rtl,
    next_grapheme_boundary,
};
use ironside_core::types::WidgetId;
use ironside_engine::runtime::Runtime;

pub(crate) const MAX_LOGICAL_PX_ERROR: f32 = 1.0;

/// Deterministic proportional + CJK + ZWJ Emoji + BiDi [`TextLayoutEngine`] with stark advance
/// contrast (`'i'` = 4.5px, `'W'` = 18.0px, CJK/Emoji = 22.0px, Arabic/Hebrew = 11.0px RTL).
///
/// Any widget still relying on fixed `CHAR_ADVANCE_RATIO = 0.6` (`8.4px`) fails immediately by
/// tens of logical pixels against this engine.
pub(crate) struct ProportionalTestLayoutEngine;

impl ProportionalTestLayoutEngine {
    fn grapheme_advance(grapheme: &str, font_size: f32) -> f32 {
        let scale = font_size / 14.0;
        let first = match grapheme.chars().next() {
            Some(c) => c,
            None => return 0.0,
        };
        if grapheme.chars().any(|c| c == '\u{200D}' || c == '\u{FE0F}')
            || matches!(first as u32, 0x1F300..=0x1FAFF | 0x2E80..=0x9FFF)
        {
            return 22.0 * scale;
        }
        if is_strong_rtl(first) {
            return 11.0 * scale;
        }
        match first {
            'i' | 'l' | 'I' | '|' | '.' | ',' | '!' | ':' | ';' | '1' => 4.5 * scale,
            'W' | 'M' | 'Q' | '@' => 18.0 * scale,
            ' ' => 6.0 * scale,
            _ => 9.0 * scale,
        }
    }
}

#[derive(Clone, Copy)]
struct TestCluster {
    byte_start: usize,
    byte_end: usize,
    adv: f32,
    dir: TextDirection,
}

impl TextLayoutEngine for ProportionalTestLayoutEngine {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(0x5052_4F50_5445_5354)
    }

    fn layout_paragraph(&self, spec: &ParagraphSpec) -> Arc<ParagraphLayout> {
        let full_text = spec.plain_text();
        let fs = spec.font_size.max(1.0);
        let lh = (fs * spec.line_height_ratio).ceil();
        let para_dir = match spec.base_direction {
            BaseDirection::Auto => base_direction(&full_text),
            BaseDirection::Ltr => TextDirection::Ltr,
            BaseDirection::Rtl => TextDirection::Rtl,
        };

        let mut lines = Vec::new();
        let mut y = 0.0_f32;
        let mut line_start = 0usize;
        let raw_lines: Vec<&str> = full_text.split('\n').collect();
        let max_w = match spec.wrap {
            WrapMode::None => None,
            _ => spec.max_width.filter(|w| w.is_finite() && *w > 0.0),
        };

        for (hard_idx, raw_line) in raw_lines.iter().enumerate() {
            let line_end = line_start + raw_line.len();
            let has_nl = hard_idx + 1 < raw_lines.len();
            let next_hard_start = if has_nl { line_end + 1 } else { line_end };

            let mut segs: Vec<Vec<TestCluster>> = vec![Vec::new()];
            let mut seg_w = 0.0_f32;
            let mut pos = 0usize;
            let mut cur_dir = para_dir;
            while pos < raw_line.len() {
                let next = next_grapheme_boundary(raw_line, pos);
                let g = &raw_line[pos..next];
                let adv = Self::grapheme_advance(g, fs);
                let dir = g
                    .chars()
                    .find_map(|c| {
                        if is_strong_rtl(c) {
                            Some(TextDirection::Rtl)
                        } else if is_strong_ltr(c) || c.is_ascii_digit() {
                            Some(TextDirection::Ltr)
                        } else {
                            None
                        }
                    })
                    .unwrap_or(cur_dir);
                cur_dir = dir;
                if let Some(limit) = max_w
                    && !segs.last().unwrap().is_empty()
                    && seg_w + adv > limit
                {
                    segs.push(Vec::new());
                    seg_w = 0.0;
                }
                segs.last_mut().unwrap().push(TestCluster {
                    byte_start: line_start + pos,
                    byte_end: line_start + next,
                    adv,
                    dir,
                });
                seg_w += adv;
                pos = next;
            }

            let seg_count = segs.len();
            for (s_idx, seg) in segs.into_iter().enumerate() {
                if !lines.is_empty() && spec.line_gap > 0.0 {
                    y += spec.line_gap;
                }
                let is_last = s_idx + 1 == seg_count;
                let (b_start, b_end) = match (seg.first(), seg.last()) {
                    (Some(f), Some(l)) => (f.byte_start, l.byte_end),
                    _ => (line_start, line_end),
                };
                let next_byte = if is_last { next_hard_start } else { b_end };

                // Group consecutive clusters by direction and reverse RTL clusters visually.
                let mut dir_runs: Vec<(TextDirection, Vec<TestCluster>)> = Vec::new();
                for c in seg {
                    if let Some(last) = dir_runs.last_mut()
                        && last.0 == c.dir
                    {
                        last.1.push(c);
                    } else {
                        dir_runs.push((c.dir, vec![c]));
                    }
                }
                if para_dir == TextDirection::Rtl {
                    dir_runs.reverse();
                }

                let mut x = 0.0_f32;
                let mut runs = Vec::new();
                for (dir, mut cs) in dir_runs {
                    if dir == TextDirection::Rtl {
                        cs.reverse();
                    }
                    let rx0 = x;
                    let mut b_min = usize::MAX;
                    let mut b_max = 0usize;
                    let mut boxes = Vec::with_capacity(cs.len());
                    for c in cs {
                        let x0 = x;
                        let x1 = x + c.adv;
                        x = x1;
                        b_min = b_min.min(c.byte_start);
                        b_max = b_max.max(c.byte_end);
                        boxes.push(GlyphClusterBox {
                            byte_start: c.byte_start,
                            byte_end: c.byte_end,
                            x_start: x0,
                            x_end: x1,
                            direction: dir,
                        });
                    }
                    runs.push(GlyphRunBox {
                        span_index: 0,
                        byte_start: b_min,
                        byte_end: b_max,
                        direction: dir,
                        bidi_level: u8::from(dir == TextDirection::Rtl),
                        x_start: rx0,
                        x_end: x,
                        baseline_y: y + lh * 0.8,
                        font_size: fs,
                        ascent: fs * 0.8,
                        descent: fs * 0.2,
                        clusters: boxes,
                    });
                }

                lines.push(LineBox {
                    line_index: lines.len(),
                    byte_start: b_start,
                    byte_end: b_end,
                    next_line_byte_start: next_byte,
                    top: y,
                    bottom: y + lh,
                    baseline: y + lh * 0.8,
                    x_start: 0.0,
                    width: x,
                    direction: para_dir,
                    is_hard_break: is_last && has_nl,
                    runs,
                });
                y += lh;
            }
            line_start = next_hard_start;
        }

        Arc::new(ParagraphLayout::from_lines(full_text, para_dir, lh, lines))
    }
}

pub(crate) fn dispatch_click(rt: &mut Runtime, target: WidgetId, local: (f32, f32)) {
    let down = PointerEvent::down(target, local, PointerButton::Left).with_local_position(local);
    let mut up = down.clone();
    up.kind = PointerEventKind::Up;
    rt.dispatch_event(Event::Pointer(down)).unwrap();
    rt.dispatch_event(Event::Pointer(up)).unwrap();
    rt.update();
}

pub(crate) fn dispatch_drag(
    rt: &mut Runtime,
    target: WidgetId,
    start: (f32, f32),
    end: (f32, f32),
) {
    let down = PointerEvent::down(target, start, PointerButton::Left).with_local_position(start);
    let mut drag = PointerEvent::down(target, end, PointerButton::Left).with_local_position(end);
    drag.kind = PointerEventKind::Move;
    let mut up = drag.clone();
    up.kind = PointerEventKind::Up;
    rt.dispatch_event(Event::Pointer(down)).unwrap();
    rt.dispatch_event(Event::Pointer(drag)).unwrap();
    rt.dispatch_event(Event::Pointer(up)).unwrap();
    rt.update();
}

pub(crate) fn dispatch_key(rt: &mut Runtime, target: WidgetId, key: Key, modifiers: Modifiers) {
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: target,
        key,
        modifiers,
    }))
    .unwrap();
    rt.update();
}
