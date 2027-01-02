use std::time::Duration;

use ironside_core::geometry::Transform;
use ironside_engine::runtime::{
    AnimatedReorderState, CoverflowCarouselState, Easing, ReducedMotionPolicy, Runtime,
    RuntimeDirtyFlags, SheetTransitionState, SpringConfig, TransitionSpec,
};

use crate::{DummyRoot, NS_PER_MS};

#[test]
fn reduced_motion_downgrades_displacements_springs_and_midflight_tracks() {
    let mut rt = Runtime::new();
    let id = rt.mount(DummyRoot);
    rt.set_reduced_motion(true);
    assert!(rt.reduced_motion());

    // 1. Default ShortCrossFade policy: displacements & springs snap in 0ms; opacity caps <= 80ms.
    rt.start_spring_transition(id, "translate_x", 0.0, 240.0, SpringConfig::bouncy());
    rt.start_transform_transition(
        id,
        "transform",
        Transform::identity(),
        Transform::translate(80.0, 20.0),
        TransitionSpec::new(Duration::from_millis(300), Easing::EaseOut),
    );
    assert_eq!(rt.sample_scalar_transition(id, "translate_x"), Some(240.0));
    assert_eq!(rt.sample_spring_velocity(id, "translate_x"), Some(0.0));
    assert_eq!(
        rt.sample_transform_transition(id, "transform"),
        Some(Transform::translate(80.0, 20.0))
    );
    assert!(!rt.has_active_transitions());
    assert_eq!(rt.next_deadline_ns(), None);

    // Opacity & color degrade to ultra-short <= 80ms linear fade.
    rt.start_scalar_transition(
        id,
        "opacity",
        0.0,
        1.0,
        TransitionSpec::new(Duration::from_millis(400), Easing::EaseInOut),
    );
    assert!(rt.has_active_transitions());
    rt.advance_to_ns(40 * NS_PER_MS);
    let mid_op = rt.sample_scalar_transition(id, "opacity").unwrap();
    assert!(
        (mid_op - 0.5).abs() < 1e-4,
        "expected linear 80ms fade midpoint 0.5, got {mid_op}"
    );
    rt.advance_to_ns(80 * NS_PER_MS);
    assert!(!rt.has_active_transitions());
    assert_eq!(rt.next_deadline_ns(), None);

    // 2. Dynamic mid-flight toggle: start full animations, then enable reduced motion mid-flight.
    rt.set_reduced_motion(false);
    let t0 = rt.now_ns();
    rt.start_spring_transition(id, "translate_x", 0.0, 300.0, SpringConfig::bouncy());
    rt.start_scalar_transition(
        id,
        "opacity",
        0.0,
        1.0,
        TransitionSpec::new(Duration::from_millis(500), Easing::EaseOut),
    );
    rt.advance_to_ns(t0 + 50 * NS_PER_MS);
    assert!(rt.has_active_transitions());

    rt.set_reduced_motion(true);
    assert_eq!(rt.sample_scalar_transition(id, "translate_x"), Some(300.0));
    assert_eq!(rt.sample_spring_velocity(id, "translate_x"), Some(0.0));
    // Opacity still finishes within <= 80ms, and switching policy to Instant settles it immediately!
    assert!(rt.has_active_transitions());
    rt.set_reduced_motion_policy(ReducedMotionPolicy::Instant);
    assert_eq!(rt.sample_scalar_transition(id, "opacity"), Some(1.0));
    assert!(!rt.has_active_transitions());
    assert_eq!(rt.next_deadline_ns(), None);

    // 3. Layout motion states honor reduced motion with zero idle deadlines.
    let mut reorder = AnimatedReorderState::new();
    reorder.set_reduced_motion(true);
    reorder.reconcile_ns(&[("a", 0.0), ("b", 64.0)], 0);
    reorder.reconcile_ns(&[("b", 0.0), ("a", 64.0)], 10 * NS_PER_MS);
    assert!(!reorder.is_animating());
    assert_eq!(reorder.visual_y("b"), Some(0.0));
    assert_eq!(reorder.next_deadline_ns(10 * NS_PER_MS, 8_333_333), None);

    let mut carousel = CoverflowCarouselState::new(3);
    carousel.set_reduced_motion(true);
    carousel.select_ns(2, 0);
    assert_eq!(carousel.position(), 2.0);
    assert_eq!(carousel.next_deadline_ns(0, 8_333_333), None);

    let mut sheet = SheetTransitionState::new();
    sheet.set_reduced_motion(true);
    sheet.open_ns(0);
    assert_eq!(sheet.progress(), 1.0);
    assert_eq!(sheet.next_deadline_ns(0, 8_333_333), None);
}

#[test]
fn strict_zero_idle_wakeups_when_no_animations_or_timers_are_active() {
    let mut rt = Runtime::new();
    let id = rt.mount(DummyRoot);
    let _ = rt.take_dirty_flags();

    assert_eq!(rt.next_deadline(), None);
    assert_eq!(rt.next_deadline_ns(), None);
    assert_eq!(rt.next_deadline_ms(), None);

    rt.start_scalar_transition(
        id,
        "opacity",
        0.2,
        1.0,
        TransitionSpec::new(Duration::from_millis(60), Easing::Linear),
    );
    assert!(rt.next_deadline().is_some());
    let _ = rt.take_dirty_flags();

    rt.advance_to_ns(60 * NS_PER_MS);
    assert!(
        rt.take_dirty_flags()
            .contains(RuntimeDirtyFlags::TRANSITION)
    );
    assert_eq!(rt.next_deadline(), None);
    assert_eq!(rt.next_deadline_ns(), None);
    assert_eq!(rt.next_deadline_ms(), None);

    // Subsequent idle ticks never emit spurious dirty flags or wakeups.
    for step in 1..=10 {
        rt.advance_to_ns((60 + step * 16) * NS_PER_MS);
        assert!(!rt.has_visual_dirty());
        assert_eq!(rt.next_deadline_ns(), None);
    }
}
