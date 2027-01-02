use ironside_core::geometry::{Point, Rect, Transform};
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::{DrawCall, RenderScene, SceneCursor, SceneTextStyle};
use ironside_core::style::{
    Border, Color, LayoutDirection, LogicalTextAlign, Style, TextModifiers,
};
use ironside_core::text::TextAlign;

use super::super::text::{DEFAULT_FONT_SIZE, TextMeasurer};

pub(super) fn text_align_offset_x(
    text: &str,
    inner_w: f32,
    style: Option<&Style>,
    direction: LayoutDirection,
    measurer: &dyn TextMeasurer,
) -> f32 {
    if text.contains('\n') {
        return 0.0;
    }
    let align = style.map_or_else(
        || LogicalTextAlign::Start.resolve(direction),
        |s| s.resolved_text_align(direction),
    );
    match align {
        TextAlign::Left | TextAlign::Justify => 0.0,
        TextAlign::Center | TextAlign::Right => {
            if !inner_w.is_finite() || inner_w <= 0.0 {
                return 0.0;
            }
            let measured_w = measurer.measure(text, style, None).width;
            let slack = (inner_w - measured_w).max(0.0);
            match align {
                TextAlign::Center => slack * 0.5,
                TextAlign::Right => slack,
                _ => 0.0,
            }
        }
    }
}

pub(super) fn sanitize_corner_radius(style: Option<&Style>) -> f32 {
    style
        .and_then(|s| s.corner_radii.map(|r| r.max_radius()).or(s.corner_radius))
        .filter(|r| r.is_finite() && *r > 0.0)
        .unwrap_or(0.0)
}

pub(super) struct ContainerLayerPlan {
    pub(super) push_layer: bool,
    pub(super) layer_opacity: f32,
    pub(super) backdrop_blur: f32,
    pub(super) inner_opacity: f32,
}

pub(super) fn plan_container_layer(
    parent_opacity: f32,
    style: Option<&Style>,
    child_count: usize,
) -> ContainerLayerPlan {
    let local_opacity = style
        .and_then(|s| s.opacity)
        .filter(|v| v.is_finite())
        .map_or(1.0, |v| v.clamp(0.0, 1.0));
    let backdrop_blur = style
        .and_then(|s| s.backdrop_blur)
        .filter(|b| b.is_finite() && *b > 0.0)
        .unwrap_or(0.0);
    let explicit_group = style.and_then(|s| s.opacity_group);
    let is_opacity_group = local_opacity < 1.0
        && (explicit_group == Some(true) || (explicit_group != Some(false) && child_count > 1));
    let combined = (parent_opacity * local_opacity).clamp(0.0, 1.0);
    ContainerLayerPlan {
        push_layer: (backdrop_blur > 0.0 || is_opacity_group) && combined > 0.0,
        layer_opacity: if is_opacity_group { combined } else { 1.0 },
        backdrop_blur,
        inner_opacity: if is_opacity_group { 1.0 } else { combined },
    }
}

pub(super) fn sanitize_font_size(style: Option<&Style>) -> f32 {
    style
        .and_then(|s| s.font_size)
        .filter(|fs| fs.is_finite() && *fs > 0.0)
        .unwrap_or(DEFAULT_FONT_SIZE)
}

pub(super) fn resolve_text_modifiers(style: Option<&Style>) -> TextModifiers {
    let Some(style) = style else {
        return TextModifiers::NONE;
    };
    let mut mods = style.text_modifiers.unwrap_or(TextModifiers::NONE);
    if let Some(weight) = style.font_weight {
        mods = mods.union(TextModifiers::from_font_weight(weight));
    }
    mods
}

