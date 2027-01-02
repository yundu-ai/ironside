//! Page content stream encoding: draw calls, `ExtGState` opacity, clips, shadows, paths,
//! vector graphics, images, gradients, and text.

use std::fmt::Write as _;

use ironside_core::geometry::Rect;
use ironside_core::scene::{DrawCall, ImageId, PathOp};
use ironside_core::style::{Border, BorderStyle, Color, CornerRadii};

use super::PdfPageSpec;
use super::geometry::{
    write_fill_rgb, write_path_ops, write_pdf_transform, write_rounded_rect_path, write_stroke_rgb,
};
use super::image::{PdfImageProvider, write_image_draw};
use super::shading::{build_linear_shading, build_radial_shading, write_box_shadow};
use super::vector::encode_vector_graphic;

/// Resources referenced by an encoded page content stream.
#[derive(Debug, Default)]
pub(super) struct PageResources {
    pub(super) used_cjk: bool,
    /// Unique `(fill_alpha_permille, stroke_alpha_permille)` entries for `/GS1`, `/GS2`, ...
    pub(super) ext_gstates: Vec<(u16, u16)>,
    /// Per-page PDF Shading dictionary objects (`/Sh1`, `/Sh2`, ...).
    pub(super) shadings: Vec<Vec<u8>>,
    /// Per-page image resource entries `(ImageId, "/Im<n>")`.
    pub(super) image_refs: Vec<(ImageId, String)>,
}

/// Encoded page content stream paired with its collected resource requirements.
pub(super) struct EncodedPage {
    pub(super) stream: String,
    pub(super) resources: PageResources,
}

pub(super) fn encode_page(
    page: &PdfPageSpec<'_>,
    images: Option<&dyn PdfImageProvider>,
) -> EncodedPage {
    let mut enc = PageEncoder {
        page_h: page.height_pt,
        out: String::with_capacity(1024),
        clip_depth: 0,
        layer_opacities: Vec::new(),
        resources: PageResources::default(),
        images,
    };
    enc.encode_scene(page);
    while enc.clip_depth > 0 {
        let _ = writeln!(enc.out, "Q");
        enc.clip_depth -= 1;
    }
    EncodedPage {
        stream: enc.out,
        resources: enc.resources,
    }
}

pub(super) struct PageEncoder<'a> {
    pub(super) page_h: f32,
    pub(super) out: String,
    clip_depth: usize,
    layer_opacities: Vec<f32>,
    pub(super) resources: PageResources,
    images: Option<&'a dyn PdfImageProvider>,
}

