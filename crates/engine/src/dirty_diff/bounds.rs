use ironside_core::geometry::{Point, Rect, Transform};
use ironside_core::rich_text::{TextSpan, rich_text_plain};
use ironside_core::scene::{PathOp, SceneTextStyle};
use ironside_core::style::BoxShadow;

const MERGE_GAP: f32 = 4.0;

pub(super) fn merge_rects(raw: Vec<Rect<f32>>, vp: Rect<f32>) -> Vec<Rect<f32>> {
    let mut rects: Vec<Rect<f32>> = raw.into_iter().filter_map(|r| intersect(r, vp)).collect();
    let mut changed = true;
    while changed {
        changed = false;
        let mut i = 0;
        while i < rects.len() {
            let mut j = i + 1;
            while j < rects.len() {
                if overlaps(rects[i], rects[j], MERGE_GAP) {
                    let (a, b) = (rects[i], rects[j]);
                    let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
                    let x1 = (a.x + a.width).max(b.x + b.width);
                    let y1 = (a.y + a.height).max(b.y + b.height);
                    rects[i] = Rect::new(x0, y0, x1 - x0, y1 - y0);
                    rects.swap_remove(j);
                    changed = true;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
    }
    rects.sort_by(|a, b| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)));
    rects
}

pub(super) fn transform_aabb(r: Rect<f32>, tr: Option<Transform>) -> Option<Rect<f32>> {
    let ok = r.x.is_finite() && r.y.is_finite() && r.width.is_finite() && r.height.is_finite();
    if !ok || r.width <= 0.0 || r.height <= 0.0 {
        return None;
    }
    let Some(t) = tr else { return Some(r) };
    let (hw, hh) = (r.width * 0.5, r.height * 0.5);
    let (cx, cy) = (r.x + hw + t.e, r.y + hh + t.f);
    let (mut x0, mut y0, mut x1, mut y1) = (
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    );
    for (dx, dy) in [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)] {
        let (px, py) = (cx + t.a * dx + t.c * dy, cy + t.b * dx + t.d * dy);
        if !px.is_finite() || !py.is_finite() {
            return None;
        }
        (x0, y0, x1, y1) = (x0.min(px), y0.min(py), x1.max(px), y1.max(py));
    }
    Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
}

pub(super) fn shadow_aabb(r: Rect<f32>, s: BoxShadow, tr: Option<Transform>) -> Option<Rect<f32>> {
    if s.color.a == 0 || transform_aabb(r, None).is_none() {
        return None;
    }
    let (tr_r, rot) = match tr {
        Some(t) => {
            let (w, h) = (r.width * t.a.hypot(t.b), r.height * t.c.hypot(t.d));
            let (cx, cy) = (r.x + r.width * 0.5 + t.e, r.y + r.height * 0.5 + t.f);
            (Rect::new(cx - w * 0.5, cy - h * 0.5, w, h), t.b.atan2(t.a))
        }
        None => (r, 0.0),
    };
    let (iw, ih) = (
        tr_r.width + s.spread_radius * 2.0,
        tr_r.height + s.spread_radius * 2.0,
    );
    if iw <= 0.0 || ih <= 0.0 {
        return None;
    }
    let base = Rect::new(
        tr_r.x + s.offset_x - s.spread_radius,
        tr_r.y + s.offset_y - s.spread_radius,
        iw,
        ih,
    );
    let q = expand(base, s.blur_radius.max(0.0) * 1.5 + 2.0);
    if rot.abs() <= 1e-5 {
        Some(q)
    } else {
        transform_aabb(q, Some(Transform::rotate(rot)))
    }
}

fn is_pure_translation(t: Transform) -> bool {
    (t.a - 1.0).abs() <= 1e-6 && t.b.abs() <= 1e-6 && t.c.abs() <= 1e-6 && (t.d - 1.0).abs() <= 1e-6
}

/// Maps all four corners of `r` through exact canvas-space 2D affine `t.transform_point`.
pub(super) fn affine_rect_aabb(r: Rect<f32>, tr: Option<Transform>) -> Option<Rect<f32>> {
    let ok = r.x.is_finite() && r.y.is_finite() && r.width.is_finite() && r.height.is_finite();
    if !ok || r.width <= 0.0 || r.height <= 0.0 {
        return None;
    }
    let Some(t) = tr else {
        return Some(r);
    };
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.width, r.y + r.height);
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    );
    for (cx, cy) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
        let p = t.transform_point(Point::new(cx, cy));
        if !p.x.is_finite() || !p.y.is_finite() {
            return None;
        }
        (min_x, min_y, max_x, max_y) = (
            min_x.min(p.x),
            min_y.min(p.y),
            max_x.max(p.x),
            max_y.max(p.y),
        );
    }
    Some(Rect::new(
        min_x,
        min_y,
        (max_x - min_x).max(1.0),
        (max_y - min_y).max(1.0),
    ))
}

