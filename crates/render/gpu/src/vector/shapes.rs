use ironside_core::semantic::{StrokeLineCap, StrokeLineJoin, VectorColor};
use ironside_core::style::Color;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

pub(super) fn build_rect_path(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    rx: Option<f32>,
    ry: Option<f32>,
) -> Option<Path> {
    let (rx, ry) = match (rx, ry) {
        (Some(rx), Some(ry)) => (rx, ry),
        (Some(rx), None) => (rx, rx),
        (None, Some(ry)) => (ry, ry),
        (None, None) => {
            let rect = tiny_skia::Rect::from_xywh(x, y, width, height)?;
            return Some(PathBuilder::from_rect(rect));
        }
    };
    let rx = rx.max(0.0).min(width * 0.5);
    let ry = ry.max(0.0).min(height * 0.5);
    if rx <= 0.0 || ry <= 0.0 {
        let rect = tiny_skia::Rect::from_xywh(x, y, width, height)?;
        return Some(PathBuilder::from_rect(rect));
    }
    // Standard cubic Bezier quarter-ellipse approximation constant.
    const K: f32 = 0.552_284_8;
    let kx = rx * K;
    let ky = ry * K;
    let x1 = x + width;
    let y1 = y + height;

    let mut pb = PathBuilder::new();
    pb.move_to(x + rx, y);
    pb.line_to(x1 - rx, y);
    pb.cubic_to(x1 - rx + kx, y, x1, y + ry - ky, x1, y + ry);
    pb.line_to(x1, y1 - ry);
    pb.cubic_to(x1, y1 - ry + ky, x1 - rx + kx, y1, x1 - rx, y1);
    pb.line_to(x + rx, y1);
    pb.cubic_to(x + rx - kx, y1, x, y1 - ry + ky, x, y1 - ry);
    pb.line_to(x, y + ry);
    pb.cubic_to(x, y + ry - ky, x + rx - kx, y, x + rx, y);
    pb.close();
    pb.finish()
}

pub(super) fn build_poly_path(points: &[[f32; 2]], closed: bool) -> Option<Path> {
    if points.len() < 2 || !points.iter().all(|[x, y]| x.is_finite() && y.is_finite()) {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(points[0][0], points[0][1]);
    for &[x, y] in &points[1..] {
        pb.line_to(x, y);
    }
    if closed {
        pb.close();
    }
    pb.finish()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_path(
    pixmap: &mut Pixmap,
    path: &Path,
    fill: Option<VectorColor>,
    stroke: Option<VectorColor>,
    stroke_width: Option<f32>,
    stroke_linecap: Option<StrokeLineCap>,
    stroke_linejoin: Option<StrokeLineJoin>,
    current_color: Color,
    transform: Transform,
) -> bool {
    let mut drew = false;
    if let Some(c) = fill.map(|vc| vc.resolve(current_color))
        && c.a > 0
    {
        let mut paint = Paint::default();
        paint.set_color_rgba8(c.r, c.g, c.b, c.a);
        paint.anti_alias = true;
        pixmap.fill_path(path, &paint, FillRule::Winding, transform, None);
        drew = true;
    }
    if let Some(c) = stroke.map(|vc| vc.resolve(current_color))
        && c.a > 0
    {
        let width = stroke_width
            .filter(|w| w.is_finite() && *w > 0.0)
            .unwrap_or(1.0);
        let mut paint = Paint::default();
        paint.set_color_rgba8(c.r, c.g, c.b, c.a);
        paint.anti_alias = true;
        let skia_stroke = Stroke {
            width,
            line_cap: match stroke_linecap.unwrap_or_default() {
                StrokeLineCap::Butt => LineCap::Butt,
                StrokeLineCap::Round => LineCap::Round,
                StrokeLineCap::Square => LineCap::Square,
            },
            line_join: match stroke_linejoin.unwrap_or_default() {
                StrokeLineJoin::Miter => LineJoin::Miter,
                StrokeLineJoin::Round => LineJoin::Round,
                StrokeLineJoin::Bevel => LineJoin::Bevel,
            },
            ..Stroke::default()
        };
        pixmap.stroke_path(path, &paint, &skia_stroke, transform, None);
        drew = true;
    }
    drew
}
