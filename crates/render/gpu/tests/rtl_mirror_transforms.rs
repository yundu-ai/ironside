#[cfg(feature = "vector")]
use std::sync::Arc;

#[cfg(feature = "vector")]
use ironside_core::component::{BuildContext, Component, WidgetNode};
#[cfg(feature = "vector")]
use ironside_core::geometry::Point;
use ironside_core::geometry::{Rect, Size, Transform};
#[cfg(feature = "vector")]
use ironside_core::scene::PathOp;
use ironside_core::scene::{Color, DrawCall, ImageId, RenderScene};
#[cfg(feature = "vector")]
use ironside_core::semantic::{VectorColor, VectorGraphicData, VectorPrimitive};
use ironside_core::style::{BoxShadow, CornerRadii, LinearGradient, RadialGradient};
#[cfg(feature = "vector")]
use ironside_core::style::{FlexLayout, LayoutDirection, LayoutMode, Style};
#[cfg(feature = "vector")]
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
#[cfg(feature = "vector")]
use ironside_engine::runtime::Runtime;
use ironside_render_gpu::GpuRenderer;

fn assert_rgba_near(actual: [u8; 4], expected: [u8; 4], tol: u8, label: &str) {
    for i in 0..4 {
        assert!(
            actual[i].abs_diff(expected[i]) <= tol,
            "{label}: channel {i} expected {expected:?}, got {actual:?}"
        );
    }
}

fn build_split_horizontal_rgba(w: u32, h: u32, left: [u8; 4], right: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for _y in 0..h {
        for x in 0..w {
            out.extend_from_slice(if x < w / 2 { &left } else { &right });
        }
    }
    out
}

fn build_split_vertical_rgba(w: u32, h: u32, top: [u8; 4], bottom: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for _x in 0..w {
            out.extend_from_slice(if y < h / 2 { &top } else { &bottom });
        }
    }
    out
}

