use super::*;

#[test]
fn yuv_frame_participates_in_rounded_push_clip_and_push_layer_group_opacity() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let video_id = ImageId::new(600);
    let bg_rgb = [240u8, 220, 40];
    let video_rgb = [30u8, 80, 235];

    let (y10, uv10) = encode_solid_p010(
        32,
        32,
        video_rgb,
        YuvColorSpace::Bt2020,
        YuvColorRange::Limited,
    );
    renderer
        .upload_yuv_frame(
            video_id,
            YuvFrameDescriptor::p010(32, 32, YuvColorSpace::Bt2020, YuvColorRange::Limited)
                .with_platform(ExternalTexturePlatform::MacOsIosSurface),
            &y10,
            &uv10,
            ExternalTextureReleaseGuard::noop(),
        )
        .expect("upload p010 video");

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 120.0, 120.0),
        color: Color::rgb(bg_rgb[0], bg_rgb[1], bg_rgb[2]),
        corner_radius: 0.0,
        border: None,
    });

    let clip_idx = scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(10.0, 10.0, 100.0, 100.0),
        corner_radius: 0.0,
    }));
    scene.set_corner_radii(
        clip_idx,
        CornerRadii {
            top_left: 28.0,
            top_right: 0.0,
            bottom_right: 28.0,
            bottom_left: 0.0,
        },
    );
    scene.add_draw_call(DrawCall::PushLayer {
        rect: Rect::new(10.0, 10.0, 100.0, 100.0),
        opacity: 0.5,
        backdrop_blur: 0.0,
        corner_radius: 0.0,
    });
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(10.0, 10.0, 100.0, 100.0),
        image_id: video_id,
        alt_text: None,
    });
    scene.add_draw_call(DrawCall::PopLayer);
    scene.add_draw_call(DrawCall::PopClip);

    let frame = renderer
        .render_to_rgba(&scene, Size::new(120.0, 120.0), 1.0)
        .expect("render clipped translucent yuv");

    // Expected linear-light 50/50 blend of video over yellow background.
    let expected_blend = [
        linear_to_srgb_u8(
            0.5 * srgb_u8_to_linear(video_rgb[0]) + 0.5 * srgb_u8_to_linear(bg_rgb[0]),
        ),
        linear_to_srgb_u8(
            0.5 * srgb_u8_to_linear(video_rgb[1]) + 0.5 * srgb_u8_to_linear(bg_rgb[1]),
        ),
        linear_to_srgb_u8(
            0.5 * srgb_u8_to_linear(video_rgb[2]) + 0.5 * srgb_u8_to_linear(bg_rgb[2]),
        ),
        255,
    ];

    assert_rgba_near(
        frame.pixel(60, 60),
        expected_blend,
        4,
        "center 50% linear blend",
    );
    assert_rgba_near(
        frame.pixel(12, 12),
        [bg_rgb[0], bg_rgb[1], bg_rgb[2], 255],
        2,
        "rounded top-left corner clipped to background",
    );
    assert_rgba_near(
        frame.pixel(107, 107),
        [bg_rgb[0], bg_rgb[1], bg_rgb[2], 255],
        2,
        "rounded bottom-right corner clipped to background",
    );
    assert_rgba_near(
        frame.pixel(107, 12),
        expected_blend,
        4,
        "sharp top-right corner blended",
    );
    assert_rgba_near(
        frame.pixel(12, 107),
        expected_blend,
        4,
        "sharp bottom-left corner blended",
    );
}

