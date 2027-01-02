use std::time::Duration;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Transform;
use ironside_core::style::{Color, Style, StyleTransition, TransitionEasing};
use ironside_core::types::WidgetId;
use ironside_engine::runtime::{
    DisplayRefreshRate, Easing, Runtime, RuntimeDirtyFlags, SpringConfig, StaggerDirection,
    StaggerSequence, TransitionSpec, animation_layer_for_property, is_compositor_property,
};
use ironside_reactivity::Signal;

use crate::{DummyRoot, NS_PER_MS, step_runtime_at_rate_to};

struct DeclarativeCard {
    active: Signal<bool>,
}
impl Component for DeclarativeCard {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let on = self.active.get();
        let style = Style {
            opacity: Some(if on { 1.0 } else { 0.25 }),
            background_color: Some(if on {
                Color::rgb(220, 40, 60)
            } else {
                Color::rgb(20, 40, 60)
            }),
            transform: Some(if on {
                Transform::translate(48.0, 0.0)
            } else {
                Transform::identity()
            }),
            transition: Some(StyleTransition::new(200, TransitionEasing::EaseInOut)),
            ..Style::default()
        };
        WidgetNode::container(vec![WidgetNode::text("card")]).with_style(style)
    }
}

#[test]
fn mid_flight_retargeting_preserves_position_and_velocity_continuity() {
    let mut rt = Runtime::new();
    let id = rt.mount(DummyRoot);
    rt.set_display_refresh_rate(DisplayRefreshRate::Hz120);

    rt.start_spring_transition(id, "translate_x", 0.0, 200.0, SpringConfig::bouncy());
    rt.advance_to_ns(60 * NS_PER_MS);
    let pos_before = rt.sample_scalar_transition(id, "translate_x").unwrap();
    let vel_before = rt.sample_spring_velocity(id, "translate_x").unwrap();
    assert!(pos_before > 20.0 && pos_before < 190.0);
    assert!(
        vel_before > 100.0,
        "expected strong forward velocity, got {vel_before}"
    );

    // Retarget backwards while switching SpringConfig mid-flight: zero position/velocity jump!
    rt.start_spring_transition(id, "translate_x", 0.0, 30.0, SpringConfig::gentle());
    let pos_after = rt.sample_scalar_transition(id, "translate_x").unwrap();
    let vel_after = rt.sample_spring_velocity(id, "translate_x").unwrap();
    assert!((pos_after - pos_before).abs() < 1e-4);
    assert!((vel_after - vel_before).abs() < 1e-3);

    // Positive momentum carries slightly past pos_before right after retargeting before reversing.
    rt.advance_to_ns(64 * NS_PER_MS);
    let pos_carry = rt.sample_scalar_transition(id, "translate_x").unwrap();
    assert!(pos_carry > pos_before);

    // Settles cleanly at new target 30.0 with zero idle deadline.
    step_runtime_at_rate_to(&mut rt, DisplayRefreshRate::Hz120, 2_500 * NS_PER_MS);
    assert!(!rt.has_active_transitions());
    assert_eq!(rt.next_deadline_ns(), None);

    // Interrupting a timed cubic-bezier transition with a spring inherits instantaneous velocity.
    let start_ns = rt.now_ns();
    rt.start_scalar_transition(
        id,
        "translate_y",
        0.0,
        200.0,
        TransitionSpec::new(Duration::from_millis(200), Easing::Linear),
    );
    rt.advance_to_ns(start_ns + 100 * NS_PER_MS);
    let timed_pos = rt.sample_scalar_transition(id, "translate_y").unwrap();
    assert!((timed_pos - 100.0).abs() < 1e-3);
    rt.start_spring_transition(id, "translate_y", 0.0, 20.0, SpringConfig::snappy());
    let handoff_pos = rt.sample_scalar_transition(id, "translate_y").unwrap();
    let handoff_vel = rt.sample_spring_velocity(id, "translate_y").unwrap();
    assert!((handoff_pos - timed_pos).abs() < 1e-3);
    assert!(
        (handoff_vel - 1000.0).abs() < 5.0,
        "expected ~1000 units/s inherited velocity from linear 200u/0.2s track, got {handoff_vel}"
    );
}

