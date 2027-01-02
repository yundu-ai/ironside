use std::hint::black_box;
use std::time::Instant;

use ironside_core::geometry::{Point, Rect, Size, Transform};
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::{Clip, DrawCall, RenderScene, SceneTextStyle};
use ironside_core::style::{Border, BorderStyle, BoxShadow, Color, CornerRadii, TextModifiers};
use ironside_engine::dirty_diff::{DEFAULT_MAX_DIRTY_RECTS, DirtyRegions, diff_render_scenes};
use ironside_render_gpu::{GpuRenderer, SharedFontRegistry};
use ironside_testing::EMBEDDED_TEST_FONT_TTF;

use crate::support::summarize_ns;

// ---------------------------------------------------------------------------
// 3. 1,000-node RenderScene O(1) DrawMeta construction + dirty_diff
// ---------------------------------------------------------------------------

fn build_thousand_card_scene(mutated_index: Option<usize>) -> RenderScene {
    let mut scene = RenderScene::new();
    for i in 0..1_000usize {
        let col_i = (i % 10) as f32;
        let row_i = (i / 10) as f32;
        let x = col_i * 120.0;
        let y = row_i * 44.0;
        let is_mutated = mutated_index == Some(i);
        let color = if is_mutated {
            Color::rgb(59, 130, 246)
        } else {
            Color::rgb(24, 34, 54)
        };
        let rect_idx = scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(x, y, 112.0, 36.0),
            color,
            corner_radius: 8.0,
            border: None,
        });
        scene.set_corner_radii(rect_idx, CornerRadii::uniform(8.0));
        if i % 4 == 0 || is_mutated {
            scene.set_opacity(rect_idx, if is_mutated { 0.92 } else { 0.98 });
        }
        if i % 8 == 0 {
            scene.set_draw_transform(rect_idx, Transform::translate(0.5, 0.0));
        }

        let text_idx = scene.add_styled_text(
            Point::new(x + 8.0, y + 10.0),
            if is_mutated {
                format!("Card #{i:04} [updated]")
            } else {
                format!("Card #{i:04}")
            },
            Color::white(),
            13.0,
            TextModifiers::default(),
        );
        scene.set_text_style(
            text_idx,
            SceneTextStyle {
                font_family: Some("Tuffy".to_string()),
                box_width: Some(96.0),
                ..SceneTextStyle::default()
            },
        );
    }
    scene
}

