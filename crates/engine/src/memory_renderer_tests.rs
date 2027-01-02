use ironside_core::geometry::Rect;
use ironside_core::render::Renderer;
use ironside_core::scene::{Clip, Color, DrawCall, RenderScene};
use ironside_core::style::{Border, BorderStyle};

use super::memory_renderer::MemoryRenderer;

fn pixel_at(renderer: &MemoryRenderer, x: usize, y: usize) -> [u8; 4] {
    let idx = (y * renderer.width + x) * 4;
    let buf = renderer.buffer();
    [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
}

#[test]
fn test_memory_renderer_creation() {
    let renderer = MemoryRenderer::new(100, 100);
    assert_eq!(renderer.buffer().len(), 100 * 100 * 4);
}

#[test]
fn test_renderer_name() {
    let renderer = MemoryRenderer::new(100, 100);
    assert_eq!(renderer.name(), "MemoryRenderer");
}

#[test]
fn test_clip_stack_intersects_and_restores_framebuffer_bounds() {
    let mut renderer = MemoryRenderer::new(40, 40);
    let mut scene = RenderScene::new();

    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(5.0, 5.0, 25.0, 25.0),
        corner_radius: 0.0,
    }));
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(15.0, 10.0, 20.0, 20.0),
        corner_radius: 0.0,
    }));
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 40.0, 40.0),
        color: Color::rgb(255, 0, 0),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::PopClip);

    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 12.0, 12.0),
        color: Color::rgb(0, 255, 0),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::PopClip);
    scene.add_draw_call(DrawCall::PopClip);

    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 4.0, 4.0),
        color: Color::rgb(0, 0, 255),
        corner_radius: 0.0,
        border: None,
    });

    renderer.render(&scene);

    assert_eq!(pixel_at(&renderer, 20, 15), [255, 0, 0, 255]);
    assert_eq!(pixel_at(&renderer, 10, 20), [0, 0, 0, 0]);
    assert_eq!(pixel_at(&renderer, 32, 15), [0, 0, 0, 0]);
    assert_eq!(pixel_at(&renderer, 8, 8), [0, 255, 0, 255]);
    assert_eq!(pixel_at(&renderer, 4, 8), [0, 0, 0, 0]);
    assert_eq!(pixel_at(&renderer, 1, 1), [0, 0, 255, 255]);
}

#[test]
fn test_rectangle_with_transparent_fill_and_border() {
    let mut renderer = MemoryRenderer::new(20, 20);
    let mut scene = RenderScene::new();

    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(2.0, 2.0, 10.0, 10.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 2.0,
            color: Color::rgb(10, 20, 30),
            style: BorderStyle::Solid,
        }),
    });

    renderer.render(&scene);

    assert_eq!(pixel_at(&renderer, 2, 2), [10, 20, 30, 255]);
    assert_eq!(pixel_at(&renderer, 11, 11), [10, 20, 30, 255]);
    assert_eq!(pixel_at(&renderer, 6, 6), [0, 0, 0, 0]);
}
