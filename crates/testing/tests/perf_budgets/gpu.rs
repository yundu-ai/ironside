use std::time::Instant;

use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::{Clip, DrawCall, RenderScene};
use ironside_core::style::{Border, BorderStyle, BoxShadow, Color, LinearGradient};
use ironside_render_gpu::{GpuRenderer, SharedFontRegistry};
use ironside_testing::EMBEDDED_TEST_FONT_TTF;

use crate::support::percentile_us;

/// Builds a realistic multi-primitive mobile/desktop business dashboard scene (90+ draw calls,
/// 24+ mixed English/CJK/Emoji text lines, rounded cards with borders, linear gradients, shadows,
/// progress bars, action buttons, and rounded clipping region).
fn build_complex_business_screen_scene() -> (RenderScene, usize) {
    let mut scene = RenderScene::new();
    let mut text_calls = 0usize;

    // 1. Canvas backdrop + hero gradient header.
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 390.0, 844.0),
        color: Color::rgb(11, 16, 30),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::GradientRect {
        rect: Rect::new(12.0, 12.0, 366.0, 88.0),
        gradient: LinearGradient {
            angle_deg: 135.0,
            start: Color::rgb(37, 99, 235),
            end: Color::rgb(99, 102, 241),
        },
        corner_radius: 14.0,
    });
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(26.0, 26.0),
        text: "Ironside 控制台 Dashboard 🚀".to_string(),
        color: Color::white(),
        font_size: 20.0,
    });
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(26.0, 58.0),
        text: "Realtime GPU + Layout Telemetry • 实时渲染监控 ✅".to_string(),
        color: Color::rgb(224, 231, 255),
        font_size: 13.0,
    });
    text_calls += 2;

    // 2. Four elevated KPI cards (shadow + bordered card + progress bar + action button + text).
    let cards = [
        (
            "吞吐量 QPS 📊",
            "14,820 req/s",
            0.84_f32,
            Color::rgb(34, 197, 94),
        ),
        (
            "帧耗时 P99 ⚡",
            "3.42 ms",
            0.31_f32,
            Color::rgb(59, 130, 246),
        ),
        (
            "在线节点 Nodes 🌐",
            "128 / 128",
            1.00_f32,
            Color::rgb(168, 85, 247),
        ),
        (
            "告警队列 Alerts ⚠️",
            "2 pending",
            0.18_f32,
            Color::rgb(245, 158, 11),
        ),
    ];
    for (idx, (title, value, ratio, accent)) in cards.iter().enumerate() {
        let col_i = (idx % 2) as f32;
        let row_i = (idx / 2) as f32;
        let x = 12.0 + col_i * 188.0;
        let y = 114.0 + row_i * 124.0;
        let card_rect = Rect::new(x, y, 178.0, 112.0);

        scene.add_draw_call(DrawCall::BoxShadow {
            rect: card_rect,
            shadow: BoxShadow {
                offset_x: 0.0,
                offset_y: 4.0,
                blur_radius: 12.0,
                spread_radius: 0.0,
                color: Color::rgba(0, 0, 0, 110),
            },
            corner_radius: 12.0,
        });
        scene.add_draw_call(DrawCall::Rectangle {
            rect: card_rect,
            color: Color::rgb(21, 30, 49),
            corner_radius: 12.0,
            border: Some(Border {
                width: 1.0,
                color: Color::rgb(51, 65, 85),
                style: BorderStyle::Solid,
            }),
        });
        scene.add_draw_call(DrawCall::Text {
            position: Point::new(x + 12.0, y + 10.0),
            text: (*title).to_string(),
            color: Color::rgb(148, 163, 184),
            font_size: 12.0,
        });
        scene.add_draw_call(DrawCall::Text {
            position: Point::new(x + 12.0, y + 32.0),
            text: (*value).to_string(),
            color: Color::white(),
            font_size: 17.0,
        });
        text_calls += 2;

        // Progress bar track + filled value.
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(x + 12.0, y + 62.0, 154.0, 8.0),
            color: Color::rgb(30, 41, 59),
            corner_radius: 4.0,
            border: None,
        });
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(x + 12.0, y + 62.0, (154.0 * ratio).max(8.0), 8.0),
            color: *accent,
            corner_radius: 4.0,
            border: None,
        });

        // Card CTA button.
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(x + 12.0, y + 80.0, 92.0, 22.0),
            color: Color::rgb(30, 58, 138),
            corner_radius: 6.0,
            border: Some(Border {
                width: 1.0,
                color: *accent,
                style: BorderStyle::Solid,
            }),
        });
        scene.add_draw_call(DrawCall::Text {
            position: Point::new(x + 22.0, y + 84.0),
            text: "Inspect 详情".to_string(),
            color: Color::white(),
            font_size: 11.0,
        });
        text_calls += 1;
    }

    // 3. Clipped activity stream panel with 12 mixed CJK/English/Emoji rows.
    let feed_rect = Rect::new(12.0, 368.0, 366.0, 396.0);
    scene.add_draw_call(DrawCall::BoxShadow {
        rect: feed_rect,
        shadow: BoxShadow {
            offset_x: 0.0,
            offset_y: 6.0,
            blur_radius: 16.0,
            spread_radius: 0.0,
            color: Color::rgba(0, 0, 0, 120),
        },
        corner_radius: 12.0,
    });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: feed_rect,
        color: Color::rgb(17, 24, 39),
        corner_radius: 12.0,
        border: Some(Border {
            width: 1.0,
            color: Color::rgb(51, 65, 85),
            style: BorderStyle::Solid,
        }),
    });
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(16.0, 372.0, 358.0, 388.0),
        corner_radius: 10.0,
    }));
    for row in 0..12 {
        let ry = 380.0 + (row as f32) * 32.0;
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(24.0, ry, 342.0, 26.0),
            color: if row % 2 == 0 {
                Color::rgb(24, 34, 54)
            } else {
                Color::rgb(19, 28, 45)
            },
            corner_radius: 6.0,
            border: None,
        });
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(30.0, ry + 5.0, 16.0, 16.0),
            color: if row % 3 == 0 {
                Color::rgb(34, 197, 94)
            } else {
                Color::rgb(59, 130, 246)
            },
            corner_radius: 8.0,
            border: None,
        });
        scene.add_draw_call(DrawCall::Text {
            position: Point::new(54.0, ry + 5.0),
            text: format!(
                "事件 #{:02} • Worker sync completed 状态正常 {}",
                row + 1,
                if row % 2 == 0 { "✅" } else { "🔄" }
            ),
            color: Color::rgb(226, 232, 240),
            font_size: 12.0,
        });
        text_calls += 1;
    }
    scene.add_draw_call(DrawCall::PopClip);

    // 4. Bottom navigation bar with 4 tabs.
    let nav_rect = Rect::new(12.0, 776.0, 366.0, 56.0);
    scene.add_draw_call(DrawCall::BoxShadow {
        rect: nav_rect,
        shadow: BoxShadow {
            offset_x: 0.0,
            offset_y: -2.0,
            blur_radius: 10.0,
            spread_radius: 0.0,
            color: Color::rgba(0, 0, 0, 100),
        },
        corner_radius: 14.0,
    });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: nav_rect,
        color: Color::rgb(21, 30, 49),
        corner_radius: 14.0,
        border: Some(Border {
            width: 1.0,
            color: Color::rgb(51, 65, 85),
            style: BorderStyle::Solid,
        }),
    });
    for (idx, label) in ["首页 Home", "指标 Metrics", "日志 Logs", "设置 Setup"]
        .iter()
        .enumerate()
    {
        let tx = 22.0 + (idx as f32) * 88.0;
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(tx, 786.0, 80.0, 36.0),
            color: if idx == 0 {
                Color::rgb(37, 99, 235)
            } else {
                Color::rgb(30, 41, 59)
            },
            corner_radius: 8.0,
            border: None,
        });
        scene.add_draw_call(DrawCall::Text {
            position: Point::new(tx + 8.0, 796.0),
            text: (*label).to_string(),
            color: Color::white(),
            font_size: 11.0,
        });
        text_calls += 1;
    }

    (scene, text_calls)
}

