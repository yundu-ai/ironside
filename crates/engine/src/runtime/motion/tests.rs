use super::{
    AnimatedReorderState, CoverflowCarouselState, DisplayRefreshRate, SheetTransitionState,
    SpringConfig, SpringState,
};

#[test]
fn spring_retargets_smoothly_and_settles_with_zero_idle_deadline() {
    let mut spring = SpringState::settled(0.0, SpringConfig::snappy());
    assert_eq!(spring.next_deadline_ms(0), None);
    assert_eq!(
        spring.next_deadline_ns(0, Some(DisplayRefreshRate::Hz120.frame_interval_ns())),
        None
    );

    spring.set_target(100.0, 0);
    assert_eq!(spring.next_deadline_ms(0), Some(0));
    assert_eq!(
        spring.next_deadline_ns(0, Some(DisplayRefreshRate::Hz120.frame_interval_ns())),
        Some(DisplayRefreshRate::Hz120.frame_interval_ns())
    );

    let mut now = 0_u64;
    for _ in 0..8 {
        now += 8;
        spring.step(now);
    }
    let mid_val = spring.value;
    let mid_vel = spring.velocity;
    assert!(mid_val > 10.0 && mid_vel > 0.0);

    // Interrupt mid-flight back toward 20.0: position & velocity remain continuous.
    spring.set_target(20.0, now);
    assert_eq!(spring.value, mid_val);
    assert_eq!(spring.velocity, mid_vel);

    for _ in 0..250 {
        now += 8;
        spring.step(now);
        if spring.is_settled() {
            break;
        }
    }
    assert!(spring.is_settled());
    assert_eq!(spring.value, 20.0);
    assert_eq!(spring.next_deadline_ms(now), None);
}

#[test]
fn animated_reorder_smoothly_moves_promoted_hobby_row() {
    let mut reorder = AnimatedReorderState::new();
    reorder.reconcile(
        &[
            ("movies", 0.0),
            ("gaming", 64.0),
            ("music", 128.0),
            ("reading", 192.0),
        ],
        0,
    );
    assert!(!reorder.is_animating());

    // Reading jumps from 4th place (192px) to 2nd place (64px).
    reorder.reconcile(
        &[
            ("movies", 0.0),
            ("reading", 64.0),
            ("gaming", 128.0),
            ("music", 192.0),
        ],
        10,
    );
    assert!(reorder.is_animating());

    let mut now = 10_u64;
    now += 32;
    reorder.step(now);
    let mid = reorder.visual_y("reading").unwrap();
    assert!(mid < 192.0 && mid > 64.0);

    for _ in 0..200 {
        now += 8;
        reorder.step(now);
        if !reorder.is_animating() {
            break;
        }
    }
    assert!(!reorder.is_animating());
    assert!((reorder.visual_y("reading").unwrap() - 64.0).abs() < 0.5);
    assert_eq!(reorder.next_deadline_ms(now), None);
}

#[test]
fn coverflow_carousel_snaps_with_velocity_and_morphs_pagination_pill() {
    let mut carousel = CoverflowCarouselState::new(4);
    assert!((carousel.pagination_dot_width(0) - 22.0).abs() < 1e-3);
    assert!((carousel.pagination_dot_width(1) - 6.0).abs() < 1e-3);

    // Drag left by 90px on a 260px stride and flick left fast -> snaps to card 1.
    carousel.drag_by(-90.0, 260.0, 0);
    let mid_pose_0 = carousel.card_pose(0);
    let mid_pose_1 = carousel.card_pose(1);
    assert!(mid_pose_0.scale < 1.0);
    assert!(mid_pose_1.rotation_deg < 0.0);

    let target = carousel.release(-900.0, 260.0, 16);
    assert_eq!(target, 1);

    let mut now = 16_u64;
    for _ in 0..250 {
        now += 8;
        carousel.step(now);
        if carousel.next_deadline_ms(now).is_none() {
            break;
        }
    }
    assert_eq!(carousel.active_index(), 1);
    assert!((carousel.pagination_dot_width(1) - 22.0).abs() < 0.2);
    assert!((carousel.pagination_dot_width(0) - 6.0).abs() < 0.2);
}

#[test]
fn sheet_transition_opens_and_dismisses_to_rest() {
    let mut sheet = SheetTransitionState::new();
    sheet.open(0);
    let mut now = 0_u64;
    for _ in 0..200 {
        now += 8;
        sheet.step(now);
        if sheet.next_deadline_ms(now).is_none() {
            break;
        }
    }
    assert!(sheet.is_open());
    assert!((sheet.progress() - 1.0).abs() < 0.01);

    sheet.dismiss(now);
    for _ in 0..200 {
        now += 8;
        sheet.step(now);
        if sheet.next_deadline_ms(now).is_none() {
            break;
        }
    }
    assert!(!sheet.is_open());
    assert!(sheet.progress() < 0.01);
}
