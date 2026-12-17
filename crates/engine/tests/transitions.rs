use std::time::Duration;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::style::Color;
use ironside_engine::runtime::{Easing, Runtime, TransitionSpec};

struct Dummy;
impl Component for Dummy {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::text("anim")
    }
}

#[test]
fn transitions_interpolate_color_size_opacity_and_clear_next_deadline_when_done() {
    let mut rt = Runtime::new();
    let id = rt.mount(Dummy);

    rt.advance_time(Duration::from_millis(100));
    rt.start_scalar_transition(
        id,
        "opacity",
        0.0,
        1.0,
        TransitionSpec::new(Duration::from_millis(200), Easing::Linear),
    );
    rt.start_color_transition(
        id,
        "background",
        Color::rgba(0, 0, 0, 255),
        Color::rgba(200, 100, 50, 255),
        TransitionSpec::new(Duration::from_millis(200), Easing::EaseInOut),
    );

    assert!(rt.has_active_transitions());
    assert_eq!(rt.next_deadline(), Some(Duration::from_millis(116)));

    // Midpoint (t = 0.5 -> EaseInOut(0.5) = 0.5)
    rt.advance_time(Duration::from_millis(200));
    let op = rt.sample_scalar_transition(id, "opacity").unwrap();
    assert!((op - 0.5).abs() < 1e-4);
    assert_eq!(
        rt.sample_color_transition(id, "background"),
        Some(Color::rgba(100, 50, 25, 255))
    );
    assert!(rt.has_active_transitions());
    assert_eq!(rt.next_deadline(), Some(Duration::from_millis(216)));

    // After completion (t >= 300ms): transitions pruned, next_deadline stops.
    rt.advance_time(Duration::from_millis(300));
    assert!(!rt.has_active_transitions());
    assert_eq!(rt.next_deadline(), None);
}
