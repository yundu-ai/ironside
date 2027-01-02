use super::*;

#[test]
fn macos_metal_zero_copy_bgra8_iosurface_pixel_readback_and_exact_once_release() {
    let mut gpu = GpuRenderer::new_headless().expect("macOS Metal headless GPU");
    let id = ImageId::new(900);
    let (w, h) = (64u32, 64u32);

    // Fill BGRA8 IOSurface: left half pure red (B=0,G=0,R=255,A=255), right half pure green.
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for _y in 0..h {
        for x in 0..w {
            if x < w / 2 {
                bgra.extend_from_slice(&[0, 0, 255, 255]);
            } else {
                bgra.extend_from_slice(&[0, 255, 0, 255]);
            }
        }
    }
    let raw_surface = ExternalTexturePlatform::create_macos_iosurface_bgra8(w, h, &bgra)
        .expect("real IOSurfaceCreate BGRA8");
    assert_ne!(raw_surface, 0);

    let release_count = Arc::new(AtomicUsize::new(0));
    let count_clone = Arc::clone(&release_count);
    let guard = ExternalTextureReleaseGuard::new(move || {
        count_clone.fetch_add(1, Ordering::SeqCst);
        ExternalTexturePlatform::release_macos_iosurface(raw_surface);
    });

    let handle = ExternalTextureHandle::from_native(
        ExternalTexturePlatform::MacOsIosSurface,
        w,
        h,
        raw_surface,
        guard,
    )
    .expect("valid MacOsIosSurface handle");
    assert_eq!(handle.native_handle(), raw_surface);
    assert_eq!(
        handle.zero_copy_tier(),
        ExternalTextureZeroCopyTier::VerifiedZeroCopy
    );

    // Intentionally pass `None` for fallback RGBA8 to prove zero CPU fallback upload occurs.
    let mode = gpu
        .import_external_texture(id, handle, None)
        .expect("zero-copy Metal IOSurface import succeeds without fallback");
    assert_eq!(mode, ExternalTextureImportMode::ZeroCopyHardware);
    assert!(mode.is_zero_copy());
    assert!(!mode.is_upload_fallback());
    assert_eq!(mode.tier(), ExternalTextureZeroCopyTier::VerifiedZeroCopy);
    assert_eq!(mode.fallback_reason(), None);

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, w as f32, h as f32),
        image_id: id,
        alt_text: None,
    });

    let frame = gpu
        .render_to_rgba(&scene, Size::new(w as f32, h as f32), 1.0)
        .expect("render zero-copy BGRA8 IOSurface on Metal GPU");

    for (x, y) in [(8, 8), (16, 32), (24, 56)] {
        assert_rgba_near(
            frame.pixel(x, y),
            [255, 0, 0, 255],
            2,
            &format!("left half red pixel ({x},{y})"),
        );
    }
    for (x, y) in [(40, 8), (48, 32), (56, 56)] {
        assert_rgba_near(
            frame.pixel(x, y),
            [0, 255, 0, 255],
            2,
            &format!("right half green pixel ({x},{y})"),
        );
    }
    assert_eq!(
        release_count.load(Ordering::SeqCst),
        0,
        "IOSurface must remain retained while resident in GPU texture cache"
    );

    assert!(gpu.remove_external_texture(id));
    gpu.poll_gpu_callbacks().expect("poll Metal GPU callbacks");
    assert_eq!(
        release_count.load(Ordering::SeqCst),
        1,
        "IOSurface release callback must fire strictly once"
    );
}

