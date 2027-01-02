use ironside_core::geometry::{Point, Size};
use ironside_core::scene::{RenderScene, SceneTextStyle};
use ironside_core::style::{Color, FontWeight, TextModifiers};
use ironside_core::text::TextAlign;
use ironside_render_gpu::GpuRenderer;

#[test]
fn text_shaping_lru_cache_hits_on_steady_frames_and_renders_cjk_weights_and_spacing() {
    let mut renderer = GpuRenderer::new_headless().expect("headless gpu adapter");

    let mut scene = RenderScene::new();
    scene.add_rich_styled_text(
        Point::new(8.0, 8.0),
        "Hello 世界\n居中对齐",
        Color::white(),
        18.0,
        TextModifiers::NONE,
        SceneTextStyle {
            font_family: Some("NonExistentFont, sans-serif".into()),
            font_weight: Some(FontWeight::SemiBold),
            line_height: Some(1.4),
            letter_spacing: Some(1.5),
            text_align: Some(TextAlign::Center),
            box_width: Some(180.0),
            no_wrap: false,
        },
    );

    let frame1 = renderer
        .render_to_rgba(&scene, Size::new(200.0, 96.0), 1.0)
        .unwrap();
    let (hits1, misses1) = renderer.text_shaping_cache_stats();
    assert_eq!(hits1, 0);
    assert_eq!(misses1, 1);

    // Repeating the same frame must hit the shaping LRU cache with zero new misses.
    let frame2 = renderer
        .render_to_rgba(&scene, Size::new(200.0, 96.0), 1.0)
        .unwrap();
    let (hits2, misses2) = renderer.text_shaping_cache_stats();
    assert_eq!(hits2, 1);
    assert_eq!(misses2, 1);
    assert_eq!(frame1.pixels, frame2.pixels);
}
