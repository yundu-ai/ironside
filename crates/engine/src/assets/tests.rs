//! Unit tests for [`LazyAssetManager`] and [`MemoryAssetPackProvider`] (ADR-0043 §3.2).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ironside_core::semantic::{VectorGraphicData, VectorPrimitive};

use crate::bitmap::{BitmapTextureRegistry, DecodedBitmap};

use super::{
    AssetBudgetConfig, AssetKind, AssetLoadJob, AssetPackError, AssetPackStatus, AssetPayload,
    AssetSpec, AssetState, LazyAssetManager, MemoryAssetPackProvider, OnDemandAssetPackProvider,
};

fn solid_bitmap(width: u32, height: u32, channel: u8) -> AssetPayload {
    let bytes = vec![channel; (width * height * 4) as usize];
    AssetPayload::BitmapRgba(DecodedBitmap::from_rgba(width, height, bytes).unwrap())
}

fn sample_vector(title: &str) -> AssetPayload {
    AssetPayload::VectorGraphic(Arc::new(VectorGraphicData {
        title: title.to_string(),
        description: Some("lazy vector".to_string()),
        view_box: [0.0, 0.0, 24.0, 24.0],
        primitives: vec![VectorPrimitive::Path {
            d: "M0 0 L24 24".to_string(),
            fill: None,
            stroke: None,
            stroke_width: Some(1.5),
            stroke_linecap: None,
            stroke_linejoin: None,
            label: None,
        }],
    }))
}

#[test]
fn cold_start_registration_and_offscreen_resolve_perform_zero_decodes() {
    let decode_calls = Arc::new(AtomicUsize::new(0));
    let mut manager = LazyAssetManager::with_default_budget();

    let calls = Arc::clone(&decode_calls);
    let bmp_id = manager.register(
        AssetSpec::new(AssetKind::BitmapRgba, "hero/banner.png").with_estimated_bytes(4096),
        move || {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(solid_bitmap(32, 32, 0xAB))
        },
    );

    assert_eq!(decode_calls.load(Ordering::SeqCst), 0);
    assert_eq!(manager.resident_bytes(), 0);
    assert_eq!(manager.state(bmp_id), Some(&AssetState::Unloaded));

    // Resolving without marking visible in frame 1 must NOT decode.
    assert_eq!(manager.resolve_if_visible(bmp_id, 1), Ok(None));
    assert_eq!(decode_calls.load(Ordering::SeqCst), 0);
    assert_eq!(manager.resident_bytes(), 0);

    // Mark visible in frame 1 -> resolves on demand once and caches for subsequent frames.
    manager.mark_visible(bmp_id, 1);
    let payload = manager
        .resolve_if_visible(bmp_id, 1)
        .expect("decode succeeds")
        .expect("visible asset becomes resident");
    assert_eq!(payload.byte_size(), 32 * 32 * 4);
    assert_eq!(decode_calls.load(Ordering::SeqCst), 1);
    assert_eq!(manager.resident_bytes(), 4096);
    assert_eq!(
        manager.state(bmp_id),
        Some(&AssetState::Resident {
            byte_size: 4096,
            last_used_frame: 1,
        })
    );

    // Visible again in frame 2 -> cache hit, zero extra decodes, LRU timestamp updated.
    manager.mark_visible(bmp_id, 2);
    assert!(manager.resolve_if_visible(bmp_id, 2).unwrap().is_some());
    assert_eq!(decode_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        manager.state(bmp_id),
        Some(&AssetState::Resident {
            byte_size: 4096,
            last_used_frame: 2,
        })
    );
}

