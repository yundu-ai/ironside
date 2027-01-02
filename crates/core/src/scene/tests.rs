use std::any::TypeId;
use std::sync::Arc;

use crate::geometry::{Point, Rect, Transform};
use crate::rich_text::TextSpan;
use crate::semantic::{VectorColor, VectorGraphicData, VectorPrimitive};
use crate::style::{
    Border, BorderStyle, BoxShadow, CaretShape, CornerRadii, FontWeight, LinearGradient,
    TextModifiers,
};
use crate::text::TextAlign;

use super::*;

#[test]
fn test_render_scene() {
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 100.0, 100.0),
        color: Color::rgb(255, 0, 0),
        corner_radius: 4.0,
        border: None,
    });
    assert_eq!(scene.draw_calls.len(), 1);
    assert_eq!(scene.draw_meta_index, vec![NO_DRAW_META]);
    assert!(scene.draw_meta.is_empty());
}

#[test]
fn test_color() {
    assert_eq!(TypeId::of::<Color>(), TypeId::of::<crate::style::Color>());
    let c = Color::rgb(255, 128, 0);
    assert_eq!(c.r, 255);
    assert_eq!(c.g, 128);
    assert_eq!(c.b, 0);
    assert_eq!(c.a, 255);
}

#[test]
fn test_o1_draw_meta_allocation_compaction_and_pop() {
    let mut scene = RenderScene::new();
    let ops = vec![
        PathOp::MoveTo(Point::new(0.0, 0.0)),
        PathOp::LineTo(Point::new(10.0, 0.0)),
        PathOp::LineTo(Point::new(10.0, 10.0)),
        PathOp::ClosePath,
    ];
    let fill = Color::rgb(40, 180, 90);
    let stroke = Color::rgb(20, 20, 20);
    let idx0 = scene.push_filled_path(ops.clone(), Some(fill), stroke, 2.0);
    let idx1 = scene.push_filled_path(ops.clone(), None, stroke, 1.5);
    let idx2 = scene.push_filled_path(ops, Some(Color::rgb(10, 20, 200)), stroke, 1.0);

    assert_eq!(scene.draw_meta_index.len(), 3);
    assert_eq!(scene.draw_meta.len(), 2);
    assert_eq!(scene.path_fill_for(idx0), Some(fill));
    assert_eq!(scene.path_fill_for(idx1), None);
    assert_eq!(scene.path_fill_for(idx2), Some(Color::rgb(10, 20, 200)));

    // Clearing non-tail slot swap-removes cleanly and updates remaining owner's index.
    scene.set_path_fill(idx0, Color::transparent());
    assert_eq!(scene.path_fill_for(idx0), None);
    assert!(scene.draw_meta_for(idx0).is_none());
    assert_eq!(scene.draw_meta.len(), 1);
    assert_eq!(scene.path_fill_for(idx2), Some(Color::rgb(10, 20, 200)));

    assert!(!scene.auto_flip_rtl_for(idx0));
    scene.set_auto_flip_rtl(idx0, true);
    assert!(scene.auto_flip_rtl_for(idx0));
    scene.set_auto_flip_rtl(idx0, false);
    assert!(!scene.auto_flip_rtl_for(idx0));
    assert_eq!(scene.draw_meta.len(), 1);

    // Popping trailing draw call releases its metadata slot.
    assert!(scene.pop_draw_call().is_some());
    assert_eq!(scene.draw_calls.len(), 2);
    assert_eq!(scene.draw_meta_index.len(), 2);
    assert!(scene.draw_meta.is_empty());
}

#[test]
fn test_direct_draw_calls_push_and_safe_iterators() {
    let mut scene = RenderScene::new();
    scene.draw_calls.push(DrawCall::Text {
        position: Point::new(0.0, 0.0),
        text: "direct".to_string(),
        color: Color::white(),
        font_size: 14.0,
    });
    assert_eq!(scene.opacity_for(0), 1.0);
    assert!(scene.draw_meta_for(0).is_none());

    scene.set_draw_transform(0, Transform::translate(5.0, -3.0));
    scene.set_text_style(
        0,
        SceneTextStyle {
            font_family: Some("Inter".to_string()),
            ..Default::default()
        },
    );
    scene.set_text_modifiers(0, TextModifiers::BOLD);

    let transforms: Vec<_> = scene.iter_draw_transforms().collect();
    assert_eq!(transforms, vec![(0, Transform::translate(5.0, -3.0))]);

    for st in scene.iter_text_styles_mut() {
        st.font_weight = Some(FontWeight::Normal);
    }
    for mods in scene.iter_text_modifiers_mut() {
        mods.bold = false;
    }
    assert_eq!(
        scene.text_style_for(0).and_then(|s| s.font_weight),
        Some(FontWeight::Normal)
    );
    assert!(!scene.text_modifiers_for(0).bold);
}