#[test]
fn bench_3_thousand_node_scene_draw_meta_and_dirty_diff() {
    let viewport = Size::new(1200.0, 4400.0);

    // 3a: Build 1,000-card scene (2,000 draw calls) + O(1) DrawMeta lookups.
    for _ in 0..10 {
        let s = build_thousand_card_scene(None);
        let mut hits = 0usize;
        for idx in 0..s.draw_calls.len() {
            if s.draw_meta_for(idx).is_some() {
                hits += 1;
            }
        }
        black_box(hits);
    }
    let mut build_ns = Vec::with_capacity(100);
    let mut meta_slots = 0usize;
    let mut total_draw_calls = 0usize;
    for _ in 0..100 {
        let t0 = Instant::now();
        let s = build_thousand_card_scene(None);
        let mut hits = 0usize;
        for idx in 0..s.draw_calls.len() {
            if s.draw_meta_for(idx).is_some() {
                hits += 1;
            }
        }
        black_box(hits);
        build_ns.push(t0.elapsed().as_nanos());
        meta_slots = s.draw_meta.len();
        total_draw_calls = s.draw_calls.len();
    }

    // 3b: Frame-to-frame dirty_diff on 1,000-card scene (1 card changed vs identical).
    let prev = build_thousand_card_scene(None);
    let next = build_thousand_card_scene(Some(500));

    for _ in 0..10 {
        black_box(diff_render_scenes(
            Some(&prev),
            &next,
            viewport,
            DEFAULT_MAX_DIRTY_RECTS,
        ));
    }

    let mut diff_changed_ns = Vec::with_capacity(100);
    let mut dirty_rect_count = 0usize;
    for _ in 0..100 {
        let t0 = Instant::now();
        let dirty = diff_render_scenes(Some(&prev), &next, viewport, DEFAULT_MAX_DIRTY_RECTS);
        diff_changed_ns.push(t0.elapsed().as_nanos());
        match dirty {
            DirtyRegions::Regions(rects) => {
                dirty_rect_count = rects.len();
                assert!(
                    (1..=DEFAULT_MAX_DIRTY_RECTS).contains(&dirty_rect_count),
                    "unexpected dirty rect count: {dirty_rect_count}"
                );
            }
            other => panic!("expected localized DirtyRegions::Regions, got {other:?}"),
        }
    }

    let mut diff_clean_ns = Vec::with_capacity(100);
    for _ in 0..100 {
        let t0 = Instant::now();
        let dirty = diff_render_scenes(Some(&prev), &prev, viewport, DEFAULT_MAX_DIRTY_RECTS);
        diff_clean_ns.push(t0.elapsed().as_nanos());
        assert!(dirty.is_clean());
    }

    let build_stats = summarize_ns(build_ns);
    let changed_stats = summarize_ns(diff_changed_ns);
    let clean_stats = summarize_ns(diff_clean_ns);

    println!(
        "IRONSIDE_PUBLIC_BENCH id=scene_draw_meta_build_1000 draw_calls={total_draw_calls} meta_slots={meta_slots} samples={} p50_us={:.2} p95_us={:.2} p99_us={:.2} mean_us={:.2}",
        build_stats.samples,
        build_stats.p50_us,
        build_stats.p95_us,
        build_stats.p99_us,
        build_stats.mean_us
    );
    println!(
        "IRONSIDE_PUBLIC_BENCH id=dirty_diff_1000_single_change draw_calls={total_draw_calls} dirty_rects={dirty_rect_count} samples={} p50_us={:.2} p95_us={:.2} p99_us={:.2} mean_us={:.2}",
        changed_stats.samples,
        changed_stats.p50_us,
        changed_stats.p95_us,
        changed_stats.p99_us,
        changed_stats.mean_us
    );
    println!(
        "IRONSIDE_PUBLIC_BENCH id=dirty_diff_1000_clean draw_calls={total_draw_calls} samples={} p50_us={:.2} p95_us={:.2} p99_us={:.2} mean_us={:.2}",
        clean_stats.samples,
        clean_stats.p50_us,
        clean_stats.p95_us,
        clean_stats.p99_us,
        clean_stats.mean_us
    );
}

// ---------------------------------------------------------------------------
// 4. Native DrawCall::RichText multi-style paragraph + headless GPU steady submit
// ---------------------------------------------------------------------------

fn build_rich_text_gpu_scene() -> (RenderScene, usize) {
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 600.0, 900.0),
        color: Color::rgb(13, 18, 30),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(16.0, 16.0, 568.0, 868.0),
        corner_radius: 12.0,
    }));

    let mut rich_paragraphs = 0usize;
    for i in 0..24usize {
        let y = 24.0 + (i as f32) * 35.0;
        let card_rect = Rect::new(24.0, y, 552.0, 30.0);
        if i % 6 == 0 {
            scene.add_draw_call(DrawCall::BoxShadow {
                rect: card_rect,
                shadow: BoxShadow {
                    offset_x: 0.0,
                    offset_y: 2.0,
                    blur_radius: 8.0,
                    spread_radius: 0.0,
                    color: Color::rgba(0, 0, 0, 90),
                },
                corner_radius: 8.0,
            });
        }
        scene.add_draw_call(DrawCall::Rectangle {
            rect: card_rect,
            color: if i % 2 == 0 {
                Color::rgb(22, 31, 49)
            } else {
                Color::rgb(18, 26, 42)
            },
            corner_radius: 8.0,
            border: Some(Border {
                width: 1.0,
                color: Color::rgb(45, 58, 82),
                style: BorderStyle::Solid,
            }),
        });

        let spans = vec![
            TextSpan::plain(format!("[#{:02}] ", i + 1))
                .bold()
                .color(Color::rgb(96, 165, 250)),
            TextSpan::plain("Native ")
                .italic()
                .color(Color::rgb(226, 232, 240)),
            TextSpan::plain("DrawCall::RichText")
                .monospace()
                .color(Color::rgb(52, 211, 153))
                .background(Color::rgba(16, 185, 129, 36)),
            TextSpan::plain(" — multi-style ")
                .underline()
                .color(Color::rgb(248, 250, 252)),
            TextSpan::plain("legacy-free")
                .strikethrough()
                .color(Color::rgb(148, 163, 184)),
            TextSpan::plain(" GPU layout & glyph atlas"),
        ];
        scene.add_styled_rich_text(
            Point::new(34.0, y + 7.0),
            spans,
            Color::rgb(226, 232, 240),
            13.0,
            TextModifiers::default(),
            SceneTextStyle {
                font_family: Some("Tuffy".to_string()),
                box_width: Some(532.0),
                ..SceneTextStyle::default()
            },
        );
        rich_paragraphs += 1;
    }

    scene.add_draw_call(DrawCall::PopClip);
    (scene, rich_paragraphs)
}