fn local_text_aabb(
    pos: Point<f32>,
    text: &str,
    font_size: f32,
    st: Option<&SceneTextStyle>,
    tr: Option<Transform>,
    clip: Option<Rect<f32>>,
    extra_pad: f32,
) -> Option<Rect<f32>> {
    if text.is_empty() || !pos.x.is_finite() || !pos.y.is_finite() {
        return None;
    }
    let fs = if font_size.is_finite() && font_size > 0.0 {
        font_size
    } else {
        14.0
    };
    let lh = st
        .and_then(|s| s.line_height)
        .filter(|v| v.is_finite() && *v > 0.5)
        .unwrap_or(1.4);
    let sp = st
        .and_then(|s| s.letter_spacing)
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
        .max(0.0);
    let box_w = st
        .and_then(|s| s.box_width)
        .filter(|w| w.is_finite() && *w > 0.0);
    let wrap = box_w.or_else(|| {
        let shifted_x = match tr {
            None => pos.x,
            Some(t) if is_pure_translation(t) => pos.x + t.e,
            Some(_) => return None,
        };
        clip.map(|c| (c.x + c.width - shifted_x).max(1.0))
    });
    let mut mw = box_w.unwrap_or(0.0);
    let mut lines = 0usize;
    for line in text.split('\n') {
        let w: f32 = line
            .chars()
            .map(|c| (if c.is_ascii() { fs * 1.15 } else { fs * 1.6 }) + sp)
            .sum();
        mw = mw.max(w);
        lines += wrap
            .map_or(1, |ww| {
                if w > ww {
                    (w / ww.max(fs * 0.5)).ceil() as usize
                } else {
                    1
                }
            })
            .max(1);
    }
    let h = (lines as f32) * (fs * lh).ceil() + fs * 1.1;
    let local = Rect::new(
        pos.x - fs * 0.35 - extra_pad,
        pos.y - fs * 0.4 - extra_pad,
        mw + fs * 0.95 + extra_pad * 2.0,
        h + extra_pad * 2.0,
    );
    affine_rect_aabb(local, tr)
}

pub(super) fn text_aabb(
    pos: Point<f32>,
    text: &str,
    font_size: f32,
    st: Option<&SceneTextStyle>,
    tr: Option<Transform>,
    clip: Option<Rect<f32>>,
) -> Option<Rect<f32>> {
    local_text_aabb(pos, text, font_size, st, tr, clip, 0.0)
}

pub(super) fn rich_text_aabb(
    pos: Point<f32>,
    spans: &[TextSpan],
    default_font_size: f32,
    st: Option<&SceneTextStyle>,
    tr: Option<Transform>,
    clip: Option<Rect<f32>>,
) -> Option<Rect<f32>> {
    let plain = rich_text_plain(spans);
    if plain.is_empty() {
        return None;
    }
    let base_fs = if default_font_size.is_finite() && default_font_size > 0.0 {
        default_font_size
    } else {
        14.0
    };
    let max_fs = spans
        .iter()
        .filter_map(|s| s.style.font_size)
        .filter(|v| v.is_finite() && *v > 0.0)
        .fold(base_fs, f32::max);
    let extra_pad = if spans.iter().any(|s| s.style.background_color.is_some()) {
        2.0
    } else {
        0.0
    };
    local_text_aabb(pos, &plain, max_fs, st, tr, clip, extra_pad)
}

pub(super) fn path_aabb(
    ops: &[PathOp],
    stroke_width: f32,
    tr: Option<Transform>,
) -> Option<Rect<f32>> {
    let (mut x0, mut y0, mut x1, mut y1) = (
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    );
    let mut add = |pts: &[Point<f32>]| {
        for p in pts {
            if p.x.is_finite() && p.y.is_finite() {
                (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
            }
        }
    };
    for op in ops {
        match *op {
            PathOp::MoveTo(p) | PathOp::LineTo(p) => add(&[p]),
            PathOp::QuadraticCurveTo { control, end } => add(&[control, end]),
            PathOp::CubicCurveTo {
                control1: c1,
                control2: c2,
                end,
            } => add(&[c1, c2, end]),
            PathOp::ClosePath => {}
        }
    }
    if !x0.is_finite() || !y0.is_finite() {
        return None;
    }
    let pad = if stroke_width.is_finite() && stroke_width > 0.0 {
        stroke_width.ceil() + 3.0
    } else {
        3.0
    };
    transform_aabb(expand(Rect::new(x0, y0, x1 - x0, y1 - y0), pad), tr)
}

pub(super) fn expand(r: Rect<f32>, pad: f32) -> Rect<f32> {
    Rect::new(
        r.x - pad,
        r.y - pad,
        r.width + pad * 2.0,
        r.height + pad * 2.0,
    )
}

pub(super) fn intersect(a: Rect<f32>, b: Rect<f32>) -> Option<Rect<f32>> {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (w, h) = (
        (a.x + a.width).min(b.x + b.width) - x0,
        (a.y + a.height).min(b.y + b.height) - y0,
    );
    (w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()).then_some(Rect::new(x0, y0, w, h))
}

pub(super) fn overlaps(a: Rect<f32>, b: Rect<f32>, gap: f32) -> bool {
    a.x <= b.x + b.width + gap
        && b.x <= a.x + a.width + gap
        && a.y <= b.y + b.height + gap
        && b.y <= a.y + a.height + gap
}