#[test]
fn render_scene_json_roundtrip_preserves_all_fields_and_rich_text() {
    let mut scene = RenderScene::new();
    let rect_idx = scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 20.0, 200.0, 80.0),
        color: Color::rgba(20, 40, 80, 220),
        corner_radius: 12.0,
        border: Some(Border {
            width: 1.5,
            color: Color::rgb(255, 255, 255),
            style: BorderStyle::Solid,
        }),
    });
    scene.set_corner_radii(rect_idx, CornerRadii::uniform(12.0));
    scene.set_opacity(rect_idx, 0.85);
    scene.set_draw_transform(rect_idx, Transform::translate(4.0, 8.0));

    scene.add_draw_call(DrawCall::BoxShadow {
        rect: Rect::new(10.0, 20.0, 200.0, 80.0),
        shadow: BoxShadow {
            offset_x: 0.0,
            offset_y: 4.0,
            blur_radius: 12.0,
            spread_radius: 0.0,
            color: Color::rgba(0, 0, 0, 64),
        },
        corner_radius: 12.0,
    });
    let grad_idx = scene.add_draw_call(DrawCall::GradientRect {
        rect: Rect::new(0.0, 0.0, 100.0, 50.0),
        gradient: LinearGradient {
            angle_deg: 90.0,
            start: Color::rgb(10, 20, 30),
            end: Color::rgb(40, 50, 60),
        },
        corner_radius: 6.0,
    });
    scene.set_gradient_stops(
        grad_idx,
        vec![(0.0, Color::rgb(10, 20, 30)), (1.0, Color::rgb(40, 50, 60))],
    );
    scene.add_rich_styled_text(
        Point::new(16.0, 32.0),
        "Hello Ironside 中文",
        Color::rgb(255, 255, 255),
        16.0,
        TextModifiers::BOLD.union(TextModifiers::UNDERLINE),
        SceneTextStyle {
            font_family: Some("PingFang SC".to_string()),
            font_weight: Some(FontWeight::SemiBold),
            line_height: Some(22.0),
            letter_spacing: Some(0.5),
            text_align: Some(TextAlign::Center),
            box_width: Some(180.0),
            no_wrap: false,
        },
    );
    let rt_idx = scene.add_styled_rich_text(
        Point::new(16.0, 64.0),
        vec![
            TextSpan::plain("Status: "),
            TextSpan::plain("OK")
                .bold()
                .italic()
                .underline()
                .color(Color::rgb(34, 197, 94))
                .background(Color::rgba(34, 197, 94, 48))
                .font_size(18.0),
            TextSpan::plain(" code").monospace().strikethrough(),
        ],
        Color::white(),
        15.0,
        TextModifiers::NONE,
        SceneTextStyle {
            box_width: Some(220.0),
            ..Default::default()
        },
    );
    scene.set_draw_transform(rt_idx, Transform::rotate(std::f32::consts::FRAC_PI_4));

    let img_idx = scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, 64.0, 64.0),
        image_id: ImageId::new(42),
        alt_text: Some("avatar".to_string()),
    });
    scene.set_image_uv(img_idx, [0.0, 0.0, 0.5, 0.5]);

    let vg_idx = scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(4.0, 4.0, 24.0, 24.0),
        data: Arc::new(VectorGraphicData {
            title: "badge".to_string(),
            description: None,
            view_box: [0.0, 0.0, 24.0, 24.0],
            primitives: vec![VectorPrimitive::Circle {
                cx: 12.0,
                cy: 12.0,
                r: 8.0,
                fill: Some(VectorColor::Fixed(Color::rgb(255, 128, 0))),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: None,
            }],
        }),
        current_color: Color::rgb(255, 255, 255),
    });
    scene.set_auto_flip_rtl(vg_idx, true);

    scene.push_filled_path(
        vec![
            PathOp::MoveTo(Point::new(0.0, 0.0)),
            PathOp::LineTo(Point::new(10.0, 10.0)),
            PathOp::ClosePath,
        ],
        Some(Color::rgb(0, 200, 100)),
        Color::rgb(0, 0, 0),
        2.0,
    );
    scene.clips.push(Clip {
        rect: Rect::new(0.0, 0.0, 390.0, 844.0),
        corner_radius: 0.0,
    });
    scene
        .transforms
        .push(TransformOp::Translate { x: 2.0, y: 3.0 });
    scene.set_cursor(SceneCursor {
        position: Point::new(88.0, 32.0),
        shape: CaretShape::Bar,
    });

    let json = serde_json::to_string(&scene).expect("serialize RenderScene");
    // Compact DrawMeta omits absent default fields.
    assert!(!json.contains("\"auto_flip_rtl\":false"));
    assert!(!json.contains("\"path_fill\":null"));

    let decoded: RenderScene = serde_json::from_str(&json).expect("deserialize RenderScene");
    assert_eq!(decoded, scene);
}