#[test]
fn stagger_choreography_directions_and_zero_spurious_gap_redraws() {
    let forward = StaggerSequence::new(4, Duration::from_millis(50), Duration::from_millis(100))
        .with_easing(Easing::Linear);
    assert_eq!(forward.item_start_ns(0), 0);
    assert_eq!(forward.item_start_ns(1), 100 * NS_PER_MS);
    assert_eq!(forward.total_duration_ns(), 350 * NS_PER_MS);

    let reverse = forward.with_direction(StaggerDirection::Reverse);
    assert_eq!(reverse.item_start_ns(3), 0);
    assert_eq!(reverse.item_start_ns(0), 300 * NS_PER_MS);

    let center = StaggerSequence::new(5, Duration::from_millis(50), Duration::from_millis(40))
        .with_direction(StaggerDirection::FromCenter);
    assert_eq!(center.item_start_ns(2), 0);
    assert_eq!(center.item_start_ns(1), center.item_start_ns(3));
    assert_eq!(center.item_start_ns(0), center.item_start_ns(4));
    assert!(center.item_start_ns(0) > center.item_start_ns(1));

    // Gap test: item 0 runs [0, 50ms], item 1 runs [100ms, 150ms].
    let mut rt = Runtime::new();
    let _ = rt.mount(DummyRoot);
    let _ = rt.take_dirty_flags();
    let ids = [WidgetId::new(10), WidgetId::new(11)];
    let gap_seq = StaggerSequence::new(2, Duration::from_millis(50), Duration::from_millis(100));
    rt.start_stagger_scalar(
        &[(ids[0], 0.0, 1.0), (ids[1], 0.0, 1.0)],
        "opacity",
        gap_seq,
    );
    let _ = rt.take_dirty_flags();

    // At 50ms item 0 finishes; next deadline must jump straight to item 1's start (100ms).
    rt.advance_to_ns(50 * NS_PER_MS);
    assert!(
        rt.take_dirty_flags()
            .contains(RuntimeDirtyFlags::TRANSITION)
    );
    assert_eq!(rt.next_deadline_ns(), Some(100 * NS_PER_MS));

    // Ticking inside the idle gap [50ms, 100ms) emits zero spurious redraw dirty flags.
    rt.advance_to_ns(75 * NS_PER_MS);
    assert!(!rt.has_visual_dirty());
    assert_eq!(rt.sample_scalar_transition(ids[1], "opacity"), Some(0.0));

    // At 125ms item 1 is halfway; at 150ms all done with zero idle deadline.
    rt.advance_to_ns(125 * NS_PER_MS);
    assert!((rt.sample_scalar_transition(ids[1], "opacity").unwrap() - 0.5).abs() < 1e-4);
    rt.advance_to_ns(150 * NS_PER_MS);
    assert!(!rt.has_active_transitions());
    assert_eq!(rt.next_deadline_ns(), None);
}

#[test]
fn compositor_layer_animations_skip_relayout_while_layout_properties_mark_layout_dirty() {
    assert!(is_compositor_property("opacity"));
    assert!(is_compositor_property("transform"));
    assert!(is_compositor_property("background_color"));
    assert!(!is_compositor_property("width"));
    assert_ne!(
        animation_layer_for_property("opacity"),
        animation_layer_for_property("height")
    );

    let active = Signal::new(false);
    let mut rt = Runtime::new();
    let root_id = rt.mount(DeclarativeCard { active });
    let _ = rt.take_dirty_flags();

    // Flip reactive signal to trigger declarative opacity/background_color/transform transitions.
    active.set(true);
    rt.update();
    let _ = rt.take_dirty_flags();

    // Subsequent transition frames MUST NOT request layout recomputation!
    rt.advance_to_ns(100 * NS_PER_MS);
    let dirty = rt.dirty_flags();
    let motion_dirty = rt.motion_dirty_state();
    assert!(dirty.contains(RuntimeDirtyFlags::TRANSITION));
    assert!(
        !dirty.needs_layout(),
        "compositor transition must skip Taffy relayout"
    );
    assert!(motion_dirty.is_compositor_only());
    assert!(rt.sample_scalar_transition(root_id, "opacity").is_some());
    assert!(
        rt.sample_color_transition(root_id, "background_color")
            .is_some()
    );
    assert!(
        rt.sample_transform_transition(root_id, "transform")
            .is_some()
    );
    let _ = rt.take_dirty_flags();

    // Layout-affecting property ("width") marks layout_dirty = true.
    rt.start_scalar_transition(
        root_id,
        "width",
        100.0,
        240.0,
        TransitionSpec::new(Duration::from_millis(200), Easing::Linear),
    );
    let _ = rt.take_dirty_flags();
    rt.advance_to_ns(150 * NS_PER_MS);
    let width_dirty = rt.motion_dirty_state();
    assert!(width_dirty.layout_dirty);
    assert!(!width_dirty.is_compositor_only());
}