#[test]
fn budget_4_and_5_cold_start_and_headless_gpu_frame_probe() {
    SharedFontRegistry::global().register_font_bytes(EMBEDDED_TEST_FONT_TTF.to_vec());
    let viewport = Size::new(390.0, 844.0);
    let (scene, text_calls) = build_complex_business_screen_scene();
    let draw_calls = scene.draw_calls.len();
    assert!(
        draw_calls >= 60,
        "complex business screen must have >= 60 draw calls, got {draw_calls}"
    );
    assert!(
        text_calls >= 20,
        "complex business screen must have >= 20 text draw calls, got {text_calls}"
    );

    // Budget 4: Cold start (headless adapter/device/pipeline init + first complex frame).
    let t_init = Instant::now();
    let mut gpu = GpuRenderer::new_headless().expect("headless Metal/DX12/wgpu adapter available");
    let first = gpu
        .render_to_rgba(&scene, viewport, 1.0)
        .expect("first complex frame succeeds");
    let cold_start_ms = t_init.elapsed().as_millis();
    assert!(
        first.pixels.iter().any(|&b| b != 0),
        "cold-start complex frame rendered blank"
    );

    // Budget 5: Steady-state complex business screen (3 warmup frames + 10 sampled frames).
    for _ in 0..3 {
        let _ = gpu
            .render_to_rgba(&scene, viewport, 1.0)
            .expect("warmup frame succeeds");
    }

    let mut submit_us = Vec::with_capacity(10);
    for _ in 0..10 {
        let t0 = Instant::now();
        gpu.submit_headless_frame(&scene, viewport, 1.0)
            .expect("steady submit succeeds");
        submit_us.push(t0.elapsed().as_micros());
        gpu.poll_gpu_callbacks().expect("drain submitted gpu work");
    }
    submit_us.sort_unstable();
    let submit_median_us = submit_us[submit_us.len() / 2];
    let submit_p99_us = percentile_us(&submit_us, 99);

    let mut readback_us = Vec::with_capacity(10);
    for _ in 0..10 {
        let t0 = Instant::now();
        let frame = gpu
            .render_to_rgba(&scene, viewport, 1.0)
            .expect("steady readback succeeds");
        readback_us.push(t0.elapsed().as_micros());
        assert_eq!(frame.width, 390);
        assert_eq!(frame.height, 844);
    }
    readback_us.sort_unstable();
    let readback_median_us = readback_us[readback_us.len() / 2];
    let readback_p99_us = percentile_us(&readback_us, 99);
    let readback_median_ms = (readback_median_us as f64) / 1_000.0;
    let readback_p99_ms = (readback_p99_us as f64) / 1_000.0;
    let submit_median_ms = (submit_median_us as f64) / 1_000.0;
    let submit_p99_ms = (submit_p99_us as f64) / 1_000.0;

    let cold_ceiling_ms: u128 = if cfg!(debug_assertions) { 6_000 } else { 3_000 };
    let readback_ceiling_ms: u128 = if cfg!(debug_assertions) { 500 } else { 250 };
    let submit_ceiling_us: u128 = if cfg!(debug_assertions) {
        150_000
    } else {
        50_000
    };

    println!(
        "IRONSIDE_BUDGET_METRIC id=budget_4_gpu_cold_start cold_start_ms={cold_start_ms} ceiling_ms={cold_ceiling_ms} draw_calls={draw_calls} text_draw_calls={text_calls}"
    );
    println!(
        "IRONSIDE_BUDGET_METRIC id=budget_5_gpu_steady_frame readback_median_ms={readback_median_ms:.3} readback_p99_ms={readback_p99_ms:.3} readback_ceiling_ms={readback_ceiling_ms} submit_median_ms={submit_median_ms:.3} submit_p99_ms={submit_p99_ms:.3} submit_median_us={submit_median_us} submit_p99_us={submit_p99_us} draw_calls={draw_calls} samples=10"
    );

    assert!(
        cold_start_ms <= cold_ceiling_ms,
        "GPU cold start {cold_start_ms}ms exceeded budget {cold_ceiling_ms}ms"
    );
    assert!(
        readback_p99_ms <= readback_ceiling_ms as f64,
        "GPU steady-state complex frame p99 {readback_p99_ms:.2}ms exceeded budget {readback_ceiling_ms}ms (submit_median={submit_median_us}us)"
    );
    assert!(
        submit_p99_us <= submit_ceiling_us,
        "GPU steady-state pure submit p99 {submit_p99_us}us exceeded budget {submit_ceiling_us}us"
    );
}
