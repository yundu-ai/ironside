use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Point, Size};
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::{Color, Style};
use ironside_engine::layout::{LayoutTree, Overflow, SceneBuilder, TextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_render_gpu::{CosmicTextMeasurer, GpuRenderer, HeadlessFrame, SharedFontRegistry};

fn count_matching_pixels(
    frame: &HeadlessFrame,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    pred: impl Fn([u8; 4]) -> bool,
) -> usize {
    let mut count = 0;
    for y in y0..y1.min(frame.height) {
        for x in x0..x1.min(frame.width) {
            if pred(frame.pixel(x, y)) {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn cosmic_text_measurer_measures_single_line_and_wraps_narrow_width() {
    let measurer = CosmicTextMeasurer::new();
    let style = Style {
        font_size: Some(16.0),
        ..Style::empty()
    };

    let single = measurer.measure("Hello Ironside GPU", Some(&style), None);
    let wrapped = measurer.measure("Hello Ironside GPU", Some(&style), Some(50.0));

    assert!(
        single.width > 50.0,
        "expected single width > 50, got {single:?}"
    );
    assert!(single.height >= 16.0);
    assert!(
        wrapped.height > single.height,
        "expected wrapped height ({}) > single height ({})",
        wrapped.height,
        single.height
    );
}

struct TextBannerPage;

impl Component for TextBannerPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("Hello Ironside 你好世界").with_style(Style {
                color: Some(Color::rgb(255, 220, 40)),
                font_size: Some(20.0),
                ..Style::empty()
            }),
            WidgetNode::container(vec![
                WidgetNode::text("ClippedVeryLongTextThatExceedsBox").with_style(Style {
                    color: Some(Color::rgb(60, 230, 120)),
                    font_size: Some(18.0),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                width: Some(60.0),
                height: Some(30.0),
                overflow: Some(Overflow::Clip),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            padding: Some(Insets::all(10.0)),
            background_color: Some(Color::rgb(16, 20, 28)),
            ..Style::empty()
        })
    }
}

#[test]
fn headless_gpu_renders_pipeline_text_with_color_and_clip_bounds() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(TextBannerPage);
    let tree = rt.widget_tree().expect("mounted tree");

    let measurer = CosmicTextMeasurer::new();
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    let viewport = Size::new(320.0, 120.0);
    layout.compute(viewport, &measurer);

    let scene = SceneBuilder::build(tree, &layout);
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let frame = renderer
        .render_to_rgba(&scene, viewport, 1.0)
        .expect("headless text render");

    let children = tree.get(root_id).unwrap().children();
    let banner_rect = layout.geometry(children[0]).unwrap().rect;
    let clip_rect = layout.geometry(children[1]).unwrap().rect;

    let yellow_pixels = count_matching_pixels(
        &frame,
        banner_rect.x as u32,
        banner_rect.y as u32,
        (banner_rect.x + banner_rect.width).ceil() as u32,
        (banner_rect.y + banner_rect.height).ceil() as u32,
        |px| px[0] > 120 && px[1] > 100 && px[2] < 80,
    );
    assert!(
        yellow_pixels > 20,
        "expected visible yellow glyph pixels in banner, got {yellow_pixels}"
    );

    let green_inside = count_matching_pixels(
        &frame,
        clip_rect.x as u32,
        clip_rect.y as u32,
        (clip_rect.x + clip_rect.width) as u32,
        (clip_rect.y + clip_rect.height) as u32,
        |px| px[1] > 110 && px[0] < 90,
    );
    let green_outside = count_matching_pixels(
        &frame,
        (clip_rect.x + clip_rect.width) as u32 + 2,
        clip_rect.y as u32,
        frame.width,
        (clip_rect.y + clip_rect.height) as u32,
        |px| px[1] > 110 && px[0] < 90,
    );
    assert!(
        green_inside > 10,
        "expected green glyph pixels inside clip box, got {green_inside}"
    );
    assert_eq!(
        green_outside, 0,
        "clipped text leaked green pixels outside clip box"
    );
}

#[test]
fn shared_font_registry_updates_fingerprint_and_supports_late_registration() {
    let registry = SharedFontRegistry::new();
    let measurer_a = CosmicTextMeasurer::with_registry(registry.clone());
    let measurer_b = CosmicTextMeasurer::with_registry(registry.clone());

    let fp_before = measurer_a.metrics_fingerprint().unwrap();
    assert_eq!(fp_before, measurer_b.metrics_fingerprint().unwrap());

    // Simulate async font registration arriving after host startup (ADR-0018 §4).
    let generation = registry.register_font_bytes(Vec::new());
    assert_eq!(generation, 1);

    let fp_after = measurer_a.metrics_fingerprint().unwrap();
    assert_ne!(fp_before, fp_after);
    assert_eq!(fp_after, measurer_b.metrics_fingerprint().unwrap());
}

#[test]
fn cjk_ascii_mixed_wrapping_is_consistent_across_logical_and_hidpi_scales() {
    let text = "下载任务 DownloadTask 进度 95% 完成状态";
    let measurer = CosmicTextMeasurer::new();
    let (lines, max_line_w) = measurer.layout_line_metrics(text, 16.0, Some(120.0));
    assert!(lines >= 2, "expected mixed CJK/ASCII to wrap, got {lines}");
    assert!(max_line_w <= 130.0);

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Text {
        text: text.to_string(),
        position: Point::new(8.0, 8.0),
        color: Color::white(),
        font_size: 16.0,
    });

    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let frame_1x = renderer
        .render_to_rgba(&scene, Size::new(260.0, 80.0), 1.0)
        .expect("render 1x");
    let frame_2x = renderer
        .render_to_rgba(&scene, Size::new(260.0, 80.0), 2.0)
        .expect("render 2x");

    let lit_1x = count_matching_pixels(&frame_1x, 0, 0, frame_1x.width, frame_1x.height, |px| {
        px[0] > 80 || px[1] > 80 || px[2] > 80
    });
    let lit_2x = count_matching_pixels(&frame_2x, 0, 0, frame_2x.width, frame_2x.height, |px| {
        px[0] > 80 || px[1] > 80 || px[2] > 80
    });
    assert!(lit_1x > 30, "expected lit pixels at 1x, got {lit_1x}");
    assert!(
        lit_2x > lit_1x * 2,
        "expected HiDPI 2x glyph coverage ({lit_2x}) to exceed 2x of 1x ({lit_1x})"
    );
}

#[test]
fn headless_gpu_renders_color_emoji_as_rgba_texture() {
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Text {
        text: "🚀🔥".to_string(),
        position: Point::new(10.0, 10.0),
        // Pass pure white so monochrome glyphs would only emit gray/white pixels (R==G==B),
        // whereas color emoji RGBA textures emit chromatic pixels with distinct R/G/B channels.
        color: Color::white(),
        font_size: 28.0,
    });

    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let frame = renderer
        .render_to_rgba(&scene, Size::new(120.0, 64.0), 1.0)
        .expect("render color emoji");

    let lit = count_matching_pixels(&frame, 0, 0, frame.width, frame.height, |px| {
        px[0] > 20 || px[1] > 20 || px[2] > 20
    });
    assert!(lit > 20, "expected visible emoji pixels, got {lit}");

    // On platforms with a color emoji font (macOS Apple Color Emoji, Windows Segoe UI Emoji, etc.),
    // chromatic pixels appear because the RGBA atlas preserves full color channels.
    let chromatic = count_matching_pixels(&frame, 0, 0, frame.width, frame.height, |px| {
        let max = px[0].max(px[1]).max(px[2]);
        let min = px[0].min(px[1]).min(px[2]);
        max.saturating_sub(min) > 25
    });
    #[cfg(target_os = "macos")]
    assert!(
        chromatic > 15,
        "expected full-color RGBA emoji pixels on macOS, got {chromatic}"
    );
    let _ = chromatic;
}

#[test]
fn headless_gpu_clips_text_glyphs_to_rounded_clip_corners() {
    use ironside_core::geometry::Rect;
    use ironside_core::scene::Clip;

    let build_scene = |clip_radius: f32| {
        let mut scene = RenderScene::new();
        scene.add_draw_call(DrawCall::PushClip(Clip {
            rect: Rect::new(10.0, 10.0, 100.0, 60.0),
            corner_radius: clip_radius,
        }));
        // Dense multi-line glyphs covering the entire clip box including its top-left corner.
        for row in 0..4 {
            scene.add_draw_call(DrawCall::Text {
                position: Point::new(8.0, 8.0 + (row as f32) * 16.0),
                text: "████████████".to_string(),
                color: Color::rgb(255, 220, 40),
                font_size: 20.0,
            });
        }
        scene.add_draw_call(DrawCall::PopClip);
        scene
    };

    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let unclipped_frame = renderer
        .render_to_rgba(&build_scene(0.0), Size::new(120.0, 80.0), 1.0)
        .expect("render rectangular clipped text");
    let rounded_frame = renderer
        .render_to_rgba(&build_scene(26.0), Size::new(120.0, 80.0), 1.0)
        .expect("render rounded clipped text");

    let is_yellow = |px: [u8; 4]| px[0] > 100 && px[1] > 80 && px[3] > 30;
    // Sanity check: without rounded clipping, glyphs definitely cover the top-left corner triangle.
    let corner_without_round = count_matching_pixels(&unclipped_frame, 10, 10, 20, 20, is_yellow);
    assert!(
        corner_without_round > 10,
        "expected unrounded control scene to draw glyphs in top-left corner, got {corner_without_round}"
    );

    // With 26px rounded clipping, interior remains visible while all 4 cut corner triangles are empty.
    let interior_rounded = count_matching_pixels(&rounded_frame, 35, 25, 85, 55, is_yellow);
    assert!(
        interior_rounded > 40,
        "expected visible glyphs inside rounded clip interior, got {interior_rounded}"
    );

    // Pixels inside the cut region outside the quarter-circle of radius 26 at each corner:
    // distance from corner circle center (36, 36) to (16, 16) is sqrt(20^2+20^2) ≈ 28.28 > 26.5.
    let tl_leak = count_matching_pixels(&rounded_frame, 10, 10, 17, 17, is_yellow);
    let tr_leak = count_matching_pixels(&rounded_frame, 103, 10, 110, 17, is_yellow);
    let bl_leak = count_matching_pixels(&rounded_frame, 10, 63, 17, 70, is_yellow);
    let br_leak = count_matching_pixels(&rounded_frame, 103, 63, 110, 70, is_yellow);
    assert_eq!(tl_leak, 0, "glyphs bled outside top-left rounded corner");
    assert_eq!(tr_leak, 0, "glyphs bled outside top-right rounded corner");
    assert_eq!(bl_leak, 0, "glyphs bled outside bottom-left rounded corner");
    assert_eq!(
        br_leak, 0,
        "glyphs bled outside bottom-right rounded corner"
    );
}