#[test]
fn lru_budget_evicts_least_recently_used_offscreen_and_protects_visible_assets() {
    // Budget fits exactly 2 bitmaps of 1024 bytes (16x16 RGBA8) = 2048 bytes.
    let mut manager =
        LazyAssetManager::new(AssetBudgetConfig::default().with_max_resident_bytes(2048));
    let a = manager.register(AssetSpec::new(AssetKind::BitmapRgba, "a.png"), || {
        Ok(solid_bitmap(16, 16, 1))
    });
    let b = manager.register(AssetSpec::new(AssetKind::BitmapRgba, "b.png"), || {
        Ok(solid_bitmap(16, 16, 2))
    });
    let c = manager.register(AssetSpec::new(AssetKind::BitmapRgba, "c.png"), || {
        Ok(solid_bitmap(16, 16, 3))
    });

    // Frame 1: load A (oldest).
    manager.mark_visible(a, 1);
    assert!(manager.resolve_if_visible(a, 1).unwrap().is_some());

    // Frame 2: load B (newer). Total = 2048, within budget.
    manager.mark_visible(b, 2);
    assert!(manager.resolve_if_visible(b, 2).unwrap().is_some());
    assert_eq!(manager.resident_bytes(), 2048);

    // Frame 3: load C while A and B are offscreen -> A (LRU frame 1) is evicted, B stays resident.
    manager.mark_visible(c, 3);
    assert!(manager.resolve_if_visible(c, 3).unwrap().is_some());
    assert_eq!(manager.state(a), Some(&AssetState::Evicted));
    assert!(matches!(
        manager.state(b),
        Some(AssetState::Resident { .. })
    ));
    assert!(matches!(
        manager.state(c),
        Some(AssetState::Resident { .. })
    ));
    assert_eq!(manager.resident_bytes(), 2048);
    assert_eq!(manager.last_eviction().evicted_ids, vec![a]);
    assert_eq!(manager.last_eviction().freed_bytes, 1024);

    // Frame 4: mark A, B, and C ALL visible simultaneously -> active protection prevents evicting
    // currently visible assets even though 3072 > 2048.
    manager.mark_visible(a, 4);
    manager.mark_visible(b, 4);
    manager.mark_visible(c, 4);
    assert!(manager.resolve_if_visible(a, 4).unwrap().is_some());
    assert_eq!(manager.resident_bytes(), 3072);
    assert_eq!(manager.metrics().resident_count, 3);
}

#[test]
fn memory_warning_evicts_non_visible_updates_texture_registry_and_rebuilds_on_reentry() {
    let a_loads = Arc::new(AtomicUsize::new(0));
    let a_loads_cl = Arc::clone(&a_loads);

    let mut manager = LazyAssetManager::with_default_budget();
    let registry = BitmapTextureRegistry::new();

    let a = manager.register(
        AssetSpec::new(AssetKind::BitmapRgba, "offscreen.png"),
        move || {
            a_loads_cl.fetch_add(1, Ordering::SeqCst);
            Ok(solid_bitmap(16, 16, 0x11))
        },
    );
    let b = manager.register(AssetSpec::new(AssetKind::BitmapRgba, "visible.png"), || {
        Ok(solid_bitmap(16, 16, 0x22))
    });
    let vec_id = manager.register(
        AssetSpec::new(AssetKind::VectorGraphic, "icons/chart.svg"),
        || Ok(sample_vector("Chart")),
    );
    let font_id = manager.register(
        AssetSpec::new(AssetKind::FontBytes, "fonts/mono.ttf"),
        || Ok(AssetPayload::FontBytes(Arc::from(vec![0xFFu8; 512]))),
    );

    for id in [a, b, vec_id, font_id] {
        manager.mark_visible(id, 10);
        assert!(manager.resolve_if_visible(id, 10).unwrap().is_some());
    }
    let img_a = manager
        .sync_bitmap_to_registry(a, &registry)
        .expect("upload A");
    let img_b = manager
        .sync_bitmap_to_registry(b, &registry)
        .expect("upload B");
    assert_eq!(registry.len(), 2);

    // Memory warning fires while only `b` is visible on screen.
    let report = manager.on_memory_warning(&[b]);
    assert_eq!(report.evicted_ids.len(), 3);
    assert!(report.evicted_ids.contains(&a));
    assert!(report.evicted_ids.contains(&vec_id));
    assert!(report.evicted_ids.contains(&font_id));
    assert!(!report.evicted_ids.contains(&b));
    assert_eq!(report.evicted_image_ids, vec![img_a]);
    assert!(report.freed_bytes >= 1024 + 512);

    // Apply evictions to BitmapTextureRegistry -> GPU side drops img_a and retains img_b.
    assert_eq!(
        LazyAssetManager::apply_evictions_to_registry(&report, &registry),
        1
    );
    assert!(registry.get(img_a).is_none());
    assert!(registry.get(img_b).is_some());
    assert_eq!(manager.state(a), Some(&AssetState::Evicted));
    assert!(matches!(
        manager.state(b),
        Some(AssetState::Resident { .. })
    ));

    // Re-enter viewport with `a`: automatically re-decodes and re-uploads cleanly.
    assert_eq!(a_loads.load(Ordering::SeqCst), 1);
    manager.mark_visible(a, 11);
    assert!(manager.resolve_if_visible(a, 11).unwrap().is_some());
    assert_eq!(a_loads.load(Ordering::SeqCst), 2);
    let rebuilt_img_a = manager
        .sync_bitmap_to_registry(a, &registry)
        .expect("re-upload rebuilt bitmap");
    assert!(registry.get(rebuilt_img_a).is_some());
}

