use super::*;

#[test]
fn external_texture_release_guard_fires_exact_once_with_rgba8_fallback() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let id = ImageId::new(400);

    // 1. Automatic RGBA8 fallback + render + repeated draw + removal fires release exact-once.
    let release_count_1 = Arc::new(AtomicUsize::new(0));
    let c1 = Arc::clone(&release_count_1);
    let handle1 = ExternalTextureHandle::new(
        ExternalTexturePlatform::current_native(),
        16,
        16,
        0,
        ExternalTextureReleaseGuard::from_arc(Arc::new(move || {
            c1.fetch_add(1, Ordering::SeqCst);
        })),
    )
    .expect("valid external handle");

    let cyan = solid_rgba(16, 16, [40, 210, 230, 255]);
    let mode = renderer
        .import_external_rgba_texture(id, handle1, Some(&cyan))
        .expect("explicit RGBA8 upload fallback succeeds");
    assert_eq!(
        mode,
        ExternalTextureImportMode::UploadFallback(ExternalTextureFallbackReason::NullNativeHandle)
    );
    assert!(mode.is_upload_fallback());
    assert!(!mode.is_zero_copy());
    assert_eq!(
        mode.tier(),
        ExternalTextureZeroCopyTier::ExplicitUploadFallback
    );

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(8.0, 8.0, 48.0, 48.0),
        image_id: id,
        alt_text: None,
    });

    let frame_a = renderer
        .render_to_rgba(&scene, Size::new(64.0, 64.0), 1.0)
        .expect("render external fallback");
    assert_rgba_near(frame_a.pixel(32, 32), [40, 210, 230, 255], 2, "cyan rgba");
    assert_eq!(
        release_count_1.load(Ordering::SeqCst),
        0,
        "handle must stay retained while mounted in renderer"
    );

    // Second render of the same paused frame remains valid and does not release early.
    let frame_b = renderer
        .render_to_rgba(&scene, Size::new(64.0, 64.0), 1.0)
        .expect("second render");
    assert_rgba_near(
        frame_b.pixel(32, 32),
        [40, 210, 230, 255],
        2,
        "paused frame",
    );
    assert_eq!(release_count_1.load(Ordering::SeqCst), 0);

    assert!(renderer.remove_external_texture(id));
    assert_eq!(release_count_1.load(Ordering::SeqCst), 1);
    assert!(!renderer.remove_external_texture(id));
    assert_eq!(release_count_1.load(Ordering::SeqCst), 1);

    // 2. Non-blocking GPU submission + immediate removal + poll drains exact-once via on_submitted_work_done.
    let release_count_2 = Arc::new(AtomicUsize::new(0));
    let c2 = Arc::clone(&release_count_2);
    let handle2 = ExternalTextureHandle::headless_simulated(
        16,
        16,
        ExternalTextureReleaseGuard::new(move || {
            c2.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .expect("simulated handle");
    let mode2 = renderer
        .import_external_rgba_texture(id, handle2, Some(&cyan))
        .expect("import 2");
    assert_eq!(
        mode2,
        ExternalTextureImportMode::UploadFallback(
            ExternalTextureFallbackReason::HeadlessSimulatedHandle
        )
    );
    renderer
        .submit_headless_frame(&scene, Size::new(64.0, 64.0), 1.0)
        .expect("async submit");
    assert!(renderer.remove_external_texture(id));
    renderer.poll_gpu_callbacks().expect("poll gpu done");
    assert_eq!(release_count_2.load(Ordering::SeqCst), 1);

    // 3. Early removal before any GPU submission still fires exact-once via Drop.
    let release_count_3 = Arc::new(AtomicUsize::new(0));
    let c3 = Arc::clone(&release_count_3);
    let handle3 = ExternalTextureHandle::headless_simulated(
        8,
        8,
        ExternalTextureReleaseGuard::new(move || {
            c3.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .expect("handle 3");
    let mode3 = renderer
        .import_external_rgba_texture(id, handle3, Some(&solid_rgba(8, 8, [10, 20, 30, 255])))
        .expect("import 3");
    assert_eq!(
        mode3,
        ExternalTextureImportMode::UploadFallback(
            ExternalTextureFallbackReason::HeadlessSimulatedHandle
        )
    );
    assert!(renderer.remove_external_texture(id));
    assert_eq!(release_count_3.load(Ordering::SeqCst), 1);

    // 4. Missing fallback when zero-copy HAL is unavailable returns Err AND fires release exact-once.
    let release_count_4 = Arc::new(AtomicUsize::new(0));
    let c4 = Arc::clone(&release_count_4);
    let handle4 = ExternalTextureHandle::headless_simulated(
        8,
        8,
        ExternalTextureReleaseGuard::new(move || {
            c4.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .expect("handle 4");
    let err4 = renderer
        .import_external_rgba_texture(id, handle4, None)
        .expect_err("simulated handle without fallback must return explicit Err");
    let err4_msg = err4.to_string();
    assert!(
        err4_msg.contains("ExplicitUploadFallback") && err4_msg.contains("headless simulated"),
        "expected explicit upload fallback diagnostics, got: {err4_msg}"
    );
    assert_eq!(release_count_4.load(Ordering::SeqCst), 1);

    // 5. Replacing a YUV video frame releases the old frame exact-once; dropping renderer releases the active frame.
    let yuv_rel_a = Arc::new(AtomicUsize::new(0));
    let yuv_rel_b = Arc::new(AtomicUsize::new(0));
    let desc = YuvFrameDescriptor::nv12(16, 16, YuvColorSpace::Bt709, YuvColorRange::Limited);
    let (y_a, uv_a) = encode_solid_nv12(
        16,
        16,
        [200, 80, 40],
        YuvColorSpace::Bt709,
        YuvColorRange::Limited,
    );
    let ra = Arc::clone(&yuv_rel_a);
    renderer
        .upload_yuv_frame(
            id,
            desc,
            &y_a,
            &uv_a,
            ExternalTextureReleaseGuard::new(move || {
                ra.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .expect("upload yuv frame A");
    let _ = renderer
        .render_to_rgba(&scene, Size::new(64.0, 64.0), 1.0)
        .expect("render yuv A");
    assert_eq!(yuv_rel_a.load(Ordering::SeqCst), 0);

    let (y_b, uv_b) = encode_solid_nv12(
        16,
        16,
        [40, 200, 90],
        YuvColorSpace::Bt709,
        YuvColorRange::Limited,
    );
    let rb = Arc::clone(&yuv_rel_b);
    renderer
        .upload_yuv_frame(
            id,
            desc,
            &y_b,
            &uv_b,
            ExternalTextureReleaseGuard::new(move || {
                rb.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .expect("upload yuv frame B");
    assert_eq!(yuv_rel_a.load(Ordering::SeqCst), 1);
    assert_eq!(yuv_rel_b.load(Ordering::SeqCst), 0);

    drop(renderer);
    assert_eq!(yuv_rel_a.load(Ordering::SeqCst), 1);
    assert_eq!(yuv_rel_b.load(Ordering::SeqCst), 1);
}

#[test]
fn yuv_nv12_and_p010_bt709_and_bt2020_pixel_accuracy_within_tolerance() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let id = ImageId::new(500);
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, 64.0, 64.0),
        image_id: id,
        alt_text: None,
    });

    let test_colors: [[u8; 3]; 5] = [
        [220, 70, 40],
        [45, 200, 95],
        [50, 110, 235],
        [128, 128, 128],
        [240, 225, 190],
    ];

    for color_space in [YuvColorSpace::Bt709, YuvColorSpace::Bt2020] {
        for range in [YuvColorRange::Limited, YuvColorRange::Full] {
            for rgb in test_colors {
                // NV12 8-bit check (±3 tolerance covering 8-bit limited-range quantization).
                let nv12_desc = YuvFrameDescriptor::nv12(32, 32, color_space, range);
                let (y, uv) = encode_solid_nv12(32, 32, rgb, color_space, range);
                renderer
                    .upload_yuv_frame(id, nv12_desc, &y, &uv, ExternalTextureReleaseGuard::noop())
                    .expect("upload nv12");
                let frame = renderer
                    .render_to_rgba(&scene, Size::new(64.0, 64.0), 1.0)
                    .expect("render nv12");
                assert_rgba_near(
                    frame.pixel(32, 32),
                    [rgb[0], rgb[1], rgb[2], 255],
                    3,
                    &format!("NV12 {color_space:?} {range:?} {rgb:?}"),
                );

                // P010 10-bit check (±2 tolerance thanks to 10-bit precision).
                let p010_desc = YuvFrameDescriptor::p010(32, 32, color_space, range);
                let (y10, uv10) = encode_solid_p010(32, 32, rgb, color_space, range);
                renderer
                    .upload_yuv_frame(
                        id,
                        p010_desc,
                        &y10,
                        &uv10,
                        ExternalTextureReleaseGuard::noop(),
                    )
                    .expect("upload p010");
                let frame10 = renderer
                    .render_to_rgba(&scene, Size::new(64.0, 64.0), 1.0)
                    .expect("render p010");
                assert_rgba_near(
                    frame10.pixel(32, 32),
                    [rgb[0], rgb[1], rgb[2], 255],
                    2,
                    &format!("P010 {color_space:?} {range:?} {rgb:?}"),
                );
            }
        }
    }

    // Confirm BT.709 and BT.2020 matrices produce genuinely distinct RGB for identical raw YUV.
    let (raw_y, raw_uv) = encode_solid_p010(
        16,
        16,
        [230, 60, 30],
        YuvColorSpace::Bt709,
        YuvColorRange::Limited,
    );
    renderer
        .upload_yuv_frame(
            id,
            YuvFrameDescriptor::p010(16, 16, YuvColorSpace::Bt709, YuvColorRange::Limited),
            &raw_y,
            &raw_uv,
            ExternalTextureReleaseGuard::noop(),
        )
        .expect("upload as bt709");
    let px_709 = renderer
        .render_to_rgba(&scene, Size::new(64.0, 64.0), 1.0)
        .expect("render bt709")
        .pixel(32, 32);

    renderer
        .upload_yuv_frame(
            id,
            YuvFrameDescriptor::p010(16, 16, YuvColorSpace::Bt2020, YuvColorRange::Limited),
            &raw_y,
            &raw_uv,
            ExternalTextureReleaseGuard::noop(),
        )
        .expect("upload as bt2020");
    let px_2020 = renderer
        .render_to_rgba(&scene, Size::new(64.0, 64.0), 1.0)
        .expect("render bt2020")
        .pixel(32, 32);

    assert_ne!(
        px_709, px_2020,
        "BT.709 and BT.2020 shader matrices must produce distinct outputs"
    );
}
