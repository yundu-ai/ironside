//! Shared PDF coordinate conversion, RGB color operators, 4-corner cubic Bézier rounded rects,
//! ellipses, affine transforms, and quadratic-to-cubic path elevation.

use std::fmt::Write as _;

use ironside_core::geometry::{Rect, Transform};
use ironside_core::scene::PathOp;
use ironside_core::style::{Color, CornerRadii};

/// Standard cubic Bézier circle/quarter-arc control-point constant `4 * (sqrt(2) - 1) / 3`.
pub(super) const BEZIER_KAPPA: f32 = 0.552_284_8;

pub(super) fn pdf_y_rect(page_h: f32, rect: Rect<f32>) -> f32 {
    page_h - rect.y - rect.height
}

pub(super) fn write_fill_rgb(out: &mut String, color: Color) {
    let _ = writeln!(
        out,
        "{:.4} {:.4} {:.4} rg",
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0
    );
}

pub(super) fn write_stroke_rgb(out: &mut String, color: Color) {
    let _ = writeln!(
        out,
        "{:.4} {:.4} {:.4} RG",
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0
    );
}

/// Conjugates a top-down UI affine transform into PDF bottom-up `cm` matrix operators.
pub(super) fn write_pdf_transform(out: &mut String, page_h: f32, tr: Transform) {
    let a = tr.a;
    let b = -tr.b;
    let c = -tr.c;
    let d = tr.d;
    let e = tr.e + tr.c * page_h;
    let f = page_h * (1.0 - tr.d) - tr.f;
    let _ = writeln!(out, "{a:.4} {b:.4} {c:.4} {d:.4} {e:.2} {f:.2} cm");
}

/// Emits a closed rectangle or independent 4-corner rounded rectangle path using 4 cubic Bézier
/// arcs (`BEZIER_KAPPA`).
pub(super) fn write_rounded_rect_path(
    out: &mut String,
    page_h: f32,
    rect: Rect<f32>,
    radii: CornerRadii,
) {
    let w = rect.width.max(0.0);
    let h = rect.height.max(0.0);
    let x0 = rect.x;
    let x1 = x0 + w;
    let y0 = pdf_y_rect(page_h, rect);
    let y1 = y0 + h;

    let mut tl = radii.top_left.max(0.0);
    let mut tr = radii.top_right.max(0.0);
    let mut br = radii.bottom_right.max(0.0);
    let mut bl = radii.bottom_left.max(0.0);

    if tl <= 0.05 && tr <= 0.05 && br <= 0.05 && bl <= 0.05 {
        let _ = writeln!(out, "{x0:.2} {y0:.2} {w:.2} {h:.2} re");
        return;
    }

    // CSS proportional corner clamping so opposing corners never overlap.
    let mut scale = 1.0_f32;
    if tl + tr > w && (tl + tr) > 0.0 {
        scale = scale.min(w / (tl + tr));
    }
    if bl + br > w && (bl + br) > 0.0 {
        scale = scale.min(w / (bl + br));
    }
    if tl + bl > h && (tl + bl) > 0.0 {
        scale = scale.min(h / (tl + bl));
    }
    if tr + br > h && (tr + br) > 0.0 {
        scale = scale.min(h / (tr + br));
    }
    tl *= scale;
    tr *= scale;
    br *= scale;
    bl *= scale;

    let k = BEZIER_KAPPA;
    let _ = writeln!(out, "{:.2} {:.2} m", x0 + bl, y0);
    let _ = writeln!(out, "{:.2} {:.2} l", x1 - br, y0);
    if br > 0.01 {
        let kb = br * k;
        let _ = writeln!(
            out,
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
            x1 - br + kb,
            y0,
            x1,
            y0 + br - kb,
            x1,
            y0 + br
        );
    }
    let _ = writeln!(out, "{:.2} {:.2} l", x1, y1 - tr);
    if tr > 0.01 {
        let kt = tr * k;
        let _ = writeln!(
            out,
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
            x1,
            y1 - tr + kt,
            x1 - tr + kt,
            y1,
            x1 - tr,
            y1
        );
    }
    let _ = writeln!(out, "{:.2} {:.2} l", x0 + tl, y1);
    if tl > 0.01 {
        let kt = tl * k;
        let _ = writeln!(
            out,
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
            x0 + tl - kt,
            y1,
            x0,
            y1 - tl + kt,
            x0,
            y1 - tl
        );
    }
    let _ = writeln!(out, "{:.2} {:.2} l", x0, y0 + bl);
    if bl > 0.01 {
        let kb = bl * k;
        let _ = writeln!(
            out,
            "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
            x0,
            y0 + bl - kb,
            x0 + bl - kb,
            y0,
            x0 + bl,
            y0
        );
    }
    let _ = writeln!(out, "h");
}

