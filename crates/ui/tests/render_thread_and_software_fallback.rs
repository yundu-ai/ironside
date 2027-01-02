//! Cross-backend GPU vs CPU `SoftwareRenderer` golden pixel parity, automatic GPU-unavailable /
//! `DeviceLost` fallback, and software-fallback media frame rendering (ADR-0029 & ADR-0031).

use std::sync::Arc;

use ironside_core::agent::Actor;
use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::{Clip, DrawCall, ImageId, PathOp, RenderScene};
use ironside_core::semantic::{
    MediaMetadata, MediaPlaybackState, MediaProvider, SemanticKey, VectorColor, VectorGraphicData,
    VectorPrimitive,
};
use ironside_core::style::{Border, BorderStyle, Color, CornerRadii, LinearGradient};
use ironside_engine::media::SyntheticMediaProvider;
use ironside_kernel::{AgentKernel, KernelHandle};
use ironside_render_gpu::GpuRenderer;
use ironside_render_software::SoftwareRenderer;
use ironside_ui::app_controller::{AppController, RenderBackendKind};
use ironside_ui::todo_app::{TodoKernelApp, todo_view_overrides};
use ironside_widget::semantic_surface::SemanticRenderMetrics;

fn build_parity_scene() -> RenderScene {
    let mut scene = RenderScene::new();
    // Solid dark canvas
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 200.0, 140.0),
        color: Color::rgb(24, 30, 42),
        corner_radius: 0.0,
        border: None,
    });
    // Rounded card with border
    let card_idx = scene.draw_calls.len();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(12.0, 12.0, 80.0, 50.0),
        color: Color::rgb(46, 98, 180),
        corner_radius: 8.0,
        border: Some(Border {
            width: 2.0,
            color: Color::rgb(210, 230, 255),
            style: BorderStyle::Solid,
        }),
    });
    scene.set_corner_radii(card_idx, CornerRadii::uniform(8.0));

    // Linear horizontal gradient
    scene.add_draw_call(DrawCall::GradientRect {
        rect: Rect::new(104.0, 12.0, 84.0, 50.0),
        gradient: LinearGradient {
            angle_deg: 90.0,
            start: Color::rgb(220, 60, 60),
            end: Color::rgb(60, 200, 120),
        },
        corner_radius: 0.0,
    });

    // Clipped image
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(12.0, 74.0, 50.0, 50.0),
        corner_radius: 10.0,
    }));
    scene.add_draw_call(DrawCall::Image {
        image_id: ImageId(42),
        rect: Rect::new(12.0, 74.0, 50.0, 50.0),
        alt_text: None,
    });
    scene.add_draw_call(DrawCall::PopClip);

    // Filled vector path + VectorGraphic
    let p_idx = scene.draw_calls.len();
    scene.add_draw_call(DrawCall::Path {
        path: vec![
            PathOp::MoveTo(Point::new(76.0, 78.0)),
            PathOp::LineTo(Point::new(124.0, 78.0)),
            PathOp::LineTo(Point::new(124.0, 120.0)),
            PathOp::LineTo(Point::new(76.0, 120.0)),
            PathOp::ClosePath,
        ],
        color: Color::rgba(0, 0, 0, 0),
        stroke_width: 0.0,
    });
    scene.set_path_fill(p_idx, Color::rgb(240, 190, 40));

    let vg = Arc::new(VectorGraphicData {
        title: "Indicator".into(),
        description: None,
        view_box: [0.0, 0.0, 40.0, 40.0],
        primitives: vec![VectorPrimitive::Rect {
            x: 4.0,
            y: 4.0,
            width: 32.0,
            height: 32.0,
            rx: Some(0.0),
            ry: Some(0.0),
            fill: Some(VectorColor::fixed(Color::rgb(180, 60, 220))),
            stroke: None,
            stroke_width: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            label: None,
        }],
    });
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(138.0, 74.0, 48.0, 48.0),
        data: vg,
        current_color: Color::white(),
    });
    scene
}

fn assert_pixel_close(label: &str, gpu: [u8; 4], sw: [u8; 4], tol: i32) {
    for c in 0..4 {
        let diff = (i32::from(gpu[c]) - i32::from(sw[c])).abs();
        assert!(
            diff <= tol,
            "{label}: channel {c} GPU={gpu:?} vs Software={sw:?} (diff={diff} > tol={tol})"
        );
    }
}

