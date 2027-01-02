use std::time::Duration;

use ironside_core::geometry::Transform;
use ironside_engine::runtime::{
    DisplayRefreshRate, Easing, Keyframe, KeyframeTrack, Runtime, SpringConfig, TransitionSpec,
};

use crate::{DummyRoot, NS_PER_MS, step_runtime_at_rate_to};

#[test]
fn multi_refresh_rate_spring_trajectory_parity_60_90_120_144_240hz() {
    let rates = [
        DisplayRefreshRate::Hz60,
        DisplayRefreshRate::Hz90,
        DisplayRefreshRate::Hz120,
        DisplayRefreshRate::Hz144,
        DisplayRefreshRate::Hz240,
    ];
    let configs = [
        SpringConfig::bouncy(),
        SpringConfig::critically_damped(320.0),
        SpringConfig::overdamped(320.0, 1.45),
        SpringConfig::from_response_damping(0.32, 0.85),
    ];
    let checkpoints_ns = [100 * NS_PER_MS, 250 * NS_PER_MS, 450 * NS_PER_MS];

    for config in configs {
        let mut baseline: Vec<(f32, f32)> = Vec::new();
        for (rate_idx, &rate) in rates.iter().enumerate() {
            let mut rt = Runtime::new();
            let id = rt.mount(DummyRoot);
            rt.set_display_refresh_rate(rate);
            rt.start_spring_transition(id, "translate_x", 0.0, 200.0, config);

            // First deadline must match the exact configured display refresh interval.
            assert_eq!(rt.next_deadline_ns(), Some(rate.frame_interval_ns()));

            let mut samples = Vec::with_capacity(checkpoints_ns.len());
            for &cp in &checkpoints_ns {
                step_runtime_at_rate_to(&mut rt, rate, cp);
                let pos = rt
                    .sample_scalar_transition(id, "translate_x")
                    .unwrap_or(200.0);
                let vel = rt.sample_spring_velocity(id, "translate_x").unwrap_or(0.0);
                samples.push((pos, vel));
            }
            if rate_idx == 0 {
                baseline = samples;
            } else {
                for (i, (&(b_pos, b_vel), &(s_pos, s_vel))) in
                    baseline.iter().zip(samples.iter()).enumerate()
                {
                    assert!(
                        (b_pos - s_pos).abs() < 1e-4,
                        "position mismatch for {rate:?} at checkpoint {i}: baseline={b_pos}, got={s_pos}"
                    );
                    assert!(
                        (b_vel - s_vel).abs() < 1e-3,
                        "velocity mismatch for {rate:?} at checkpoint {i}: baseline={b_vel}, got={s_vel}"
                    );
                }
            }
        }

        // Dynamic ProMotion refresh-rate switches mid-flight must match the same trajectory.
        let mut promo = Runtime::new();
        let id = promo.mount(DummyRoot);
        promo.start_spring_transition(id, "translate_x", 0.0, 200.0, config);
        step_runtime_at_rate_to(&mut promo, DisplayRefreshRate::Hz240, 100 * NS_PER_MS);
        let p0 = promo
            .sample_scalar_transition(id, "translate_x")
            .unwrap_or(200.0);
        step_runtime_at_rate_to(&mut promo, DisplayRefreshRate::Hz60, 250 * NS_PER_MS);
        let p1 = promo
            .sample_scalar_transition(id, "translate_x")
            .unwrap_or(200.0);
        step_runtime_at_rate_to(&mut promo, DisplayRefreshRate::Hz144, 450 * NS_PER_MS);
        let p2 = promo
            .sample_scalar_transition(id, "translate_x")
            .unwrap_or(200.0);
        assert!((p0 - baseline[0].0).abs() < 1e-4);
        assert!((p1 - baseline[1].0).abs() < 1e-4);
        assert!((p2 - baseline[2].0).abs() < 1e-4);
    }
}