#[test]
fn macos_metal_zero_copy_rgba8_iosurface_srgb_and_async_submit_release() {
    let mut gpu = GpuRenderer::new_headless().expect("macOS Metal headless GPU");
    let id = ImageId::new(901);
    let (w, h) = (64u32, 64u32);
    let midtone = [220u8, 128, 40, 255];

    let rgba = solid_rgba(w, h, midtone);
    let raw_surface = ExternalTexturePlatform::create_macos_iosurface_rgba8(w, h, &rgba)
        .expect("real IOSurfaceCreate RGBA8");

    let release_count = Arc::new(AtomicUsize::new(0));
    let count_clone = Arc::clone(&release_count);
    let handle = ExternalTextureHandle::from_native(
        ExternalTexturePlatform::MacOsIosSurface,
        w,
        h,
        raw_surface,
        ExternalTextureReleaseGuard::new(move || {
            count_clone.fetch_add(1, Ordering::SeqCst);
            ExternalTexturePlatform::release_macos_iosurface(raw_surface);
        }),
    )
    .expect("valid RGBA8 IOSurface handle");

    let mode = gpu
        .import_external_texture(id, handle, None)
        .expect("zero-copy RGBA8 IOSurface import");
    assert_eq!(mode, ExternalTextureImportMode::ZeroCopyHardware);
    assert!(mode.is_zero_copy());
    assert_eq!(mode.tier(), ExternalTextureZeroCopyTier::VerifiedZeroCopy);

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, w as f32, h as f32),
        image_id: id,
        alt_text: None,
    });

    let frame = gpu
        .render_to_rgba(&scene, Size::new(w as f32, h as f32), 1.0)
        .expect("render RGBA8 IOSurface");
    assert_rgba_near(
        frame.pixel(32, 32),
        midtone,
        2,
        "midtone sRGB RGBA8 IOSurface",
    );

    // Non-blocking submit + immediate remove + poll drains exact-once via on_submitted_work_done.
    gpu.submit_headless_frame(&scene, Size::new(w as f32, h as f32), 1.0)
        .expect("async submit RGBA8 IOSurface");
    assert!(gpu.remove_external_texture(id));
    gpu.poll_gpu_callbacks().expect("poll gpu callbacks");
    assert_eq!(release_count.load(Ordering::SeqCst), 1);
}

fn encode_split_nv12(
    width: u32,
    height: u32,
    left_rgb: [u8; 3],
    right_rgb: [u8; 3],
    color_space: YuvColorSpace,
    range: YuvColorRange,
) -> (Vec<u8>, Vec<u8>) {
    let encode_px = |rgb: [u8; 3]| -> (u8, u8, u8) {
        let (y, cb, cr) = rgb_to_ycbcr_normalized(rgb, color_space);
        match range {
            YuvColorRange::Limited => (
                (16.0 + 219.0 * y).round().clamp(0.0, 255.0) as u8,
                (128.0 + 224.0 * cb).round().clamp(0.0, 255.0) as u8,
                (128.0 + 224.0 * cr).round().clamp(0.0, 255.0) as u8,
            ),
            YuvColorRange::Full => (
                (255.0 * y).round().clamp(0.0, 255.0) as u8,
                (128.0 + 255.0 * cb).round().clamp(0.0, 255.0) as u8,
                (128.0 + 255.0 * cr).round().clamp(0.0, 255.0) as u8,
            ),
        }
    };
    let (ly, lcb, lcr) = encode_px(left_rgb);
    let (ry, rcb, rcr) = encode_px(right_rgb);

    let mut y_plane = Vec::with_capacity((width * height) as usize);
    for _y in 0..height {
        for x in 0..width {
            y_plane.push(if x < width / 2 { ly } else { ry });
        }
    }
    let chroma_w = width.div_ceil(2);
    let chroma_h = height.div_ceil(2);
    let mut uv_plane = Vec::with_capacity((chroma_w * chroma_h * 2) as usize);
    for _y in 0..chroma_h {
        for x in 0..chroma_w {
            if x < chroma_w / 2 {
                uv_plane.extend_from_slice(&[lcb, lcr]);
            } else {
                uv_plane.extend_from_slice(&[rcb, rcr]);
            }
        }
    }
    (y_plane, uv_plane)
}