#[test]
fn non_apple_hardware_platforms_report_explicit_upload_fallback_for_rgba_and_yuv() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let cases = [
        (
            ExternalTexturePlatform::LinuxDmaBuf,
            42u64,
            u64::MAX,
            [230u8, 60, 45, 255],
        ),
        (
            ExternalTexturePlatform::WindowsDxgiShared,
            0x1234u64,
            u64::MAX,
            [40u8, 195, 95, 255],
        ),
        (
            ExternalTexturePlatform::AndroidHardwareBuffer,
            0x2000u64,
            0x2003u64,
            [50u8, 120, 235, 255],
        ),
        (
            ExternalTexturePlatform::HarmonyOsNativeBuffer,
            0x4000u64,
            0x4005u64,
            [235u8, 175, 45, 255],
        ),
    ];

    for (idx, (platform, valid_handle, invalid_handle, rgba_color)) in cases.into_iter().enumerate()
    {
        assert_eq!(
            platform.zero_copy_tier(),
            ExternalTextureZeroCopyTier::ExplicitUploadFallback
        );
        assert!(!platform.supports_verified_zero_copy_on_current_target());
        assert_eq!(
            platform.static_fallback_reason(),
            Some(ExternalTextureFallbackReason::PlatformUploadFallbackOnly(
                platform
            ))
        );

        let id = ImageId::new(700 + idx as u64);
        let mut scene = RenderScene::new();
        scene.add_draw_call(DrawCall::Image {
            rect: Rect::new(0.0, 0.0, 32.0, 32.0),
            image_id: id,
            alt_text: None,
        });

        // 1. Valid native handle + RGBA8 fallback reports explicit PlatformUploadFallbackOnly and renders pixels.
        let rgba_rel = Arc::new(AtomicUsize::new(0));
        let rgba_rel_c = Arc::clone(&rgba_rel);
        let handle = ExternalTextureHandle::from_native(
            platform,
            16,
            16,
            valid_handle,
            ExternalTextureReleaseGuard::new(move || {
                rgba_rel_c.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .expect("valid external RGBA handle");
        let rgba_buf = solid_rgba(16, 16, rgba_color);
        let rgba_mode = renderer
            .import_external_texture(id, handle, Some(&rgba_buf))
            .expect("explicit RGBA8 upload fallback succeeds");
        assert_eq!(
            rgba_mode,
            ExternalTextureImportMode::UploadFallback(
                ExternalTextureFallbackReason::PlatformUploadFallbackOnly(platform)
            )
        );
        assert!(rgba_mode.is_upload_fallback());
        assert!(!rgba_mode.is_zero_copy());

        let frame = renderer
            .render_to_rgba(&scene, Size::new(32.0, 32.0), 1.0)
            .expect("render RGBA fallback");
        assert_rgba_near(
            frame.pixel(16, 16),
            rgba_color,
            2,
            &format!("{platform:?} RGBA explicit fallback pixel"),
        );
        assert!(renderer.remove_external_texture(id));
        renderer.poll_gpu_callbacks().expect("poll RGBA callbacks");
        assert_eq!(rgba_rel.load(Ordering::SeqCst), 1);

        // 2. Valid native handle without fallback returns diagnostic Err (never silent None/Ok) and releases once.
        let err_rel = Arc::new(AtomicUsize::new(0));
        let err_rel_c = Arc::clone(&err_rel);
        let no_fb_handle = ExternalTextureHandle::from_native(
            platform,
            16,
            16,
            valid_handle,
            ExternalTextureReleaseGuard::new(move || {
                err_rel_c.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .expect("valid handle without fallback");
        let err = renderer
            .import_external_texture(id, no_fb_handle, None)
            .expect_err("non-Apple platform without fallback must return explicit Err");
        let msg = err.to_string();
        assert!(
            msg.contains("ExplicitUploadFallback") && msg.contains(&format!("{platform:?}")),
            "expected explicit fallback tier and platform in error, got: {msg}"
        );
        assert_eq!(err_rel.load(Ordering::SeqCst), 1);

        // 3. Malformed native handle reports InvalidNativeHandle fallback reason explicitly.
        let bad_rel = Arc::new(AtomicUsize::new(0));
        let bad_rel_c = Arc::clone(&bad_rel);
        let bad_handle = ExternalTextureHandle::from_native(
            platform,
            16,
            16,
            invalid_handle,
            ExternalTextureReleaseGuard::new(move || {
                bad_rel_c.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .expect("descriptor with invalid native handle");
        let bad_mode = renderer
            .import_external_texture(id, bad_handle, Some(&rgba_buf))
            .expect("fallback succeeds for malformed handle");
        assert_eq!(
            bad_mode,
            ExternalTextureImportMode::UploadFallback(
                ExternalTextureFallbackReason::InvalidNativeHandle(platform)
            )
        );
        assert!(renderer.remove_external_texture(id));
        assert_eq!(bad_rel.load(Ordering::SeqCst), 1);

        // 4. Dual-plane NV12 YUV handle + fallback planes reports explicit PlatformUploadFallbackOnly.
        let yuv_rgb = [rgba_color[0], rgba_color[1], rgba_color[2]];
        let (y_plane, uv_plane) = encode_solid_nv12(
            16,
            16,
            yuv_rgb,
            YuvColorSpace::Bt709,
            YuvColorRange::Limited,
        );
        let yuv_desc =
            YuvFrameDescriptor::nv12(16, 16, YuvColorSpace::Bt709, YuvColorRange::Limited)
                .with_platform(platform);
        let yuv_rel = Arc::new(AtomicUsize::new(0));
        let yuv_rel_c = Arc::clone(&yuv_rel);
        let yuv_handle = ExternalTextureHandle::from_native(
            platform,
            16,
            16,
            valid_handle,
            ExternalTextureReleaseGuard::new(move || {
                yuv_rel_c.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .expect("valid external YUV handle");
        let yuv_mode = renderer
            .import_external_yuv_texture(id, yuv_desc, yuv_handle, Some((&y_plane, &uv_plane)))
            .expect("explicit YUV upload fallback succeeds");
        assert_eq!(
            yuv_mode,
            ExternalTextureImportMode::UploadFallback(
                ExternalTextureFallbackReason::PlatformUploadFallbackOnly(platform)
            )
        );
        let yuv_frame = renderer
            .render_to_rgba(&scene, Size::new(32.0, 32.0), 1.0)
            .expect("render YUV fallback");
        assert_rgba_near(
            yuv_frame.pixel(16, 16),
            rgba_color,
            4,
            &format!("{platform:?} NV12 explicit fallback pixel"),
        );
        assert!(renderer.remove_external_texture(id));
        renderer.poll_gpu_callbacks().expect("poll YUV callbacks");
        assert_eq!(yuv_rel.load(Ordering::SeqCst), 1);

        // 5. Dual-plane YUV handle without fallback planes returns explicit Err and releases once.
        let yuv_err_rel = Arc::new(AtomicUsize::new(0));
        let yuv_err_rel_c = Arc::clone(&yuv_err_rel);
        let yuv_no_fb_handle = ExternalTextureHandle::from_native(
            platform,
            16,
            16,
            valid_handle,
            ExternalTextureReleaseGuard::new(move || {
                yuv_err_rel_c.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .expect("valid external YUV handle without fallback");
        let yuv_err = renderer
            .import_external_yuv_texture(id, yuv_desc, yuv_no_fb_handle, None)
            .expect_err("non-Apple YUV without fallback planes must return explicit Err");
        let yuv_msg = yuv_err.to_string();
        assert!(
            yuv_msg.contains("ExplicitUploadFallback")
                && yuv_msg.contains(&format!("{platform:?}")),
            "expected explicit YUV fallback tier and platform in error, got: {yuv_msg}"
        );
        assert_eq!(yuv_err_rel.load(Ordering::SeqCst), 1);
    }
}