/// Emits PDF path construction operators for [`PathOp`] commands with exact quadratic-to-cubic
/// degree elevation (`C1 = P0 + 2/3*(Q - P0)`, `C2 = P2 + 2/3*(Q - P2)`).
pub(super) fn write_path_ops(out: &mut String, page_h: f32, ops: &[PathOp]) {
    let mut cur: Option<(f32, f32)> = None;
    let mut start: Option<(f32, f32)> = None;
    for op in ops {
        match *op {
            PathOp::MoveTo(p) => {
                let pt = (p.x, page_h - p.y);
                cur = Some(pt);
                start = Some(pt);
                let _ = writeln!(out, "{:.2} {:.2} m", pt.0, pt.1);
            }
            PathOp::LineTo(p) => {
                let pt = (p.x, page_h - p.y);
                cur = Some(pt);
                let _ = writeln!(out, "{:.2} {:.2} l", pt.0, pt.1);
            }
            PathOp::QuadraticCurveTo { control, end } => {
                let q = (control.x, page_h - control.y);
                let p2 = (end.x, page_h - end.y);
                let p0 = cur.unwrap_or(q);
                let c1x = p0.0 + (2.0 / 3.0) * (q.0 - p0.0);
                let c1y = p0.1 + (2.0 / 3.0) * (q.1 - p0.1);
                let c2x = p2.0 + (2.0 / 3.0) * (q.0 - p2.0);
                let c2y = p2.1 + (2.0 / 3.0) * (q.1 - p2.1);
                cur = Some(p2);
                let _ = writeln!(
                    out,
                    "{c1x:.2} {c1y:.2} {c2x:.2} {c2y:.2} {:.2} {:.2} c",
                    p2.0, p2.1
                );
            }
            PathOp::CubicCurveTo {
                control1,
                control2,
                end,
            } => {
                let p2 = (end.x, page_h - end.y);
                cur = Some(p2);
                let _ = writeln!(
                    out,
                    "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
                    control1.x,
                    page_h - control1.y,
                    control2.x,
                    page_h - control2.y,
                    p2.0,
                    p2.1
                );
            }
            PathOp::ClosePath => {
                let _ = writeln!(out, "h");
                cur = start;
            }
        }
    }
}

/// Emits a closed ellipse path centered at `(cx, cy)` (PDF coordinates) with radii `(rx, ry)`.
pub(super) fn write_ellipse_pdf_path(out: &mut String, cx: f32, cy: f32, rx: f32, ry: f32) {
    let kx = rx * BEZIER_KAPPA;
    let ky = ry * BEZIER_KAPPA;
    let _ = writeln!(out, "{:.2} {:.2} m", cx + rx, cy);
    let _ = writeln!(
        out,
        "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
        cx + rx,
        cy + ky,
        cx + kx,
        cy + ry,
        cx,
        cy + ry
    );
    let _ = writeln!(
        out,
        "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
        cx - kx,
        cy + ry,
        cx - rx,
        cy + ky,
        cx - rx,
        cy
    );
    let _ = writeln!(
        out,
        "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
        cx - rx,
        cy - ky,
        cx - kx,
        cy - ry,
        cx,
        cy - ry
    );
    let _ = writeln!(
        out,
        "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c h",
        cx + kx,
        cy - ry,
        cx + rx,
        cy - ky,
        cx + rx,
        cy
    );
}