#[test]
fn macos_metal_zero_copy_nv12_and_p010_iosurface_yuv_pixel_readback() {
    let mut gpu = GpuRenderer::new_headless().expect("macOS Metal headless GPU");
    let id = ImageId::new(902);
    let (w, h) = (64u32, 64u32);
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, w as f32, h as f32),
        image_id: id,
        alt_text: None,
    });

    // 1. Bi-planar NV12 IOSurface (BT.709 Limited) with zero fallback planes.
    let left_red = [220u8, 60, 40];
    let right_blue = [40u8, 110, 235];
    let (y_nv12, uv_nv12) = encode_split_nv12(
        w,
        h,
        left_red,
        right_blue,
        YuvColorSpace::Bt709,
        YuvColorRange::Limited,
    );
    let raw_nv12 =
        ExternalTexturePlatform::create_macos_iosurface_nv12(w, h, false, &y_nv12, &uv_nv12)
            .expect("real bi-planar NV12 IOSurfaceCreate");
    let nv12_rel = Arc::new(AtomicUsize::new(0));
    let nv12_rel_c = Arc::clone(&nv12_rel);
    let nv12_handle = ExternalTextureHandle::from_native(
        ExternalTexturePlatform::MacOsIosSurface,
        w,
        h,
        raw_nv12,
        ExternalTextureReleaseGuard::new(move || {
            nv12_rel_c.fetch_add(1, Ordering::SeqCst);
            ExternalTexturePlatform::release_macos_iosurface(raw_nv12);
        }),
    )
    .expect("valid NV12 IOSurface handle");

    let nv12_desc = YuvFrameDescriptor::nv12(w, h, YuvColorSpace::Bt709, YuvColorRange::Limited)
        .with_platform(ExternalTexturePlatform::MacOsIosSurface);
    let mode_nv12 = gpu
        .import_external_yuv_texture(id, nv12_desc, nv12_handle, None)
        .expect("zero-copy Metal NV12 IOSurface import");
    assert_eq!(mode_nv12, ExternalTextureImportMode::ZeroCopyHardware);
    assert!(mode_nv12.is_zero_copy());
    assert_eq!(
        mode_nv12.tier(),
        ExternalTextureZeroCopyTier::VerifiedZeroCopy
    );

    let nv12_frame = gpu
        .render_to_rgba(&scene, Size::new(w as f32, h as f32), 1.0)
        .expect("render zero-copy NV12 IOSurface");
    assert_rgba_near(
        nv12_frame.pixel(16, 32),
        [left_red[0], left_red[1], left_red[2], 255],
        4,
        "zero-copy NV12 IOSurface left red",
    );
    assert_rgba_near(
        nv12_frame.pixel(48, 32),
        [right_blue[0], right_blue[1], right_blue[2], 255],
        4,
        "zero-copy NV12 IOSurface right blue",
    );
    assert!(gpu.remove_external_texture(id));
    gpu.poll_gpu_callbacks().expect("poll NV12 callbacks");
    assert_eq!(nv12_rel.load(Ordering::SeqCst), 1);

    // 2. Bi-planar P010 10-bit HDR IOSurface (BT.2020 Limited) with zero fallback planes.
    let green = [45u8, 200, 95];
    let (y_p010, uv_p010) =
        encode_solid_p010(w, h, green, YuvColorSpace::Bt2020, YuvColorRange::Limited);
    let raw_p010 =
        ExternalTexturePlatform::create_macos_iosurface_p010(w, h, false, &y_p010, &uv_p010)
            .expect("real bi-planar P010 IOSurfaceCreate");
    let p010_rel = Arc::new(AtomicUsize::new(0));
    let p010_rel_c = Arc::clone(&p010_rel);
    let p010_handle = ExternalTextureHandle::from_native(
        ExternalTexturePlatform::MacOsIosSurface,
        w,
        h,
        raw_p010,
        ExternalTextureReleaseGuard::new(move || {
            p010_rel_c.fetch_add(1, Ordering::SeqCst);
            ExternalTexturePlatform::release_macos_iosurface(raw_p010);
        }),
    )
    .expect("valid P010 IOSurface handle");

    let p010_desc = YuvFrameDescriptor::p010(w, h, YuvColorSpace::Bt2020, YuvColorRange::Limited)
        .with_platform(ExternalTexturePlatform::MacOsIosSurface);
    let mode_p010 = gpu
        .import_external_yuv_texture(id, p010_desc, p010_handle, None)
        .expect("zero-copy Metal P010 IOSurface import");
    assert_eq!(mode_p010, ExternalTextureImportMode::ZeroCopyHardware);
    assert!(mode_p010.is_zero_copy());
    assert_eq!(
        mode_p010.tier(),
        ExternalTextureZeroCopyTier::VerifiedZeroCopy
    );

    let p010_frame = gpu
        .render_to_rgba(&scene, Size::new(w as f32, h as f32), 1.0)
        .expect("render zero-copy P010 IOSurface");
    assert_rgba_near(
        p010_frame.pixel(32, 32),
        [green[0], green[1], green[2], 255],
        3,
        "zero-copy P010 IOSurface BT.2020 green",
    );
    assert!(gpu.remove_external_texture(id));
    gpu.poll_gpu_callbacks().expect("poll P010 callbacks");
    assert_eq!(p010_rel.load(Ordering::SeqCst), 1);
}