pub(super) fn resolve_scene_text_style(
    style: Option<&Style>,
    box_width: Option<f32>,
    direction: LayoutDirection,
) -> SceneTextStyle {
    let Some(style) = style else {
        return SceneTextStyle {
            text_align: direction.is_rtl().then_some(TextAlign::Right),
            box_width: box_width.filter(|w| w.is_finite() && *w > 0.0),
            ..SceneTextStyle::default()
        };
    };
    let no_wrap = style.is_single_line_text();
    let effective_box_width = if no_wrap {
        None
    } else {
        box_width.filter(|w| w.is_finite() && *w > 0.0)
    };
    SceneTextStyle {
        font_family: style.font_family.clone(),
        font_weight: style.font_weight,
        line_height: style.line_height.filter(|v| v.is_finite() && *v > 0.0),
        letter_spacing: style.letter_spacing.filter(|v| v.is_finite()),
        text_align: style.explicit_resolved_text_align(direction),
        box_width: effective_box_width,
        no_wrap,
    }
}

pub(super) fn compose_transforms(parent: Transform, child: Transform) -> Transform {
    Transform {
        a: parent.a * child.a + parent.c * child.b,
        b: parent.b * child.a + parent.d * child.b,
        c: parent.a * child.c + parent.c * child.d,
        d: parent.b * child.c + parent.d * child.d,
        e: parent.a * child.e + parent.c * child.f + parent.e,
        f: parent.b * child.e + parent.d * child.f + parent.f,
    }
}

pub(super) fn point_in_clips(clips: &[Rect<f32>], point: Point<f32>) -> bool {
    clips.iter().all(|clip| {
        point.x >= clip.x
            && point.x < clip.x + clip.width
            && point.y >= clip.y
            && point.y < clip.y + clip.height
    })
}

pub(super) fn record_caret_if_present(
    scene: &mut RenderScene,
    rect: Rect<f32>,
    style: Option<&Style>,
    clips: &[Rect<f32>],
) {
    let Some(shape) = style.and_then(|s| s.caret_shape) else {
        return;
    };
    let pos = Point::new(rect.x, rect.y);
    if pos.x.is_finite() && pos.y.is_finite() && point_in_clips(clips, pos) {
        scene.set_cursor(SceneCursor {
            position: pos,
            shape,
        });
    }
}

fn visible_border(style: &Style) -> Option<Border> {
    style
        .border
        .filter(|b| b.width.is_finite() && b.width > 0.0 && b.color.a > 0)
}

fn attach_common_metadata(
    scene: &mut RenderScene,
    idx: usize,
    opacity: f32,
    transform: Transform,
    style: &Style,
) {
    scene.set_opacity(idx, opacity);
    scene.set_draw_transform(idx, transform);
    if let Some(radii) = style.corner_radii {
        scene.set_corner_radii(idx, radii);
    }
}

pub(super) fn emit_rect_if_visible(
    scene: &mut RenderScene,
    rect: Rect<f32>,
    style: Option<&Style>,
    direction: LayoutDirection,
    opacity: f32,
    transform: Transform,
) {
    let Some(style) = style else {
        return;
    };
    if opacity <= 0.0 {
        return;
    }
    let corner_radius = sanitize_corner_radius(Some(style));

    if let Some(shadow) = style.box_shadow
        && shadow.color.a > 0
    {
        let idx = scene.add_draw_call(DrawCall::BoxShadow {
            rect,
            shadow,
            corner_radius,
        });
        attach_common_metadata(scene, idx, opacity, transform, style);
    }

    if let Some(gradient) = style.background_gradient {
        let idx = scene.add_draw_call(DrawCall::GradientRect {
            rect,
            gradient,
            corner_radius,
        });
        attach_common_metadata(scene, idx, opacity, transform, style);
    }

    if let Some(radial) = style.background_radial_gradient {
        let idx = scene.add_draw_call(DrawCall::RadialGradientRect {
            rect,
            gradient: radial,
            corner_radius,
        });
        attach_common_metadata(scene, idx, opacity, transform, style);
    }

    let bg = style.background_color.filter(|c| c.a > 0);
    let border = visible_border(style);
    if bg.is_some() || border.is_some() {
        let idx = scene.add_draw_call(DrawCall::Rectangle {
            rect,
            color: bg.unwrap_or(Color::transparent()),
            corner_radius,
            border,
        });
        attach_common_metadata(scene, idx, opacity, transform, style);
    }

    if let Some(sides) = style.resolved_border_sides(direction) {
        let side_rects = [
            sides
                .top
                .map(|b| (b, Rect::new(rect.x, rect.y, rect.width, b.width))),
            sides.bottom.map(|b| {
                (
                    b,
                    Rect::new(rect.x, rect.y + rect.height - b.width, rect.width, b.width),
                )
            }),
            sides
                .left
                .map(|b| (b, Rect::new(rect.x, rect.y, b.width, rect.height))),
            sides.right.map(|b| {
                (
                    b,
                    Rect::new(rect.x + rect.width - b.width, rect.y, b.width, rect.height),
                )
            }),
        ];
        for (b, side_rect) in side_rects
            .into_iter()
            .flatten()
            .filter(|(b, _)| b.width > 0.0 && b.color.a > 0)
        {
            let idx = scene.add_draw_call(DrawCall::Rectangle {
                rect: side_rect,
                color: b.color,
                corner_radius: 0.0,
                border: None,
            });
            scene.set_opacity(idx, opacity);
            scene.set_draw_transform(idx, transform);
        }
    }

    if let Some(shadow) = style.inset_shadow
        && shadow.color.a > 0
    {
        let idx = scene.add_draw_call(DrawCall::InsetShadow {
            rect,
            shadow,
            corner_radius,
        });
        attach_common_metadata(scene, idx, opacity, transform, style);
    }
}