#[test]
fn bench_4_native_rich_text_layout_and_headless_gpu_steady_submit() {
    SharedFontRegistry::global().register_font_bytes(EMBEDDED_TEST_FONT_TTF.to_vec());
    let viewport = Size::new(600.0, 900.0);
    let (scene, rich_paragraphs) = build_rich_text_gpu_scene();
    let draw_calls = scene.draw_calls.len();

    let t_cold = Instant::now();
    let mut gpu = GpuRenderer::new_headless().expect("headless wgpu adapter available");
    let first = gpu
        .render_to_rgba(&scene, viewport, 1.0)
        .expect("initial rich-text GPU frame");
    let cold_start_ms = (t_cold.elapsed().as_micros() as f64) / 1_000.0;
    assert!(first.pixels.iter().any(|&b| b != 0));

    // Warmup 5 frames.
    for _ in 0..5 {
        gpu.submit_headless_frame(&scene, viewport, 1.0)
            .expect("warmup submit");
        gpu.poll_gpu_callbacks().expect("drain warmup");
    }

    // 30 steady-state pure submit samples (rich-text shaping + command encode + queue submit).
    let mut submit_ns = Vec::with_capacity(30);
    for _ in 0..30 {
        let t0 = Instant::now();
        gpu.submit_headless_frame(&scene, viewport, 1.0)
            .expect("steady rich-text submit");
        submit_ns.push(t0.elapsed().as_nanos());
        gpu.poll_gpu_callbacks().expect("drain submit");
    }

    // 15 steady-state full RGBA readback samples.
    let mut readback_ns = Vec::with_capacity(15);
    for _ in 0..15 {
        let t0 = Instant::now();
        let frame = gpu
            .render_to_rgba(&scene, viewport, 1.0)
            .expect("steady rich-text readback");
        readback_ns.push(t0.elapsed().as_nanos());
        assert_eq!(frame.width, 600);
        assert_eq!(frame.height, 900);
    }

    let submit_stats = summarize_ns(submit_ns);
    let readback_stats = summarize_ns(readback_ns);
    println!(
        "IRONSIDE_PUBLIC_BENCH id=rich_text_gpu_steady_submit rich_paragraphs={rich_paragraphs} draw_calls={draw_calls} cold_start_ms={cold_start_ms:.2} samples={} p50_us={:.2} p95_us={:.2} p99_us={:.2} mean_us={:.2}",
        submit_stats.samples,
        submit_stats.p50_us,
        submit_stats.p95_us,
        submit_stats.p99_us,
        submit_stats.mean_us
    );
    println!(
        "IRONSIDE_PUBLIC_BENCH id=rich_text_gpu_steady_readback rich_paragraphs={rich_paragraphs} draw_calls={draw_calls} samples={} p50_us={:.2} p95_us={:.2} p99_us={:.2} mean_us={:.2}",
        readback_stats.samples,
        readback_stats.p50_us,
        readback_stats.p95_us,
        readback_stats.p99_us,
        readback_stats.mean_us
    );
}