#[test]
fn macos_metal_iosurface_invalid_bounds_and_plane_mismatch_report_explicit_fallback_reason() {
    let mut gpu = GpuRenderer::new_headless().expect("macOS Metal headless GPU");
    let id = ImageId::new(903);

    // 1. Backing 16x16 BGRA8 IOSurface requested as 32x16 -> explicit InvalidNativeHandle fallback.
    let bgra = vec![0u8; 16 * 16 * 4];
    let raw_small = ExternalTexturePlatform::create_macos_iosurface_bgra8(16, 16, &bgra)
        .expect("real 16x16 IOSurfaceCreate");
    let rel_1 = Arc::new(AtomicUsize::new(0));
    let rel_1_c = Arc::clone(&rel_1);
    let oversized_handle = ExternalTextureHandle::from_native(
        ExternalTexturePlatform::MacOsIosSurface,
        32,
        16,
        raw_small,
        ExternalTextureReleaseGuard::new(move || {
            rel_1_c.fetch_add(1, Ordering::SeqCst);
            ExternalTexturePlatform::release_macos_iosurface(raw_small);
        }),
    )
    .expect("handle with mismatched bounds");

    let fallback_magenta = solid_rgba(32, 16, [235, 50, 210, 255]);
    let mode = gpu
        .import_external_texture(id, oversized_handle, Some(&fallback_magenta))
        .expect("explicit RGBA8 fallback succeeds for mismatched IOSurface bounds");
    assert_eq!(
        mode,
        ExternalTextureImportMode::UploadFallback(
            ExternalTextureFallbackReason::InvalidNativeHandle(
                ExternalTexturePlatform::MacOsIosSurface
            )
        )
    );
    assert!(mode.is_upload_fallback());

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, 32.0, 16.0),
        image_id: id,
        alt_text: None,
    });
    let frame = gpu
        .render_to_rgba(&scene, Size::new(32.0, 16.0), 1.0)
        .expect("render fallback magenta");
    assert_rgba_near(
        frame.pixel(16, 8),
        [235, 50, 210, 255],
        2,
        "fallback magenta rendered after IOSurface bounds mismatch",
    );
    assert!(gpu.remove_external_texture(id));
    gpu.poll_gpu_callbacks().expect("poll fallback callbacks");
    assert_eq!(rel_1.load(Ordering::SeqCst), 1);

    // 2. Single-plane IOSurface passed to YUV import without fallback planes returns explicit Err
    //    and fires release exact-once.
    let raw_single = ExternalTexturePlatform::create_macos_iosurface_bgra8(16, 16, &bgra)
        .expect("real single-plane IOSurfaceCreate");
    let rel_2 = Arc::new(AtomicUsize::new(0));
    let rel_2_c = Arc::clone(&rel_2);
    let wrong_plane_handle = ExternalTextureHandle::from_native(
        ExternalTexturePlatform::MacOsIosSurface,
        16,
        16,
        raw_single,
        ExternalTextureReleaseGuard::new(move || {
            rel_2_c.fetch_add(1, Ordering::SeqCst);
            ExternalTexturePlatform::release_macos_iosurface(raw_single);
        }),
    )
    .expect("valid single-plane handle");
    let nv12_desc = YuvFrameDescriptor::nv12(16, 16, YuvColorSpace::Bt709, YuvColorRange::Limited)
        .with_platform(ExternalTexturePlatform::MacOsIosSurface);
    let err = gpu
        .import_external_yuv_texture(id, nv12_desc, wrong_plane_handle, None)
        .expect_err("single-plane IOSurface must not silently succeed as YUV without fallback");
    let msg = err.to_string();
    assert!(
        msg.contains("MacOsIosSurface") && msg.contains("validation failed"),
        "expected explicit platform/validation reason in error, got: {msg}"
    );
    assert_eq!(rel_2.load(Ordering::SeqCst), 1);
}