#[test]
fn headless_gpu_mirrors_asymmetric_image_horizontally_and_vertically() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let red = [230, 30, 40, 255];
    let blue = [30, 70, 235, 255];
    let green = [35, 210, 70, 255];
    let yellow = [245, 215, 30, 255];

    let lr_tex = build_split_horizontal_rgba(40, 24, red, blue);
    renderer
        .upload_rgba_texture(ImageId::new(101), 40, 24, &lr_tex)
        .expect("upload LR texture");
    let tb_tex = build_split_vertical_rgba(40, 24, green, yellow);
    renderer
        .upload_rgba_texture(ImageId::new(102), 40, 24, &tb_tex)
        .expect("upload TB texture");

    let rect = Rect::new(20.0, 10.0, 40.0, 24.0);
    let viewport = Size::new(100.0, 60.0);

    // 1. Baseline LTR image.
    let mut ltr_scene = RenderScene::new();
    ltr_scene.add_draw_call(DrawCall::Image {
        rect,
        image_id: ImageId::new(101),
        alt_text: None,
    });
    let ltr = renderer
        .render_to_rgba(&ltr_scene, viewport, 1.0)
        .expect("render LTR image");
    assert_rgba_near(ltr.pixel(25, 22), red, 2, "LTR left is red");
    assert_rgba_near(ltr.pixel(55, 22), blue, 2, "LTR right is blue");

    // 2. Horizontal mirror via `Transform::flip_horizontal_in_rect(rect)`.
    let mut rtl_scene = RenderScene::new();
    let idx = rtl_scene.add_draw_call(DrawCall::Image {
        rect,
        image_id: ImageId::new(101),
        alt_text: None,
    });
    rtl_scene.set_draw_transform(idx, Transform::flip_horizontal_in_rect(rect));
    let rtl = renderer
        .render_to_rgba(&rtl_scene, viewport, 1.0)
        .expect("render flipped image");
    assert_rgba_near(rtl.pixel(25, 22), blue, 2, "RTL left is blue");
    assert_rgba_near(rtl.pixel(55, 22), red, 2, "RTL right is red");
    assert_rgba_near(rtl.pixel(10, 22), [0, 0, 0, 0], 0, "outside left clear");
    assert_rgba_near(rtl.pixel(70, 22), [0, 0, 0, 0], 0, "outside right clear");

    // Pixel-by-pixel horizontal mirror assertion across the full quad.
    for dy in 0..24 {
        for dx in 0..40 {
            let p_rtl = rtl.pixel(20 + dx, 10 + dy);
            let p_ltr = ltr.pixel(20 + (39 - dx), 10 + dy);
            assert_rgba_near(
                p_rtl,
                p_ltr,
                3,
                &format!("image pixel mirror mismatch at ({dx}, {dy})"),
            );
        }
    }

    // 3. Center-origin negative scale `Transform::scale(-1.0, 1.0)` mirrors in place.
    let mut neg_scale_scene = RenderScene::new();
    let idx = neg_scale_scene.add_draw_call(DrawCall::Image {
        rect,
        image_id: ImageId::new(101),
        alt_text: None,
    });
    neg_scale_scene.set_draw_transform(idx, Transform::scale(-1.0, 1.0));
    let neg_scale = renderer
        .render_to_rgba(&neg_scale_scene, viewport, 1.0)
        .expect("render negative scale image");
    assert_rgba_near(neg_scale.pixel(25, 22), blue, 2, "scale(-1,1) left blue");
    assert_rgba_near(neg_scale.pixel(55, 22), red, 2, "scale(-1,1) right red");

    // 4. Vertical mirror via `Transform::scale(1.0, -1.0)`.
    let mut vflip_scene = RenderScene::new();
    let idx = vflip_scene.add_draw_call(DrawCall::Image {
        rect,
        image_id: ImageId::new(102),
        alt_text: None,
    });
    vflip_scene.set_draw_transform(idx, Transform::scale(1.0, -1.0));
    let vflip = renderer
        .render_to_rgba(&vflip_scene, viewport, 1.0)
        .expect("render vertically flipped image");
    assert_rgba_near(vflip.pixel(40, 14), yellow, 2, "scale(1,-1) top yellow");
    assert_rgba_near(vflip.pixel(40, 30), green, 2, "scale(1,-1) bottom green");
}

#[cfg(feature = "vector")]
fn asymmetric_arrow_graphic() -> Arc<VectorGraphicData> {
    // Left half [0..20] solid red bar; right half [20..40] has only a centered tip triangle
    // pointing right, leaving top-right (34, 6) and bottom-right (34, 34) completely empty.
    Arc::new(VectorGraphicData {
        title: "DirectionalArrow".into(),
        description: None,
        view_box: [0.0, 0.0, 40.0, 40.0],
        primitives: vec![
            VectorPrimitive::Rect {
                x: 2.0,
                y: 4.0,
                width: 16.0,
                height: 32.0,
                rx: None,
                ry: None,
                fill: Some(VectorColor::fixed(Color::rgb(235, 45, 55))),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: Some("stem".into()),
            },
            VectorPrimitive::Polygon {
                points: vec![[18.0, 10.0], [38.0, 20.0], [18.0, 30.0]],
                fill: Some(VectorColor::fixed(Color::rgb(45, 120, 240))),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: Some("head".into()),
            },
        ],
    })
}

#[cfg(feature = "vector")]
struct RtlIconHost {
    direction: LayoutDirection,
    icon: Arc<VectorGraphicData>,
}

#[cfg(feature = "vector")]
impl Component for RtlIconHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let icon_node = WidgetNode::vector_graphic(Arc::clone(&self.icon))
            .with_style(Style::empty().size(40.0, 40.0).auto_flip_rtl(true));
        WidgetNode::container(vec![icon_node]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::row())),
            direction: Some(self.direction),
            width: Some(120.0),
            height: Some(60.0),
            ..Style::default()
        })
    }
}

