use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use ironside_core::geometry::{Rect, Size};
use ironside_core::scene::{DrawCall, ImageId, RenderScene};
use ironside_core::style::Color;
use ironside_render_gpu::{
    DEFAULT_TEXTURE_UPLOAD_BUDGET_BYTES, GpuRenderer, PipelineCacheConfig, PipelineCacheStatus,
    RenderFrameSnapshot, RenderThreadHost, RenderThreadStatus, RgbaTextureUpload,
    default_pipeline_cache_dir,
};

fn make_temp_cache_dir(label: &str) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ironside-{label}-{nanos}-{seq}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn solid_rect_scene(color: Color) -> Arc<RenderScene> {
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 120.0, 80.0),
        color,
        corner_radius: 4.0,
        border: None,
    });
    Arc::new(scene)
}

#[test]
fn render_thread_conflates_high_frequency_burst_and_renders_latest_frame() {
    let renderer = GpuRenderer::new_headless().expect("headless GPU");
    let host = RenderThreadHost::spawn(renderer).expect("spawn render thread");

    let burst_count = 160u64;
    for id in 1..=burst_count {
        let color = Color::rgb((id % 250) as u8, 120, 200);
        let snap =
            RenderFrameSnapshot::new(solid_rect_scene(color), Size::new(120.0, 80.0), 1.0, id);
        assert!(host.submit_frame(snap));
    }

    let stats = host.flush_barrier().expect("flush barrier");
    assert_eq!(stats.submitted_frames, burst_count);
    assert!(stats.rendered_frames >= 1);
    assert!(
        stats.dropped_frames > 0,
        "1-slot mailbox must coalesce stale frames under burst load: {stats:?}"
    );
    assert_eq!(
        stats.submitted_frames,
        stats.rendered_frames + stats.dropped_frames
    );
    assert_eq!(stats.last_rendered_frame_id, Some(burst_count));

    let final_stats = host.shutdown_barrier();
    assert_eq!(final_stats.status, RenderThreadStatus::ShutDown);
    assert_eq!(
        final_stats.submitted_frames,
        final_stats.rendered_frames + final_stats.dropped_frames
    );
}

#[test]
fn render_thread_resize_suspend_resume_readback_and_device_lost_barriers() {
    let renderer = GpuRenderer::new_headless().expect("headless GPU");
    let transitions: Arc<Mutex<Vec<RenderThreadStatus>>> = Arc::new(Mutex::new(Vec::new()));
    let transitions_cb = Arc::clone(&transitions);

    let host = RenderThreadHost::spawn_with_status_callback(renderer, move |status| {
        transitions_cb.lock().unwrap().push(status);
    })
    .expect("spawn render thread with callback");

    host.resize_barrier(Size::new(120.0, 80.0), 2.0)
        .expect("resize barrier");

    let blue_snap = RenderFrameSnapshot::new(
        solid_rect_scene(Color::rgb(30, 120, 240)),
        Size::new(120.0, 80.0),
        2.0,
        10,
    );
    let frame = host
        .render_readback_sync(blue_snap)
        .expect("sync readback on render thread");
    assert_eq!((frame.width, frame.height), (240, 160));
    assert_eq!(frame.pixel(120, 80), [30, 120, 240, 255]);

    // Queue frames then immediately suspend & release surface via synchronous barrier.
    for id in 11..=25 {
        let _ = host.submit_frame(RenderFrameSnapshot::new(
            solid_rect_scene(Color::rgb(200, 50, 50)),
            Size::new(120.0, 80.0),
            1.0,
            id,
        ));
    }
    host.suspend_and_release_surface_barrier()
        .expect("suspend barrier");
    assert_eq!(host.stats().status, RenderThreadStatus::Suspended);

    // Submissions while suspended are rejected without queuing.
    assert!(!host.submit_frame(RenderFrameSnapshot::new(
        solid_rect_scene(Color::rgb(0, 255, 0)),
        Size::new(120.0, 80.0),
        1.0,
        26,
    )));

    // Resume restores active rendering.
    host.resume_barrier(Size::new(100.0, 60.0), 1.0)
        .expect("resume barrier");
    assert_eq!(host.stats().status, RenderThreadStatus::Running);

    let green_frame = host
        .render_readback_sync(RenderFrameSnapshot::new(
            solid_rect_scene(Color::rgb(25, 195, 90)),
            Size::new(100.0, 60.0),
            1.0,
            27,
        ))
        .expect("readback after resume");
    assert_eq!(green_frame.pixel(50, 30), [25, 195, 90, 255]);

    // Escalate to DeviceLost and confirm host callback + refusal of further work.
    host.notify_device_lost();
    assert_eq!(host.stats().status, RenderThreadStatus::DeviceLost);
    assert!(!host.submit_frame(RenderFrameSnapshot::new(
        solid_rect_scene(Color::rgb(255, 255, 255)),
        Size::new(100.0, 60.0),
        1.0,
        28,
    )));
    assert!(
        host.render_readback_sync(RenderFrameSnapshot::new(
            solid_rect_scene(Color::rgb(255, 255, 255)),
            Size::new(100.0, 60.0),
            1.0,
            29,
        ))
        .is_err()
    );

    let recorded = transitions.lock().unwrap().clone();
    assert_eq!(
        recorded,
        vec![
            RenderThreadStatus::Suspended,
            RenderThreadStatus::Running,
            RenderThreadStatus::DeviceLost,
        ]
    );

    let final_stats = host.shutdown_barrier();
    assert_eq!(final_stats.status, RenderThreadStatus::DeviceLost);
}

