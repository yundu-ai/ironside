use ironside_core::types::WidgetId;

use super::{
    ArenaOutcome, ArenaParticipant, ArenaRecognizerKind, AxisScrollPhysics, GestureArena,
    NestedScrollContainer, ScreenEdge, ScrollAxisLock, ScrollPhysicsProfile,
    resolve_nested_scroll_delta,
};

fn standard_participants() -> Vec<ArenaParticipant> {
    vec![
        ArenaParticipant {
            id: 1,
            kind: ArenaRecognizerKind::Tap,
            axis_lock: ScrollAxisLock::None,
        },
        ArenaParticipant {
            id: 2,
            kind: ArenaRecognizerKind::DoubleTap,
            axis_lock: ScrollAxisLock::None,
        },
        ArenaParticipant {
            id: 3,
            kind: ArenaRecognizerKind::LongPress,
            axis_lock: ScrollAxisLock::None,
        },
        ArenaParticipant {
            id: 4,
            kind: ArenaRecognizerKind::VerticalDrag,
            axis_lock: ScrollAxisLock::Vertical,
        },
        ArenaParticipant {
            id: 5,
            kind: ArenaRecognizerKind::HorizontalDrag,
            axis_lock: ScrollAxisLock::Horizontal,
        },
        ArenaParticipant {
            id: 6,
            kind: ArenaRecognizerKind::PinchScale,
            axis_lock: ScrollAxisLock::Both,
        },
        ArenaParticipant {
            id: 7,
            kind: ArenaRecognizerKind::EdgeBackSwipe,
            axis_lock: ScrollAxisLock::Horizontal,
        },
    ]
}

#[test]
fn vertical_drag_wins_and_cancels_tap_and_long_press() {
    let mut arena = GestureArena::default();
    let participants = standard_participants();
    assert_eq!(
        arena.on_pointer_down(1, (100.0, 200.0), 390.0, 0, &participants),
        ArenaOutcome::Pending
    );
    let outcome = arena.on_pointer_move(1, (102.0, 215.0), 16);
    match outcome {
        ArenaOutcome::Winner { id, kind, canceled } => {
            assert_eq!(id, 4);
            assert_eq!(kind, ArenaRecognizerKind::VerticalDrag);
            assert!(canceled.contains(&1)); // Tap canceled
            assert!(canceled.contains(&3)); // LongPress canceled
            assert!(canceled.contains(&5)); // HorizontalDrag canceled
        }
        other => panic!("expected VerticalDrag winner, got {other:?}"),
    }
    // Subsequent pointer_up must not fire Tap.
    assert_eq!(
        arena.on_pointer_up(1, (102.0, 215.0), 32),
        ArenaOutcome::Pending
    );
}

#[test]
fn long_press_wins_at_500ms_and_cancels_tap() {
    let mut arena = GestureArena::default();
    let participants = standard_participants();
    arena.on_pointer_down(1, (150.0, 300.0), 390.0, 100, &participants);
    assert_eq!(arena.poll_time(450), ArenaOutcome::Pending);
    match arena.poll_time(600) {
        ArenaOutcome::Winner { id, kind, canceled } => {
            assert_eq!(id, 3);
            assert_eq!(kind, ArenaRecognizerKind::LongPress);
            assert!(canceled.contains(&1));
        }
        other => panic!("expected LongPress winner, got {other:?}"),
    }
}

#[test]
fn tap_and_double_tap_resolve_within_window() {
    let mut arena = GestureArena::default();
    let participants = standard_participants();

    arena.on_pointer_down(1, (120.0, 120.0), 390.0, 0, &participants);
    assert!(matches!(
        arena.on_pointer_up(1, (121.0, 121.0), 60),
        ArenaOutcome::Winner {
            kind: ArenaRecognizerKind::Tap,
            ..
        }
    ));

    arena.on_pointer_down(2, (122.0, 121.0), 390.0, 150, &participants);
    assert!(matches!(
        arena.on_pointer_up(2, (122.0, 121.0), 200),
        ArenaOutcome::Winner {
            kind: ArenaRecognizerKind::DoubleTap,
            ..
        }
    ));
}

#[test]
fn left_edge_horizontal_swipe_yields_to_os_back_gesture() {
    let mut arena = GestureArena::default();
    let participants = standard_participants();
    arena.on_pointer_down(1, (12.0, 400.0), 390.0, 0, &participants);
    match arena.on_pointer_move(1, (36.0, 402.0), 16) {
        ArenaOutcome::EdgeSwipeYielded { edge, canceled } => {
            assert_eq!(edge, ScreenEdge::Left);
            assert_eq!(canceled.len(), participants.len());
        }
        other => panic!("expected EdgeSwipeYielded, got {other:?}"),
    }
}