impl PageEncoder<'_> {
    fn layer_opacity(&self) -> f32 {
        self.layer_opacities.iter().copied().product::<f32>()
    }

    pub(super) fn register_gs(&mut self, fill_alpha: f32, stroke_alpha: f32) -> Option<String> {
        register_gs_in(&mut self.resources.ext_gstates, fill_alpha, stroke_alpha)
    }

    fn register_shading(&mut self, dict: Vec<u8>) -> String {
        self.resources.shadings.push(dict);
        format!("/Sh{}", self.resources.shadings.len())
    }

    fn register_image(&mut self, id: ImageId) -> Option<String> {
        if let Some((_, name)) = self.resources.image_refs.iter().find(|(eid, _)| *eid == id) {
            return Some(name.clone());
        }
        let data = self.images?.resolve_image(id)?;
        if !data.is_valid() {
            return None;
        }
        let name = format!("/Im{}", self.resources.image_refs.len() + 1);
        self.resources.image_refs.push((id, name.clone()));
        Some(name)
    }

    fn encode_scene(&mut self, page: &PdfPageSpec<'_>) {
        let scene = page.scene;
        for (idx, call) in scene.draw_calls.iter().enumerate() {
            match call {
                DrawCall::PushClip(clip) => {
                    let radii = scene
                        .corner_radii_for(idx)
                        .unwrap_or_else(|| CornerRadii::uniform(clip.corner_radius));
                    let _ = writeln!(self.out, "q");
                    if let Some(tr) = scene.draw_transform_for(idx) {
                        write_pdf_transform(&mut self.out, self.page_h, tr);
                    }
                    write_rounded_rect_path(&mut self.out, self.page_h, clip.rect, radii);
                    let _ = writeln!(self.out, "W n");
                    self.clip_depth += 1;
                    continue;
                }
                DrawCall::PopClip => {
                    if self.clip_depth > 0 {
                        let _ = writeln!(self.out, "Q");
                        self.clip_depth -= 1;
                    }
                    continue;
                }
                DrawCall::PushLayer { opacity, .. } => {
                    self.layer_opacities.push(opacity.clamp(0.0, 1.0));
                    continue;
                }
                DrawCall::PopLayer => {
                    self.layer_opacities.pop();
                    continue;
                }
                _ => {}
            }

            let opacity = scene.opacity_for(idx) * self.layer_opacity();
            if opacity <= 0.0 {
                continue;
            }
            let xform = scene.draw_transform_for(idx);
            if let Some(tr) = xform {
                let _ = writeln!(self.out, "q");
                write_pdf_transform(&mut self.out, self.page_h, tr);
            }

            match call {
                DrawCall::Rectangle {
                    rect,
                    color,
                    corner_radius,
                    border,
                } => {
                    let radii = scene
                        .corner_radii_for(idx)
                        .unwrap_or_else(|| CornerRadii::uniform(*corner_radius));
                    self.encode_rect(*rect, *color, radii, *border, opacity);
                }
                DrawCall::BoxShadow {
                    rect,
                    shadow,
                    corner_radius,
                } => {
                    let radii = scene
                        .corner_radii_for(idx)
                        .unwrap_or_else(|| CornerRadii::uniform(*corner_radius));
                    let ext_gstates = &mut self.resources.ext_gstates;
                    let mut reg = |fa: f32, sa: f32| register_gs_in(ext_gstates, fa, sa);
                    write_box_shadow(
                        &mut self.out,
                        self.page_h,
                        *rect,
                        *shadow,
                        radii,
                        opacity,
                        &mut reg,
                    );
                }
                DrawCall::GradientRect {
                    rect,
                    gradient,
                    corner_radius,
                } => {
                    let radii = scene
                        .corner_radii_for(idx)
                        .unwrap_or_else(|| CornerRadii::uniform(*corner_radius));
                    if let Some((dict, alpha)) = build_linear_shading(
                        self.page_h,
                        *rect,
                        *gradient,
                        scene.gradient_stops_for(idx),
                        opacity,
                    ) {
                        self.emit_shaded_rect(*rect, radii, dict, alpha);
                    }
                }
                DrawCall::RadialGradientRect {
                    rect,
                    gradient,
                    corner_radius,
                } => {
                    let radii = scene
                        .corner_radii_for(idx)
                        .unwrap_or_else(|| CornerRadii::uniform(*corner_radius));
                    if let Some((dict, alpha)) =
                        build_radial_shading(self.page_h, *rect, *gradient, opacity)
                    {
                        self.emit_shaded_rect(*rect, radii, dict, alpha);
                    }
                }
                DrawCall::Path {
                    path,
                    color,
                    stroke_width,
                } => {
                    self.encode_path(
                        path,
                        scene.path_fill_for(idx),
                        *color,
                        *stroke_width,
                        opacity,
                    );
                }
                DrawCall::VectorGraphic {
                    rect,
                    data,
                    current_color,
                } => {
                    let flip = scene.auto_flip_rtl_for(idx);
                    let mut used_cjk = self.resources.used_cjk;
                    let ext_gstates = &mut self.resources.ext_gstates;
                    let mut reg = |fa: f32, sa: f32| register_gs_in(ext_gstates, fa, sa);
                    encode_vector_graphic(
                        &mut self.out,
                        self.page_h,
                        *rect,
                        data,
                        *current_color,
                        opacity,
                        flip,
                        &mut used_cjk,
                        &mut reg,
                    );
                    self.resources.used_cjk = used_cjk;
                }
                DrawCall::Image { rect, image_id, .. } => {
                    self.encode_image(*rect, *image_id, scene.image_uv_for(idx), opacity);
                }
                DrawCall::Text {
                    position,
                    text,
                    color,
                    font_size,
                } if color.a > 0 && !text.is_empty() => {
                    let is_mono = scene
                        .text_style_for(idx)
                        .and_then(|ts| ts.font_family.as_deref())
                        .is_some_and(|f| f.eq_ignore_ascii_case("monospace"));
                    self.encode_text(
                        *position,
                        text,
                        *color,
                        *font_size,
                        is_mono,
                        scene.text_modifiers_for(idx),
                        opacity,
                    );
                }
                DrawCall::RichText {
                    position,
                    spans,
                    default_color,
                    font_size,
                } => self.encode_rich_text(*position, spans, *default_color, *font_size, opacity),
                _ => {}
            }

            if xform.is_some() {
                let _ = writeln!(self.out, "Q");
            }
        }
    }

    fn emit_shaded_rect(&mut self, rect: Rect<f32>, radii: CornerRadii, dict: Vec<u8>, alpha: f32) {
        let sh_name = self.register_shading(dict);
        let gs = self.register_gs(alpha, 1.0);
        let _ = writeln!(self.out, "q");
        if let Some(name) = gs {
            let _ = writeln!(self.out, "{name} gs");
        }
        write_rounded_rect_path(&mut self.out, self.page_h, rect, radii);
        let _ = writeln!(self.out, "W n {sh_name} sh Q");
    }

    pub(super) fn encode_rect(
        &mut self,
        rect: Rect<f32>,
        color: Color,
        radii: CornerRadii,
        border: Option<Border>,
        opacity: f32,
    ) {
        if color.a > 0 {
            let alpha = (f32::from(color.a) / 255.0) * opacity;
            let gs = self.register_gs(alpha, 1.0);
            if let Some(name) = &gs {
                let _ = writeln!(self.out, "q {name} gs");
            }
            write_fill_rgb(&mut self.out, color);
            write_rounded_rect_path(&mut self.out, self.page_h, rect, radii);
            let _ = writeln!(self.out, "f");
            if gs.is_some() {
                let _ = writeln!(self.out, "Q");
            }
        }
        if let Some(b) = border
            && b.width > 0.0
            && b.color.a > 0
        {
            let alpha = (f32::from(b.color.a) / 255.0) * opacity;
            let gs = self.register_gs(1.0, alpha);
            let needs_q =
                gs.is_some() || matches!(b.style, BorderStyle::Dashed | BorderStyle::Dotted);
            if needs_q {
                let _ = writeln!(self.out, "q");
            }
            if let Some(name) = &gs {
                let _ = writeln!(self.out, "{name} gs");
            }
            match b.style {
                BorderStyle::Dashed => {
                    let _ = writeln!(self.out, "[4 3] 0 d");
                }
                BorderStyle::Dotted => {
                    let _ = writeln!(self.out, "[1 2] 0 d");
                }
                _ => {}
            }
            write_stroke_rgb(&mut self.out, b.color);
            let _ = writeln!(self.out, "{:.2} w", b.width);
            write_rounded_rect_path(&mut self.out, self.page_h, rect, radii);
            let _ = writeln!(self.out, "S");
            if needs_q {
                let _ = writeln!(self.out, "Q");
            }
        }
    }

    fn encode_path(
        &mut self,
        path: &[PathOp],
        fill: Option<Color>,
        stroke_color: Color,
        stroke_width: f32,
        opacity: f32,
    ) {
        if path.is_empty() {
            return;
        }
        let fill_col = fill.filter(|c| c.a > 0);
        let stroke_col = (stroke_color.a > 0 && stroke_width > 0.0).then_some(stroke_color);
        if fill_col.is_none() && stroke_col.is_none() {
            return;
        }

        let fill_a = fill_col.map_or(1.0, |c| (f32::from(c.a) / 255.0) * opacity);
        let stroke_a = stroke_col.map_or(1.0, |c| (f32::from(c.a) / 255.0) * opacity);
        let gs = self.register_gs(fill_a, stroke_a);

        if let Some(name) = &gs {
            let _ = writeln!(self.out, "q {name} gs");
        }
        if let Some(fc) = fill_col {
            write_fill_rgb(&mut self.out, fc);
        }
        if let Some(sc) = stroke_col {
            write_stroke_rgb(&mut self.out, sc);
            let _ = writeln!(self.out, "{:.2} w", stroke_width.max(0.25));
        }
        write_path_ops(&mut self.out, self.page_h, path);
        match (fill_col.is_some(), stroke_col.is_some()) {
            (true, true) => {
                let _ = writeln!(self.out, "B");
            }
            (true, false) => {
                let _ = writeln!(self.out, "f");
            }
            (false, true) => {
                let _ = writeln!(self.out, "S");
            }
            (false, false) => {}
        }
        if gs.is_some() {
            let _ = writeln!(self.out, "Q");
        }
    }

    fn encode_image(&mut self, rect: Rect<f32>, id: ImageId, uv: [f32; 4], opacity: f32) {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let Some(im_name) = self.register_image(id) else {
            return;
        };
        let gs = self.register_gs(opacity, 1.0);
        write_image_draw(
            &mut self.out,
            self.page_h,
            rect,
            &im_name,
            uv,
            gs.as_deref(),
        );
    }
}

fn register_gs_in(
    table: &mut Vec<(u16, u16)>,
    fill_alpha: f32,
    stroke_alpha: f32,
) -> Option<String> {
    let fa = (fill_alpha.clamp(0.0, 1.0) * 1000.0).round() as u16;
    let sa = (stroke_alpha.clamp(0.0, 1.0) * 1000.0).round() as u16;
    if fa >= 1000 && sa >= 1000 {
        return None;
    }
    let key = (fa, sa);
    let pos = table.iter().position(|&k| k == key).unwrap_or_else(|| {
        table.push(key);
        table.len() - 1
    });
    Some(format!("/GS{}", pos + 1))
}
