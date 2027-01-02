use ironside_core::geometry::{Rect, Size};
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::Color;
use ironside_render_gpu::GpuRenderer;

#[test]
fn persistent_buffer_pool_reuses_gpu_buffers_across_steady_frames_and_reclaims_idle_layers() {
    let mut renderer = GpuRenderer::new_headless().expect("headless gpu adapter");

    let mut plain_scene = RenderScene::new();
    plain_scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(4.0, 4.0, 40.0, 24.0),
        color: Color::rgb(64, 128, 255),
        corner_radius: 4.0,
        border: None,
    });

    // Warm-up frame allocates initial persistent buffer(s).
    let _ = renderer
        .render_to_rgba(&plain_scene, Size::new(64.0, 64.0), 1.0)
        .unwrap();
    let allocs_after_warmup = renderer.instance_buffer_alloc_count();
    assert!(allocs_after_warmup >= 1);

    // 10 steady frames must incur ZERO additional GPU buffer allocations.
    for _ in 0..10 {
        let _ = renderer
            .render_to_rgba(&plain_scene, Size::new(64.0, 64.0), 1.0)
            .unwrap();
    }
    assert_eq!(renderer.instance_buffer_alloc_count(), allocs_after_warmup);

    // Render one frame with an offscreen opacity group layer.
    let mut layer_scene = RenderScene::new();
    layer_scene.add_draw_call(DrawCall::PushLayer {
        rect: Rect::new(8.0, 8.0, 40.0, 40.0),
        opacity: 0.5,
        backdrop_blur: 0.0,
        corner_radius: 4.0,
    });
    layer_scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(8.0, 8.0, 40.0, 40.0),
        color: Color::rgb(255, 0, 0),
        corner_radius: 0.0,
        border: None,
    });
    layer_scene.add_draw_call(DrawCall::PopLayer);

    let _ = renderer
        .render_to_rgba(&layer_scene, Size::new(64.0, 64.0), 1.0)
        .unwrap();
    assert_eq!(renderer.active_layer_slot_count(), 1);

    // After 62 frames without offscreen layers, the idle layer slot is automatically reclaimed.
    for _ in 0..62 {
        let _ = renderer
            .render_to_rgba(&plain_scene, Size::new(64.0, 64.0), 1.0)
            .unwrap();
    }
    assert_eq!(renderer.active_layer_slot_count(), 0);
}