#[test]
fn rtl_edge_back_swipe_mirrors_from_left_to_right_edge() {
    use ironside_core::component::SwipeDirection;
    use ironside_core::style::LayoutDirection;

    let participants = standard_participants();
    let mut rtl_arena = GestureArena::default().with_layout_direction(LayoutDirection::Rtl);
    assert_eq!(rtl_arena.back_swipe_edge(), ScreenEdge::Right);

    // Right-edge swipe left triggers RTL OS back-swipe yield.
    rtl_arena.on_pointer_down(1, (382.0, 400.0), 390.0, 0, &participants);
    match rtl_arena.on_pointer_move(1, (356.0, 401.0), 16) {
        ArenaOutcome::EdgeSwipeYielded { edge, canceled } => {
            assert_eq!(edge, ScreenEdge::Right);
            assert_eq!(canceled.len(), participants.len());
        }
        other => panic!("expected right-edge EdgeSwipeYielded in RTL, got {other:?}"),
    }

    // Left-edge swipe right does NOT trigger back-swipe in RTL; horizontal drag wins instead.
    rtl_arena.reset();
    rtl_arena.on_pointer_down(2, (8.0, 400.0), 390.0, 50, &participants);
    assert!(matches!(
        rtl_arena.on_pointer_move(2, (36.0, 401.0), 66),
        ArenaOutcome::Winner {
            kind: ArenaRecognizerKind::HorizontalDrag,
            ..
        }
    ));

    assert!(super::is_back_swipe_direction(
        SwipeDirection::Right,
        LayoutDirection::Ltr
    ));
    assert!(!super::is_back_swipe_direction(
        SwipeDirection::Left,
        LayoutDirection::Ltr
    ));
    assert!(super::is_back_swipe_direction(
        SwipeDirection::Left,
        LayoutDirection::Rtl
    ));
    assert!(!super::is_back_swipe_direction(
        SwipeDirection::Right,
        LayoutDirection::Rtl
    ));
}

#[test]
fn two_finger_pinch_preempts_single_finger_recognizers() {
    let mut arena = GestureArena::default();
    let participants = standard_participants();
    arena.on_pointer_down(1, (100.0, 200.0), 390.0, 0, &participants);
    arena.on_pointer_down(2, (200.0, 200.0), 390.0, 4, &participants);
    match arena.on_pointer_move(2, (230.0, 200.0), 16) {
        ArenaOutcome::Winner { id, kind, canceled } => {
            assert_eq!(id, 6);
            assert_eq!(kind, ArenaRecognizerKind::PinchScale);
            assert!(canceled.contains(&1));
            assert!(canceled.contains(&4));
        }
        other => panic!("expected PinchScale winner, got {other:?}"),
    }
}

#[test]
fn nested_scroll_hands_off_remaining_delta_and_locks_disallowed_axis() {
    let inner = NestedScrollContainer {
        id: WidgetId::new(10),
        axis_lock: ScrollAxisLock::Vertical,
        offset: (0.0, 90.0),
        max_offset: (0.0, 100.0),
    };
    let outer = NestedScrollContainer {
        id: WidgetId::new(20),
        axis_lock: ScrollAxisLock::Vertical,
        offset: (0.0, 50.0),
        max_offset: (0.0, 200.0),
    };
    let res = resolve_nested_scroll_delta(&[inner, outer], (40.0, 35.0));
    assert_eq!(res.consumed.len(), 2);
    assert_eq!(res.consumed[0], (WidgetId::new(10), (0.0, 10.0)));
    assert_eq!(res.consumed[1], (WidgetId::new(20), (0.0, 25.0)));
    // Disallowed horizontal delta is strictly zeroed out.
    assert_eq!(res.remaining, (0.0, 0.0));
}

#[test]
fn axis_locked_physics_blocks_horizontal_overscroll_and_settles_to_zero_idle() {
    let mut physics = AxisScrollPhysics::new(ScrollPhysicsProfile::ios(), ScrollAxisLock::Vertical);
    physics.set_viewport_dimensions(390.0, 844.0);

    // Diagonal overscroll drag: X must remain strictly 0, Y rubber-bands non-linearly.
    let offset = physics.drag_overscroll((60.0, 120.0));
    assert_eq!(offset.0, 0.0);
    assert!(offset.1 > 0.0 && offset.1 < 120.0);
    assert!(physics.next_deadline_ms(0).is_some());

    // Fling diagonally: X velocity strictly 0, Y decays to rest with zero idle deadline.
    physics.fling((800.0, 900.0), 0);
    assert_eq!(physics.velocity().0, 0.0);
    assert!(physics.velocity().1 > 0.0);

    let mut now = 0_u64;
    let mut moved_y = 0.0_f32;
    for _ in 0..400 {
        now += 8;
        let step = physics.step(now);
        assert_eq!(step.0, 0.0);
        moved_y += step.1;
        if physics.next_deadline_ms(now).is_none() {
            break;
        }
    }
    assert!(moved_y > 100.0);
    assert_eq!(physics.overscroll_offset(), (0.0, 0.0));
    assert_eq!(physics.next_deadline_ms(now), None);
}

#[test]
fn recognizes_pinch_and_rotate_with_two_fingers() {
    use ironside_core::component::GestureKind;
    use std::time::Duration;

    let mut rec = super::GestureRecognizer::new();
    rec.on_touch_down(1, (100.0, 100.0), Duration::from_millis(0));
    rec.on_touch_down(2, (200.0, 100.0), Duration::from_millis(5));
    let events = rec.on_touch_move(2, (300.0, 100.0), Duration::from_millis(20));
    assert!(events.iter().any(|g| matches!(
        g,
        GestureKind::Pinch { scale, .. } if (*scale - 2.0).abs() < 0.01
    )));
}

#[test]
fn recognizes_swipe_and_long_press() {
    use ironside_core::component::{GestureKind, SwipeDirection};
    use std::time::Duration;

    let mut rec = super::GestureRecognizer::new();
    rec.on_touch_down(1, (20.0, 20.0), Duration::from_millis(0));
    let up = rec.on_touch_up(1, (140.0, 24.0), Duration::from_millis(100));
    assert!(matches!(
        up.as_slice(),
        [GestureKind::Swipe {
            direction: SwipeDirection::Right,
            ..
        }]
    ));

    rec.on_touch_down(2, (50.0, 50.0), Duration::from_millis(200));
    assert!(rec.poll_time(Duration::from_millis(600)).is_empty());
    let lp = rec.poll_time(Duration::from_millis(750));
    assert!(matches!(lp.as_slice(), [GestureKind::LongPress { .. }]));
}