#[test]
fn gpu_and_cpu_software_renderer_achieve_golden_pixel_parity() {
    let mut gpu = GpuRenderer::new_headless().expect("headless GPU adapter");
    let mut sw = SoftwareRenderer::new();

    let tex = [30u8, 190, 210, 255].repeat(16);
    gpu.upload_rgba_texture(ImageId(42), 4, 4, &tex)
        .expect("gpu upload");
    sw.upload_rgba_texture(ImageId(42), 4, 4, &tex)
        .expect("sw upload");

    let scene = build_parity_scene();
    let vp = Size::new(200.0, 140.0);
    let gpu_frame = gpu.render_to_rgba(&scene, vp, 1.0).expect("gpu render");
    let sw_frame = sw.render_to_rgba(&scene, vp, 1.0).expect("sw render");
    assert_eq!(
        (gpu_frame.width, gpu_frame.height),
        (sw_frame.width, sw_frame.height)
    );

    let sample_at = |pixels: &[u8], x: u32, y: u32| -> [u8; 4] {
        let off = ((y * 200 + x) as usize) * 4;
        [
            pixels[off],
            pixels[off + 1],
            pixels[off + 2],
            pixels[off + 3],
        ]
    };

    // Sample interior regions of every primitive across both backends.
    for (label, x, y, tol) in [
        ("canvas background", 4, 4, 2),
        ("rounded card interior", 50, 36, 3),
        ("gradient left edge", 108, 36, 12),
        ("gradient right edge", 184, 36, 12),
        ("clipped image center", 36, 98, 3),
        ("clipped image rounded corner outside", 12, 74, 3),
        ("vector path yellow square", 100, 98, 3),
        ("vector graphic purple square", 162, 98, 3),
    ] {
        let gp = sample_at(&gpu_frame.pixels, x, y);
        let sp = sample_at(&sw_frame.pixels, x, y);
        assert_pixel_close(label, gp, sp, tol);
    }
}

#[test]
fn app_controller_falls_back_to_software_renderer_on_gpu_unavailable_and_device_lost() {
    let kernel = AgentKernel::mount(TodoKernelApp::new()).expect("mount todo kernel");
    let handle = KernelHandle::spawn(kernel);
    let mut ctrl = AppController::new();
    ctrl.start_with_kernel(
        handle,
        Actor::human("software-tester"),
        SemanticRenderMetrics::desktop(),
        todo_view_overrides(),
    );

    // 1. Simulated GPU adapter unavailable -> automatic CPU SoftwareRenderer fallback.
    let kind = ctrl
        .attach_headless_or_software_fallback(360, 240, 1.0, true)
        .expect("fallback attach");
    assert_eq!(kind, RenderBackendKind::SoftwareCpu);
    assert_eq!(ctrl.backend_kind(), RenderBackendKind::SoftwareCpu);
    let sw_frame = ctrl
        .render_frame()
        .expect("render via software")
        .expect("non-empty frame");
    assert_eq!((sw_frame.width, sw_frame.height), (360, 240));
    assert!(
        sw_frame.pixels.chunks_exact(4).any(|p| p[3] > 0),
        "software fallback must render visible non-blank pixels"
    );

    // 2. Attach real headless GPU, then simulate unrecoverable DeviceLost -> seamless fallback.
    ctrl.attach_headless_surface(360, 240, 1.0)
        .expect("attach headless GPU");
    assert_eq!(ctrl.backend_kind(), RenderBackendKind::HeadlessGpu);
    ctrl.fallback_to_software_on_device_lost()
        .expect("fallback on device lost");
    assert_eq!(ctrl.backend_kind(), RenderBackendKind::SoftwareCpu);
    let recovered = ctrl
        .render_frame()
        .expect("render after device lost recovery")
        .expect("recovered frame");
    assert_eq!((recovered.width, recovered.height), (360, 240));
    assert!(recovered.pixels.chunks_exact(4).any(|p| p[3] > 0));
}

#[test]
fn software_renderer_falls_back_cleanly_for_rgba8_media_frames() {
    let mut provider = SyntheticMediaProvider::new();
    let key = SemanticKey::new("media/sw-video").unwrap();
    provider
        .open(
            &key,
            MediaMetadata {
                src: "synthetic://sw-fallback".into(),
                playback_state: MediaPlaybackState::Playing,
                current_time_ms: 500,
                duration_ms: Some(5000),
                muted: false,
                volume: 1.0,
                tracks: vec![],
            },
        )
        .expect("open synthetic media");
    let frame = provider
        .poll_video_frame(&key)
        .expect("poll")
        .expect("video frame");

    let mut sw = SoftwareRenderer::new();
    sw.upload_rgba_texture(ImageId(99), frame.width, frame.height, &frame.rgba)
        .expect("upload media RGBA8 frame to SoftwareRenderer");
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Image {
        image_id: ImageId(99),
        rect: Rect::new(0.0, 0.0, 160.0, 90.0),
        alt_text: None,
    });
    let out = sw
        .render_to_rgba(&scene, Size::new(160.0, 90.0), 1.0)
        .expect("software render video frame");
    assert_eq!((out.width, out.height), (160, 90));
    assert!(
        out.pixels
            .chunks_exact(4)
            .any(|p| p[3] == 255 && (p[0] > 0 || p[1] > 0 || p[2] > 0))
    );
}
