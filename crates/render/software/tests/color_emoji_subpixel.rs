use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::Color;
use ironside_render_software::{SoftwareRenderer, quantize_horizontal_subpixel_quarter};

#[test]
fn software_subpixel_quarter_quantization_matches_dpi_policy() {
    assert_eq!(quantize_horizontal_subpixel_quarter(5.00, 1.0), (5, 0));
    assert_eq!(quantize_horizontal_subpixel_quarter(5.25, 1.0), (5, 1));
    assert_eq!(quantize_horizontal_subpixel_quarter(5.50, 1.5), (5, 2));
    assert_eq!(quantize_horizontal_subpixel_quarter(5.75, 1.5), (5, 3));
    assert_eq!(quantize_horizontal_subpixel_quarter(5.25, 2.0), (5, 0));
    assert_eq!(quantize_horizontal_subpixel_quarter(5.75, 3.0), (6, 0));
}

#[test]
fn software_color_emoji_preserves_native_colors_under_red_foreground() {
    let mut renderer = SoftwareRenderer::new();
    let mut scene = RenderScene::new();
    scene.draw_calls.push(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 160.0, 64.0),
        color: Color::rgb(12, 16, 24),
        corner_radius: 0.0,
        border: None,
    });
    scene.draw_calls.push(DrawCall::Text {
        position: Point::new(8.0, 12.0),
        text: "😀 🌿 🌊 A".to_string(),
        color: Color::rgb(255, 0, 0),
        font_size: 28.0,
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(160.0, 64.0), 1.0)
        .expect("software offscreen render succeeds");
    let mut has_red_glyph = false;
    let mut has_color_emoji_channels = false;
    for px in frame.pixels.chunks_exact(4) {
        let (r, g, b) = (px[0], px[1], px[2]);
        if r > 180 && g < 40 && b < 40 {
            has_red_glyph = true;
        }
        if g > 80 || b > 80 {
            has_color_emoji_channels = true;
        }
    }
    assert!(
        has_red_glyph,
        "monochrome R8 glyph ('A') should be tinted by red foreground color"
    );
    assert!(
        has_color_emoji_channels,
        "color RGBA8 emoji glyphs must retain native non-red hues in SoftwareRenderer"
    );
}
