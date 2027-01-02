//! PDF 1.4 Type 2 Axial and Type 3 Radial Shading builders for linear and radial gradients.

use std::fmt::Write as _;

use ironside_core::geometry::Rect;
use ironside_core::style::{BoxShadow, Color, CornerRadii, LinearGradient, RadialGradient};

use super::geometry::{pdf_y_rect, write_fill_rgb, write_rounded_rect_path};

/// Builds a PDF Type 2 Axial Shading dictionary and returns `(shading_bytes, effective_alpha)`.
pub(super) fn build_linear_shading(
    page_h: f32,
    rect: Rect<f32>,
    gradient: LinearGradient,
    extra_stops: Option<&[(f32, Color)]>,
    opacity: f32,
) -> Option<(Vec<u8>, f32)> {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    let stops: Vec<(f32, Color)> = match extra_stops {
        Some(s) if s.len() >= 2 => {
            let mut v = s.to_vec();
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            v
        }
        _ => vec![(0.0, gradient.start), (1.0, gradient.end)],
    };
    let avg_alpha = stops
        .iter()
        .map(|(_, c)| f32::from(c.a) / 255.0)
        .sum::<f32>()
        / (stops.len() as f32);
    let eff_alpha = avg_alpha * opacity;
    if eff_alpha <= 0.0 {
        return None;
    }

    let rad = gradient.angle_deg.to_radians();
    let ux = rad.sin();
    let uy = rad.cos();
    let half = 0.5 * (rect.width * ux.abs() + rect.height * uy.abs());
    let cx = rect.x + rect.width * 0.5;
    let cy = pdf_y_rect(page_h, rect) + rect.height * 0.5;
    let (x0, y0) = (cx - ux * half, cy - uy * half);
    let (x1, y1) = (cx + ux * half, cy + uy * half);

    let func = build_gradient_function(&stops);
    let dict = format!(
        "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [{x0:.2} {y0:.2} {x1:.2} {y1:.2}] /Extend [true true] /Function {func} >>"
    )
    .into_bytes();
    Some((dict, eff_alpha))
}

/// Builds a PDF Type 3 Radial Shading dictionary and returns `(shading_bytes, effective_alpha)`.
pub(super) fn build_radial_shading(
    page_h: f32,
    rect: Rect<f32>,
    gradient: RadialGradient,
    opacity: f32,
) -> Option<(Vec<u8>, f32)> {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    let eff_alpha = ((f32::from(gradient.start.a) + f32::from(gradient.end.a)) / 510.0) * opacity;
    if eff_alpha <= 0.0 {
        return None;
    }
    let cx = rect.x + rect.width * gradient.center.0;
    let cy = pdf_y_rect(page_h, rect) + rect.height * (1.0 - gradient.center.1);
    let radius = 0.5 * rect.width.hypot(rect.height).max(1.0);
    let func = build_gradient_function(&[(0.0, gradient.start), (1.0, gradient.end)]);
    let dict = format!(
        "<< /ShadingType 3 /ColorSpace /DeviceRGB /Coords [{cx:.2} {cy:.2} 0.00 {cx:.2} {cy:.2} {radius:.2}] /Extend [true true] /Function {func} >>"
    )
    .into_bytes();
    Some((dict, eff_alpha))
}

fn build_gradient_function(stops: &[(f32, Color)]) -> String {
    let fmt_rgb = |c: Color| -> String {
        format!(
            "{:.4} {:.4} {:.4}",
            f32::from(c.r) / 255.0,
            f32::from(c.g) / 255.0,
            f32::from(c.b) / 255.0
        )
    };
    if stops.len() <= 2 {
        let c0 = stops.first().map(|s| s.1).unwrap_or(Color::black());
        let c1 = stops.last().map(|s| s.1).unwrap_or(c0);
        return format!(
            "<< /FunctionType 2 /Domain [0 1] /C0 [{}] /C1 [{}] /N 1 >>",
            fmt_rgb(c0),
            fmt_rgb(c1)
        );
    }
    let mut sub_fns = Vec::with_capacity(stops.len() - 1);
    let mut bounds = Vec::with_capacity(stops.len().saturating_sub(2));
    let mut encode = Vec::with_capacity((stops.len() - 1) * 2);
    for pair in stops.windows(2) {
        sub_fns.push(format!(
            "<< /FunctionType 2 /Domain [0 1] /C0 [{}] /C1 [{}] /N 1 >>",
            fmt_rgb(pair[0].1),
            fmt_rgb(pair[1].1)
        ));
        encode.push("0 1");
    }
    for s in &stops[1..stops.len() - 1] {
        bounds.push(format!("{:.4}", s.0.clamp(0.0, 1.0)));
    }
    format!(
        "<< /FunctionType 3 /Domain [0 1] /Functions [ {} ] /Bounds [ {} ] /Encode [ {} ] >>",
        sub_fns.join(" "),
        bounds.join(" "),
        encode.join(" ")
    )
}

/// Emits soft layered translucent shadow fills approximating a CSS `BoxShadow` using `ExtGState`.
pub(super) fn write_box_shadow<F>(
    out: &mut String,
    page_h: f32,
    rect: Rect<f32>,
    shadow: BoxShadow,
    radii: CornerRadii,
    opacity: f32,
    register_gs: &mut F,
) where
    F: FnMut(f32, f32) -> Option<String>,
{
    let base_alpha = (f32::from(shadow.color.a) / 255.0) * opacity;
    if base_alpha <= 0.0 {
        return;
    }
    let layers: usize = if shadow.blur_radius > 0.5 { 3 } else { 1 };
    let per_layer_alpha = base_alpha / (layers as f32);
    for i in 0..layers {
        let expand = shadow.spread_radius + shadow.blur_radius * ((i + 1) as f32 / layers as f32);
        let r = Rect::new(
            rect.x + shadow.offset_x - expand,
            rect.y + shadow.offset_y - expand,
            (rect.width + expand * 2.0).max(0.0),
            (rect.height + expand * 2.0).max(0.0),
        );
        let expanded_radii = CornerRadii {
            top_left: (radii.top_left + expand).max(0.0),
            top_right: (radii.top_right + expand).max(0.0),
            bottom_right: (radii.bottom_right + expand).max(0.0),
            bottom_left: (radii.bottom_left + expand).max(0.0),
        };
        let gs = register_gs(per_layer_alpha, 1.0);
        let _ = writeln!(out, "q");
        if let Some(name) = gs {
            let _ = writeln!(out, "{name} gs");
        }
        write_fill_rgb(out, shadow.color);
        write_rounded_rect_path(out, page_h, r, expanded_radii);
        let _ = writeln!(out, "f Q");
    }
}
