//! POC-3 #03 集成测试：HiDPI 倍率缩放与 ADR-004 Surface 生命周期恢复状态机。

use ironside_core::geometry::{Rect, Size};
use ironside_core::scene::{Color, DrawCall, RenderScene};
use ironside_render_gpu::{GpuRenderer, SurfaceLifecycle, SurfaceState};

#[test]
fn hidpi_scale_factor_doubles_physical_dimensions_and_scales_geometry_accurately() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 20.0, 40.0, 30.0),
        color: Color::rgb(40, 160, 240),
        corner_radius: 0.0,
        border: None,
    });

    let logical = Size::new(100.0, 80.0);
    let frame_1x = renderer
        .render_to_rgba(&scene, logical, 1.0)
        .expect("1x render");
    let frame_2x = renderer
        .render_to_rgba(&scene, logical, 2.0)
        .expect("2x render");

    assert_eq!((frame_1x.width, frame_1x.height), (100, 80));
    assert_eq!((frame_2x.width, frame_2x.height), (200, 160));

    // 在 2x 下逻辑矩形 [10..50, 20..50] 映射为物理 [20..100, 40..100]
    assert_eq!(frame_2x.pixel(15, 45), [0, 0, 0, 0]);
    assert_eq!(frame_2x.pixel(60, 70), [40, 160, 240, 255]);
    assert_eq!(frame_2x.pixel(95, 95), [40, 160, 240, 255]);
    assert_eq!(frame_2x.pixel(105, 70), [0, 0, 0, 0]);
}

#[test]
fn surface_lifecycle_handles_resize_lost_pause_and_resume_transitions() {
    let mut lc = SurfaceLifecycle::new(Size::new(800.0, 600.0), 2.0);
    assert_eq!(lc.state(), SurfaceState::Ready);
    assert_eq!(lc.physical_size(), Some((1600, 1200)));
    assert!(lc.needs_full_redraw());

    lc.mark_rendered();
    assert!(!lc.needs_full_redraw());

    // Resize: Ready -> Resizing -> Ready + full redraw
    lc.begin_resize(Size::new(640.0, 480.0), 1.5);
    assert_eq!(lc.state(), SurfaceState::Resizing);
    assert_eq!(lc.physical_size(), Some((960, 720)));
    lc.finish_reconfigure();
    assert_eq!(lc.state(), SurfaceState::Ready);
    assert!(lc.needs_full_redraw());
    assert_eq!(lc.rebuild_count(), 1);
    lc.mark_rendered();

    // Surface Lost: Ready -> Lost -> Ready + full redraw
    lc.mark_lost();
    assert_eq!(lc.state(), SurfaceState::Lost);
    assert!(lc.needs_full_redraw());
    lc.finish_reconfigure();
    assert_eq!(lc.state(), SurfaceState::Ready);
    assert!(lc.needs_full_redraw());
    assert_eq!(lc.rebuild_count(), 2);
    lc.mark_rendered();

    // Zero-size minimize enters Paused safely, then resumes cleanly
    lc.begin_resize(Size::new(0.0, 0.0), 2.0);
    assert_eq!(lc.state(), SurfaceState::Paused);
    assert_eq!(lc.physical_size(), None);

    lc.begin_resume(Size::new(800.0, 600.0), 2.0);
    lc.finish_reconfigure();
    assert_eq!(lc.state(), SurfaceState::Ready);
    assert!(lc.needs_full_redraw());
    assert_eq!(lc.rebuild_count(), 3);
}

#[test]
fn paused_renderer_skips_surface_submission_without_error() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    renderer.pause();
    assert_eq!(renderer.surface_lifecycle().state(), SurfaceState::Paused);
    let submitted = renderer
        .render_to_surface(&RenderScene::new())
        .expect("paused skip succeeds");
    assert!(!submitted);

    renderer.resume(Size::new(300.0, 200.0), 2.0);
    assert_eq!(renderer.surface_lifecycle().state(), SurfaceState::Ready);
    assert_eq!(
        renderer.surface_lifecycle().physical_size(),
        Some((600, 400))
    );
    assert!(renderer.surface_lifecycle().needs_full_redraw());
}