#[test]
fn memory_warning_honors_custom_evict_to_ratio_on_warning() {
    let mut manager = LazyAssetManager::new(
        AssetBudgetConfig::default()
            .with_max_resident_bytes(4096)
            .with_evict_to_ratio_on_warning(0.5),
    );
    let a = manager.register(AssetSpec::new(AssetKind::FontBytes, "f1.ttf"), || {
        Ok(AssetPayload::FontBytes(Arc::from(vec![1u8; 1024])))
    });
    let b = manager.register(AssetSpec::new(AssetKind::FontBytes, "f2.ttf"), || {
        Ok(AssetPayload::FontBytes(Arc::from(vec![2u8; 1024])))
    });
    let c = manager.register(AssetSpec::new(AssetKind::FontBytes, "f3.ttf"), || {
        Ok(AssetPayload::FontBytes(Arc::from(vec![3u8; 1024])))
    });

    manager.mark_visible(a, 1);
    manager.resolve_if_visible(a, 1).unwrap();
    manager.mark_visible(b, 2);
    manager.resolve_if_visible(b, 2).unwrap();
    manager.mark_visible(c, 3);
    manager.resolve_if_visible(c, 3).unwrap();
    assert_eq!(manager.resident_bytes(), 3072);

    // Target ratio 0.5 of 4096 = 2048 bytes -> only oldest (`a`) needs to be evicted.
    let report = manager.on_memory_warning(&[]);
    assert_eq!(report.evicted_ids, vec![a]);
    assert_eq!(report.freed_bytes, 1024);
    assert_eq!(manager.resident_bytes(), 2048);
}