#[test]
fn multi_refresh_rate_bezier_keyframe_parity_and_sans_io_deterministic_replay() {
    let rates = [
        DisplayRefreshRate::Hz60,
        DisplayRefreshRate::Hz90,
        DisplayRefreshRate::Hz120,
        DisplayRefreshRate::Hz144,
        DisplayRefreshRate::Hz240,
    ];
    let overshoot_curve = Easing::CubicBezier(0.34, 1.56, 0.64, 1.0);
    assert!(overshoot_curve.sample(0.6) > 1.0);
    assert_eq!(Easing::standard().sample(0.0), 0.0);
    assert_eq!(Easing::standard().sample(1.0), 1.0);

    let make_kf = || {
        KeyframeTrack::new(
            Duration::from_millis(400),
            vec![
                Keyframe::new(0.0, 0.0_f32).with_easing(Easing::standard()),
                Keyframe::new(0.5, 120.0_f32).with_easing(Easing::decelerate()),
                Keyframe::new(1.0, 100.0_f32),
            ],
        )
    };
    let make_tr_kf = || {
        KeyframeTrack::new(
            Duration::from_millis(400),
            vec![
                Keyframe::new(0.0, Transform::identity()).with_easing(Easing::ease()),
                Keyframe::new(1.0, Transform::rotate(std::f32::consts::FRAC_PI_2)),
            ],
        )
    };

    let mut expected_bezier = None;
    let mut expected_kf = None;
    let mut expected_tr = None;

    for rate in rates {
        let mut rt = Runtime::new();
        let id = rt.mount(DummyRoot);
        rt.set_display_refresh_rate(rate);
        rt.start_scalar_transition(
            id,
            "opacity",
            0.0,
            1.0,
            TransitionSpec::new(Duration::from_millis(400), Easing::standard()),
        );
        rt.start_keyframe_scalar(id, "scale", make_kf());
        rt.start_keyframe_transform(id, "transform", make_tr_kf());

        step_runtime_at_rate_to(&mut rt, rate, 220 * NS_PER_MS);
        let bz = rt.sample_scalar_transition(id, "opacity").unwrap();
        let kf = rt.sample_scalar_transition(id, "scale").unwrap();
        let tr = rt.sample_transform_transition(id, "transform").unwrap();

        // Orthogonal rotation interpolation preserves unit scale (never collapses mid-flight).
        let scale_x = tr.a.hypot(tr.b);
        let scale_y = tr.c.hypot(tr.d);
        assert!((scale_x - 1.0).abs() < 1e-4);
        assert!((scale_y - 1.0).abs() < 1e-4);

        match expected_bezier {
            None => {
                expected_bezier = Some(bz);
                expected_kf = Some(kf);
                expected_tr = Some(tr);
            }
            Some(eb) => {
                assert!((eb - bz).abs() < 1e-6);
                assert!((expected_kf.unwrap() - kf).abs() < 1e-5);
                let et = expected_tr.unwrap();
                assert!((et.a - tr.a).abs() < 1e-5 && (et.b - tr.b).abs() < 1e-5);
            }
        }
    }

    // 100% Sans-I/O deterministic offline replay across two independent runtimes.
    let run_script = || {
        let mut rt = Runtime::new();
        let id = rt.mount(DummyRoot);
        rt.start_spring_transition(id, "translate_x", 0.0, 150.0, SpringConfig::snappy());
        rt.advance_to_ns(37_123_456);
        rt.start_spring_transition(id, "translate_x", 0.0, 40.0, SpringConfig::gentle());
        rt.advance_to_ns(112_987_654);
        (
            rt.sample_scalar_transition(id, "translate_x").unwrap(),
            rt.sample_spring_velocity(id, "translate_x").unwrap(),
        )
    };
    assert_eq!(run_script(), run_script());
}

#[test]
fn adaptive_pacer_learns_host_refresh_cadence_without_hardcoded_16ms_step() {
    let mut rt = Runtime::new();
    let id = rt.mount(DummyRoot);

    for (rate, step_ns) in [
        (DisplayRefreshRate::Hz240, 4_166_667_u64),
        (DisplayRefreshRate::Hz144, 6_944_444_u64),
        (DisplayRefreshRate::Hz120, 8_333_333_u64),
        (DisplayRefreshRate::Hz90, 11_111_111_u64),
        (DisplayRefreshRate::Hz60, 16_666_667_u64),
    ] {
        let next_now = rt.now_ns() + step_ns;
        rt.advance_to_ns(next_now);
        assert_eq!(rt.display_refresh_rate(), rate);
        assert_eq!(rt.frame_interval_ns(), step_ns);

        rt.start_scalar_transition(
            id,
            "opacity",
            0.0,
            1.0,
            TransitionSpec::new(Duration::from_millis(200), Easing::Linear),
        );
        assert_eq!(rt.next_deadline_ns(), Some(next_now + step_ns));
    }

    // Large idle gap (> 50ms) does not corrupt observed display refresh cadence.
    let prev_interval = rt.frame_interval_ns();
    let after_idle = rt.now_ns() + 500 * NS_PER_MS;
    rt.advance_to_ns(after_idle);
    assert_eq!(rt.frame_interval_ns(), prev_interval);
    assert_eq!(rt.next_deadline_ns(), None);

    // Invalid Hz falls back cleanly to adaptive mode instead of diverging clock/engine.
    rt.set_display_refresh_rate_hz(Some(f32::NAN));
    assert_eq!(rt.display_refresh_rate_hz(), None);
    rt.set_display_refresh_rate_hz(Some(144.0));
    assert_eq!(rt.display_refresh_rate(), DisplayRefreshRate::Hz144);
    assert_eq!(rt.display_refresh_rate_hz(), Some(144.0));
}