#[cfg(feature = "vector")]
#[test]
fn headless_gpu_mirrors_asymmetric_vector_graphic_via_rtl_scene_builder_and_direct_flip() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let icon = asymmetric_arrow_graphic();

    // 1. Direct `Transform::flip_horizontal_in_rect` on `DrawCall::VectorGraphic`.
    let rect = Rect::new(30.0, 10.0, 40.0, 40.0);
    let vp = Size::new(100.0, 60.0);

    let mut ltr_scene = RenderScene::new();
    ltr_scene.add_draw_call(DrawCall::VectorGraphic {
        rect,
        data: Arc::clone(&icon),
        current_color: Color::black(),
    });
    let ltr = renderer
        .render_to_rgba(&ltr_scene, vp, 1.0)
        .expect("render LTR vector");

    let mut rtl_scene = RenderScene::new();
    let idx = rtl_scene.add_draw_call(DrawCall::VectorGraphic {
        rect,
        data: Arc::clone(&icon),
        current_color: Color::black(),
    });
    rtl_scene.set_draw_transform(idx, Transform::flip_horizontal_in_rect(rect));
    let rtl = renderer
        .render_to_rgba(&rtl_scene, vp, 1.0)
        .expect("render flipped vector");

    // LTR: left side (x=38, y=18) is red stem; top-right (x=64, y=18) is transparent;
    // right-center (x=58, y=30) is blue arrow head.
    assert_rgba_near(ltr.pixel(38, 18), [235, 45, 55, 255], 4, "LTR red stem");
    assert_rgba_near(ltr.pixel(64, 18), [0, 0, 0, 0], 0, "LTR top-right empty");
    assert_rgba_near(ltr.pixel(58, 30), [45, 120, 240, 255], 4, "LTR blue tip");

    // RTL flipped: top-left (x=35, y=18) is empty; right side (x=61, y=18) is red stem;
    // left-center (x=41, y=30) is blue arrow head pointing left!
    assert_rgba_near(rtl.pixel(35, 18), [0, 0, 0, 0], 0, "RTL top-left empty");
    assert_rgba_near(rtl.pixel(61, 18), [235, 45, 55, 255], 4, "RTL red stem");
    assert_rgba_near(rtl.pixel(41, 30), [45, 120, 240, 255], 4, "RTL blue tip");

    for dy in 0..40 {
        for dx in 0..40 {
            let p_rtl = rtl.pixel(30 + dx, 10 + dy);
            let p_ltr = ltr.pixel(30 + (39 - dx), 10 + dy);
            assert_rgba_near(
                p_rtl,
                p_ltr,
                4,
                &format!("vector pixel mirror mismatch at ({dx}, {dy})"),
            );
        }
    }

    // 2. End-to-end SceneBuilder RTL + `auto_flip_rtl(true)` pipeline -> real headless GPU render.
    let measurer = MonospaceTextMeasurer::default();
    let build_and_render = |dir: LayoutDirection, renderer: &mut GpuRenderer| {
        let mut rt = Runtime::new();
        rt.mount(RtlIconHost {
            direction: dir,
            icon: Arc::clone(&icon),
        });
        let mut layout = LayoutTree::new();
        layout.sync_widget_tree(rt.widget_tree().unwrap());
        layout.compute(Constraints::tight(Size::new(120.0, 60.0)), &measurer);
        let scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("scene");
        let icon_rect = scene
            .draw_calls
            .iter()
            .find_map(|c| match c {
                DrawCall::VectorGraphic { rect, .. } => Some(*rect),
                _ => None,
            })
            .expect("vector graphic draw call");
        let frame = renderer
            .render_to_rgba(&scene, Size::new(120.0, 60.0), 1.0)
            .expect("render scene");
        (icon_rect, frame)
    };

    let (ltr_rect, ltr_e2e) = build_and_render(LayoutDirection::Ltr, &mut renderer);
    let (rtl_rect, rtl_e2e) = build_and_render(LayoutDirection::Rtl, &mut renderer);
    assert!((ltr_rect.x - 0.0).abs() < 0.5);
    assert!((rtl_rect.x - 80.0).abs() < 0.5);

    let lx = ltr_rect.x.round() as u32;
    let ly = ltr_rect.y.round() as u32;
    let rx = rtl_rect.x.round() as u32;
    let ry = rtl_rect.y.round() as u32;
    for dy in 0..40 {
        for dx in 0..40 {
            let p_rtl = rtl_e2e.pixel(rx + dx, ry + dy);
            let p_ltr = ltr_e2e.pixel(lx + (39 - dx), ly + dy);
            assert_rgba_near(
                p_rtl,
                p_ltr,
                4,
                &format!("E2E SceneBuilder RTL mirror mismatch at ({dx}, {dy})"),
            );
        }
    }
}