/// Emits a native multi-span [`DrawCall::RichText`] preserving base style, box width, opacity,
/// and 2D affine transform so backends can perform unified cross-span shaping & line wrapping.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_rich_text(
    scene: &mut RenderScene,
    spans: &[TextSpan],
    rect: Rect<f32>,
    style: Option<&Style>,
    direction: LayoutDirection,
    font_scale: f32,
    opacity: f32,
    transform: Transform,
) {
    if opacity <= 0.0 || !spans.iter().any(|s| !s.text.is_empty()) {
        return;
    }
    let base_color = style.and_then(|s| s.color).unwrap_or(Color::black());
    let base_font_size = sanitize_font_size(style) * font_scale;
    let base_modifiers = resolve_text_modifiers(style);
    let padding = style.and_then(|s| s.resolved_padding(direction));
    let left_x = rect.x + padding.map_or(0.0, |p| p.left);
    let top_y = rect.y + padding.map_or(0.0, |p| p.top);
    let inner_w = (rect.width - padding.map_or(0.0, |p| p.left + p.right)).max(0.0);
    let text_style = resolve_scene_text_style(style, (inner_w > 0.0).then_some(inner_w), direction);

    let scaled_spans: Vec<TextSpan> = spans
        .iter()
        .filter(|s| !s.text.is_empty())
        .map(|s| {
            let mut cloned = s.clone();
            if (font_scale - 1.0).abs() > f32::EPSILON
                && let Some(fs) = cloned.style.font_size.filter(|v| v.is_finite() && *v > 0.0)
            {
                cloned.style.font_size = Some(fs * font_scale);
            }
            cloned
        })
        .collect();
    if scaled_spans.is_empty() {
        return;
    }

    let idx = scene.add_styled_rich_text(
        Point::new(left_x, top_y),
        scaled_spans,
        base_color,
        base_font_size,
        base_modifiers,
        text_style,
    );
    scene.set_opacity(idx, opacity);
    scene.set_draw_transform(idx, transform);
}

pub(super) fn active_clip_intersection(clip_stack: &[Rect<f32>]) -> Option<Rect<f32>> {
    let mut iter = clip_stack.iter().copied();
    let mut acc = iter.next()?;
    for c in iter {
        let x0 = acc.x.max(c.x);
        let y0 = acc.y.max(c.y);
        let x1 = (acc.x + acc.width).min(c.x + c.width);
        let y1 = (acc.y + acc.height).min(c.y + c.height);
        acc = Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0));
    }
    Some(acc)
}