#[test]
fn async_job_submission_delivers_out_of_order_via_poll_completed_and_handles_failures() {
    fn assert_send_static<T: Send + 'static>() {}
    assert_send_static::<AssetLoadJob>();

    let wakeups = Arc::new(AtomicUsize::new(0));
    let worker_pool: Arc<Mutex<Vec<AssetLoadJob>>> = Arc::new(Mutex::new(Vec::new()));
    let pool_push = Arc::clone(&worker_pool);

    let mut manager = LazyAssetManager::with_default_budget().with_task_spawner(move |job| {
        pool_push.lock().unwrap().push(job);
    });
    let wake_clone = Arc::clone(&wakeups);
    manager.set_wakeup(move || {
        wake_clone.fetch_add(1, Ordering::SeqCst);
    });

    let ok_ids: Vec<_> = (0..4)
        .map(|i| {
            manager.register(
                AssetSpec::new(AssetKind::BitmapRgba, format!("async/{i}.png")),
                move || Ok(solid_bitmap(8, 8, i as u8)),
            )
        })
        .collect();
    let bad_id = manager.register(
        AssetSpec::new(AssetKind::FontBytes, "async/corrupt.ttf"),
        || Err("corrupt font header".to_string()),
    );
    let cancelled_id = manager.register(
        AssetSpec::new(AssetKind::FontBytes, "async/gone.ttf"),
        || Ok(AssetPayload::FontBytes(Arc::from(vec![7u8; 64]))),
    );

    // Offscreen scheduling is a no-op.
    assert!(!manager.schedule_load_if_visible(ok_ids[0], 5));

    for &id in &ok_ids {
        manager.mark_visible(id, 5);
        assert!(manager.schedule_load_if_visible(id, 5));
        assert_eq!(manager.state(id), Some(&AssetState::Loading));
        // Duplicate schedule while already Loading is ignored.
        assert!(!manager.schedule_load_if_visible(id, 5));
    }
    manager.mark_visible(bad_id, 5);
    assert!(manager.schedule_load_if_visible(bad_id, 5));
    manager.mark_visible(cancelled_id, 5);
    assert!(manager.schedule_load_if_visible(cancelled_id, 5));

    // Unregister `cancelled_id` while its job is still in flight -> stale completion ignored.
    assert!(manager.unregister(cancelled_id));

    // Execute queued jobs in reverse order (simulating concurrent out-of-order completion).
    let jobs: Vec<AssetLoadJob> = std::mem::take(&mut *worker_pool.lock().unwrap());
    assert_eq!(jobs.len(), 6);
    for job in jobs.into_iter().rev() {
        job.run();
    }

    let polled = manager.poll_completed();
    assert_eq!(polled.loaded.len(), 4);
    assert_eq!(polled.failed.len(), 1);
    assert_eq!(polled.failed[0].0, bad_id);
    assert!(polled.failed[0].1.contains("corrupt font header"));
    assert_eq!(wakeups.load(Ordering::SeqCst), 6);
    assert_eq!(manager.metrics().resident_count, 4);
    assert_eq!(manager.metrics().failed_count, 1);

    // Retry clears Failed back to Unloaded.
    assert!(manager.retry_failed(bad_id));
    assert_eq!(manager.state(bad_id), Some(&AssetState::Unloaded));

    // Inline fallback queue works without a custom spawner as well.
    let mut inline_mgr = LazyAssetManager::with_default_budget();
    let inline_id = inline_mgr.register(AssetSpec::new(AssetKind::FontBytes, "inline.ttf"), || {
        Ok(AssetPayload::FontBytes(Arc::from(vec![9u8; 32])))
    });
    inline_mgr.mark_visible(inline_id, 1);
    assert!(inline_mgr.schedule_load_if_visible(inline_id, 1));
    assert_eq!(inline_mgr.run_pending_jobs(), 1);
    assert_eq!(inline_mgr.poll_completed().loaded, vec![inline_id]);
}

#[test]
fn memory_asset_pack_provider_integrates_with_lazy_asset_manager() {
    let provider = Arc::new(MemoryAssetPackProvider::new());
    let mut files = BTreeMap::new();
    files.insert("fonts/cjk-extra.bin".to_string(), vec![0x5Au8; 256]);
    provider.register_pack("cjk-pack", vec!["locale:zh".to_string()], false, files);

    assert_eq!(provider.provider_name(), "memory");
    assert_eq!(provider.list_packs().len(), 1);
    assert!(provider.list_packs()[0].read_only);
    assert_eq!(
        provider.pack_status("cjk-pack"),
        AssetPackStatus::NotDownloaded
    );
    assert!(matches!(
        provider.read_asset_bytes("cjk-pack", "fonts/cjk-extra.bin"),
        Err(AssetPackError::PackUnavailable { .. })
    ));

    let mut manager = LazyAssetManager::with_default_budget();
    let font_id = manager.register_from_pack(
        AssetSpec::new(AssetKind::FontBytes, "pack://cjk-pack/fonts/cjk-extra.bin"),
        Arc::clone(&provider),
        "cjk-pack",
        "fonts/cjk-extra.bin",
        |raw| Ok(AssetPayload::FontBytes(Arc::from(raw))),
    );

    // Registration must NOT request or download the pack.
    assert_eq!(provider.request_count("cjk-pack"), 0);
    assert_eq!(provider.read_count("cjk-pack"), 0);

    // Entering viewport triggers on-demand pack request + asset read.
    manager.mark_visible(font_id, 1);
    let payload = manager
        .resolve_if_visible(font_id, 1)
        .expect("pack asset loads")
        .expect("resident");
    assert_eq!(payload.byte_size(), 256);
    assert_eq!(provider.request_count("cjk-pack"), 1);
    assert_eq!(provider.read_count("cjk-pack"), 1);
    assert_eq!(provider.pack_status("cjk-pack"), AssetPackStatus::Available);

    // Releasing the pack resets status back to NotDownloaded.
    provider.release_pack("cjk-pack").unwrap();
    assert_eq!(provider.release_count("cjk-pack"), 1);
    assert_eq!(
        provider.pack_status("cjk-pack"),
        AssetPackStatus::NotDownloaded
    );
}