#[cfg(feature = "vector")]
#[test]
fn headless_gpu_mirrors_asymmetric_path_under_flip_horizontal_in_rect() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let container = Rect::new(20.0, 20.0, 60.0, 40.0);
    // Solid green square occupying only the left third of `container`: x in [22..40].
    let ops = vec![
        PathOp::MoveTo(Point::new(22.0, 24.0)),
        PathOp::LineTo(Point::new(40.0, 24.0)),
        PathOp::LineTo(Point::new(40.0, 56.0)),
        PathOp::LineTo(Point::new(22.0, 56.0)),
        PathOp::ClosePath,
    ];

    let mut ltr_scene = RenderScene::new();
    ltr_scene.push_filled_path(
        ops.clone(),
        Some(Color::rgb(35, 200, 95)),
        Color::transparent(),
        0.0,
    );
    let ltr = renderer
        .render_to_rgba(&ltr_scene, Size::new(100.0, 80.0), 1.0)
        .expect("render LTR path");
    assert_rgba_near(ltr.pixel(30, 40), [35, 200, 95, 255], 3, "LTR left filled");
    assert_rgba_near(ltr.pixel(70, 40), [0, 0, 0, 0], 0, "LTR right empty");

    let mut rtl_scene = RenderScene::new();
    let idx = rtl_scene.push_filled_path(
        ops,
        Some(Color::rgb(35, 200, 95)),
        Color::transparent(),
        0.0,
    );
    rtl_scene.set_draw_transform(idx, Transform::flip_horizontal_in_rect(container));
    let rtl = renderer
        .render_to_rgba(&rtl_scene, Size::new(100.0, 80.0), 1.0)
        .expect("render flipped path");
    assert_rgba_near(rtl.pixel(30, 40), [0, 0, 0, 0], 0, "RTL left empty");
    assert_rgba_near(rtl.pixel(70, 40), [35, 200, 95, 255], 3, "RTL right filled");
}