#[test]
fn pipeline_cache_handles_cold_warm_corrupt_recovery_and_version_invalidation() {
    assert!(
        default_pipeline_cache_dir().is_some(),
        "native target must resolve a standard OS cache directory"
    );

    let dir = make_temp_cache_dir("pipeline-cache-e2e");
    let scene = solid_rect_scene(Color::rgb(64, 150, 235));

    // 1. Cold start creates and persists a versioned envelope with magic + CRC32.
    let mut cold = GpuRenderer::new_headless_with_cache(PipelineCacheConfig::with_dir(&dir))
        .expect("cold init");
    let cold_metrics = cold.pipeline_cache_metrics().clone();
    assert_eq!(cold_metrics.status, PipelineCacheStatus::ColdCreated);
    assert!(cold_metrics.persisted_write);
    assert!(cold_metrics.persisted_bytes > 28);
    let cache_path = cold_metrics
        .cache_path
        .clone()
        .expect("cache path resolved");
    assert!(cache_path.is_file());
    let raw_bytes = fs::read(&cache_path).expect("read cold cache");
    assert_eq!(&raw_bytes[0..4], b"IRPC");
    let cold_frame = cold
        .render_to_rgba(&scene, Size::new(64.0, 64.0), 1.0)
        .expect("cold render");
    assert_eq!(cold_frame.pixel(32, 32), [64, 150, 235, 255]);
    drop(cold);

    // 2. Warm start loads existing cache without redundant disk write.
    let mut warm = GpuRenderer::new_headless_with_cache(PipelineCacheConfig::with_dir(&dir))
        .expect("warm init");
    let warm_metrics = warm.pipeline_cache_metrics().clone();
    assert_eq!(warm_metrics.status, PipelineCacheStatus::WarmLoaded);
    assert_eq!(warm_metrics.loaded_bytes, cold_metrics.persisted_bytes);
    assert!(!warm_metrics.persisted_write);
    let warm_frame = warm
        .render_to_rgba(&scene, Size::new(64.0, 64.0), 1.0)
        .expect("warm render");
    assert_eq!(warm_frame.pixel(32, 32), [64, 150, 235, 255]);
    drop(warm);

    // 3. Truncated cache file self-heals cleanly without crashing.
    fs::write(&cache_path, &raw_bytes[..11]).expect("truncate cache");
    let mut healed = GpuRenderer::new_headless_with_cache(PipelineCacheConfig::with_dir(&dir))
        .expect("recovered init");
    let healed_metrics = healed.pipeline_cache_metrics().clone();
    assert_eq!(healed_metrics.status, PipelineCacheStatus::RecoveredCorrupt);
    assert!(healed_metrics.persisted_write);
    let healed_frame = healed
        .render_to_rgba(&scene, Size::new(64.0, 64.0), 1.0)
        .expect("healed render");
    assert_eq!(healed_frame.pixel(32, 32), [64, 150, 235, 255]);
    drop(healed);

    // 4. Single-bit payload corruption fails CRC32 and self-heals.
    let mut tampered = fs::read(&cache_path).expect("read healed cache");
    let last = tampered.len() - 1;
    tampered[last] ^= 0xFF;
    fs::write(&cache_path, &tampered).expect("write tampered cache");
    let bitflip = GpuRenderer::new_headless_with_cache(PipelineCacheConfig::with_dir(&dir))
        .expect("bitflip recovery");
    assert_eq!(
        bitflip.pipeline_cache_metrics().status,
        PipelineCacheStatus::RecoveredCorrupt
    );
    assert!(bitflip.pipeline_cache_metrics().persisted_write);
    drop(bitflip);

    // 5. WGSL shader hash change invalidates prior slot cache and purges stale file.
    let wgsl_changed_cfg = PipelineCacheConfig {
        wgsl_override_hash: Some(0x1122_3344_5566_7788),
        ..PipelineCacheConfig::with_dir(&dir)
    };
    let wgsl_changed = GpuRenderer::new_headless_with_cache(wgsl_changed_cfg.clone())
        .expect("wgsl invalidation init");
    assert_eq!(
        wgsl_changed.pipeline_cache_metrics().status,
        PipelineCacheStatus::InvalidatedVersion
    );
    assert!(wgsl_changed.pipeline_cache_metrics().persisted_write);
    assert!(!cache_path.exists(), "stale cache file must be purged");
    drop(wgsl_changed);

    // 6. Driver fingerprint upgrade invalidates previous WGSL cache too.
    let driver_upgraded_cfg = PipelineCacheConfig {
        driver_override: Some("driver-v99.1.0".into()),
        ..wgsl_changed_cfg
    };
    let driver_upgraded =
        GpuRenderer::new_headless_with_cache(driver_upgraded_cfg).expect("driver upgrade init");
    assert_eq!(
        driver_upgraded.pipeline_cache_metrics().status,
        PipelineCacheStatus::InvalidatedVersion
    );
    let bin_files: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "bin"))
        .collect();
    assert_eq!(bin_files.len(), 1);
    drop(driver_upgraded);

    // 7. Disabled or strict-unsupported adapter degrades safely without panic.
    let mut disabled =
        GpuRenderer::new_headless_with_cache(PipelineCacheConfig::disabled()).expect("disabled");
    assert_eq!(
        disabled.pipeline_cache_metrics().status,
        PipelineCacheStatus::UnsupportedAdapter
    );
    let disabled_frame = disabled
        .render_to_rgba(&scene, Size::new(64.0, 64.0), 1.0)
        .expect("disabled render");
    assert_eq!(disabled_frame.pixel(32, 32), [64, 150, 235, 255]);

    if !disabled.pipeline_cache_metrics().hardware_cache_supported {
        let strict = GpuRenderer::new_headless_with_cache(PipelineCacheConfig {
            require_hardware_cache: true,
            ..PipelineCacheConfig::with_dir(&dir)
        })
        .expect("strict unsupported adapter must still construct cleanly");
        assert_eq!(
            strict.pipeline_cache_metrics().status,
            PipelineCacheStatus::UnsupportedAdapter
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn render_thread_budgeted_texture_uploads_complete_deterministically_for_readback() {
    let renderer = GpuRenderer::new_headless().expect("headless GPU");
    let host = RenderThreadHost::spawn(renderer).expect("spawn render thread");

    // Queue 3 textures totaling > DEFAULT_TEXTURE_UPLOAD_BUDGET_BYTES (each 1024x512 RGBA8 = 2 MiB,
    // total 6 MiB > 4 MiB per-frame budget) so the render thread must pace across budget slices.
    let (w, h) = (1024u32, 512u32);
    let make_solid = |id: u64, rgba: [u8; 4]| {
        let pixels = rgba.repeat((w * h) as usize);
        RgbaTextureUpload {
            id: ImageId::new(id),
            width: w,
            height: h,
            rgba: pixels,
        }
    };
    let uploads = vec![
        make_solid(701, [220, 40, 40, 255]),
        make_solid(702, [40, 200, 60, 255]),
        make_solid(703, [40, 90, 230, 255]),
    ];
    let total_bytes: usize = uploads.iter().map(|u| u.rgba.len()).sum();
    assert!(total_bytes > DEFAULT_TEXTURE_UPLOAD_BUDGET_BYTES);

    host.sync_textures(uploads, Vec::new())
        .expect("enqueue budgeted texture uploads");

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, 40.0, 40.0),
        image_id: ImageId::new(701),
        alt_text: None,
    });
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(40.0, 0.0, 40.0, 40.0),
        image_id: ImageId::new(702),
        alt_text: None,
    });
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(80.0, 0.0, 40.0, 40.0),
        image_id: ImageId::new(703),
        alt_text: None,
    });

    let frame = host
        .render_readback_sync(RenderFrameSnapshot::new(
            Arc::new(scene),
            Size::new(120.0, 40.0),
            1.0,
            1,
        ))
        .expect("readback drains all pending uploads");
    assert_eq!(frame.pixel(20, 20), [220, 40, 40, 255]);
    assert_eq!(frame.pixel(60, 20), [40, 200, 60, 255]);
    assert_eq!(frame.pixel(100, 20), [40, 90, 230, 255]);

    let stats = host.shutdown_barrier();
    assert_eq!(stats.status, RenderThreadStatus::ShutDown);
    assert_eq!(
        stats.submitted_frames,
        stats.rendered_frames + stats.dropped_frames
    );
}