#[test]
fn headless_gpu_mirrors_asymmetric_rect_radii_gradients_and_box_shadow() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let vp = Size::new(220.0, 160.0);

    let r_rect = Rect::new(10.0, 10.0, 60.0, 50.0);
    let g_rect = Rect::new(80.0, 10.0, 60.0, 50.0);
    let rad_rect = Rect::new(150.0, 10.0, 60.0, 50.0);
    let sh_rect = Rect::new(70.0, 90.0, 60.0, 40.0);

    let build_scene = |flipped: bool| {
        let mut scene = RenderScene::new();

        // 1. Rectangle with ONLY top-left rounded (22px).
        let idx = scene.add_draw_call(DrawCall::Rectangle {
            rect: r_rect,
            color: Color::rgb(40, 190, 210),
            corner_radius: 0.0,
            border: None,
        });
        scene.set_corner_radii(
            idx,
            CornerRadii {
                top_left: 22.0,
                top_right: 0.0,
                bottom_right: 0.0,
                bottom_left: 0.0,
            },
        );
        if flipped {
            scene.set_draw_transform(idx, Transform::flip_horizontal_in_rect(r_rect));
        }

        // 2. Horizontal linear gradient (90 deg: Red on left -> Blue on right).
        let idx = scene.add_draw_call(DrawCall::GradientRect {
            rect: g_rect,
            gradient: LinearGradient {
                angle_deg: 90.0,
                start: Color::rgb(255, 0, 0),
                end: Color::rgb(0, 0, 255),
            },
            corner_radius: 0.0,
        });
        if flipped {
            scene.set_draw_transform(idx, Transform::flip_horizontal_in_rect(g_rect));
        }

        // 3. Off-center radial gradient (red hotspot at x = 0.2 on left).
        let idx = scene.add_draw_call(DrawCall::RadialGradientRect {
            rect: rad_rect,
            gradient: RadialGradient {
                center: (0.2, 0.5),
                start: Color::rgb(255, 20, 20),
                end: Color::rgb(20, 40, 255),
            },
            corner_radius: 0.0,
        });
        if flipped {
            scene.set_draw_transform(idx, Transform::flip_horizontal_in_rect(rad_rect));
        }

        // 4. Right-offset BoxShadow (`offset_x = +14`).
        let idx = scene.add_draw_call(DrawCall::BoxShadow {
            rect: sh_rect,
            shadow: BoxShadow {
                offset_x: 14.0,
                offset_y: 0.0,
                blur_radius: 4.0,
                spread_radius: 0.0,
                color: Color::rgba(0, 0, 0, 220),
            },
            corner_radius: 0.0,
        });
        if flipped {
            scene.set_draw_transform(idx, Transform::flip_horizontal_in_rect(sh_rect));
        }

        scene
    };

    let ltr = renderer
        .render_to_rgba(&build_scene(false), vp, 1.0)
        .expect("render LTR effects");
    let rtl = renderer
        .render_to_rgba(&build_scene(true), vp, 1.0)
        .expect("render RTL effects");

    // 1. Asymmetric rounded corner swapped top-left <-> top-right.
    assert_eq!(ltr.pixel(12, 12)[3], 0, "LTR top-left rounded cut");
    assert!(ltr.pixel(68, 12)[3] > 200, "LTR top-right sharp");
    assert!(rtl.pixel(12, 12)[3] > 200, "RTL top-left sharp");
    assert_eq!(rtl.pixel(68, 12)[3], 0, "RTL top-right rounded cut");

    // 2. Linear gradient flipped Red->Blue to Blue->Red.
    assert!(ltr.pixel(86, 35)[0] > ltr.pixel(86, 35)[2], "LTR left red");
    assert!(
        ltr.pixel(134, 35)[2] > ltr.pixel(134, 35)[0],
        "LTR right blue"
    );
    assert!(rtl.pixel(86, 35)[2] > rtl.pixel(86, 35)[0], "RTL left blue");
    assert!(
        rtl.pixel(134, 35)[0] > rtl.pixel(134, 35)[2],
        "RTL right red"
    );

    // 3. Radial gradient hotspot moved from left (x=162) to right (x=198).
    assert!(
        ltr.pixel(162, 35)[0] > ltr.pixel(198, 35)[0] + 60,
        "LTR radial hotspot on left"
    );
    assert!(
        rtl.pixel(198, 35)[0] > rtl.pixel(162, 35)[0] + 60,
        "RTL radial hotspot on right"
    );

    // 4. BoxShadow offset_x flipped from right (+14 -> x=138) to left (-14 -> x=62).
    assert!(
        ltr.pixel(138, 110)[3] > 150 && ltr.pixel(62, 110)[3] == 0,
        "LTR shadow casts right: right={:?} left={:?}",
        ltr.pixel(138, 110),
        ltr.pixel(62, 110)
    );
    assert!(
        rtl.pixel(62, 110)[3] > 150 && rtl.pixel(138, 110)[3] == 0,
        "RTL shadow casts left: left={:?} right={:?}",
        rtl.pixel(62, 110),
        rtl.pixel(138, 110)
    );
}
