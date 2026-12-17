use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerButton, PointerEvent, WidgetNode,
};
use ironside_engine::runtime::{DoubleClickConfig, Runtime};

struct ClickRecorder {
    counts: Rc<RefCell<Vec<u8>>>,
}

impl Component for ClickRecorder {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let counts = Rc::clone(&self.counts);
        ctx.on_event(move |event| {
            if let Event::Pointer(ptr) = event {
                counts.borrow_mut().push(ptr.click_count);
            }
            EventPropagation::Continue
        });
        WidgetNode::text("click me")
    }
}

#[test]
fn sans_io_clock_fires_timers_in_deadline_order_and_reports_next_deadline() {
    let mut rt = Runtime::new();
    assert_eq!(rt.now(), Duration::ZERO);
    assert_eq!(rt.next_deadline(), None);

    let fired = Rc::new(RefCell::new(Vec::<&'static str>::new()));

    let f1 = Rc::clone(&fired);
    let t_late = rt.schedule_timer(Duration::from_millis(300), move || {
        f1.borrow_mut().push("late");
    });

    let f2 = Rc::clone(&fired);
    let _t_early = rt.schedule_timer(Duration::from_millis(100), move || {
        f2.borrow_mut().push("early");
    });

    let f3 = Rc::clone(&fired);
    let t_cancel = rt.schedule_timer(Duration::from_millis(200), move || {
        f3.borrow_mut().push("cancelled");
    });

    assert_eq!(rt.next_deadline(), Some(Duration::from_millis(100)));
    assert!(rt.cancel_timer(t_cancel));
    assert!(!rt.cancel_timer(t_cancel));

    // Before earliest deadline: nothing fires.
    assert_eq!(rt.advance_time(Duration::from_millis(50)), 0);
    assert!(fired.borrow().is_empty());
    assert_eq!(rt.next_deadline(), Some(Duration::from_millis(100)));

    // At 100ms: only early fires; next deadline becomes 300ms.
    assert_eq!(rt.advance_time(Duration::from_millis(100)), 1);
    assert_eq!(*fired.borrow(), vec!["early"]);
    assert_eq!(rt.next_deadline(), Some(Duration::from_millis(300)));

    // At 500ms: late fires; queue becomes empty.
    assert_eq!(rt.advance_time(Duration::from_millis(500)), 1);
    assert_eq!(*fired.borrow(), vec!["early", "late"]);
    assert_eq!(rt.next_deadline(), None);
    let _ = t_late;
}

#[test]
fn double_and_triple_click_respect_time_distance_and_button_thresholds() {
    let counts = Rc::new(RefCell::new(Vec::new()));
    let mut rt = Runtime::new();
    rt.set_double_click_config(DoubleClickConfig {
        max_interval: Duration::from_millis(400),
        max_distance: 5.0,
    });
    let root_id = rt.mount(ClickRecorder {
        counts: Rc::clone(&counts),
    });

    // Click 1 at t=100ms, (10, 10) -> count 1
    rt.advance_time(Duration::from_millis(100));
    rt.dispatch_pointer(
        Some(root_id),
        PointerEvent::down(root_id, (10.0, 10.0), PointerButton::Left),
    )
    .unwrap();

    // Click 2 at t=350ms (delta 250ms <= 400ms), (13, 14) (dist 5.0 <= 5.0) -> count 2
    rt.advance_time(Duration::from_millis(350));
    rt.dispatch_pointer(
        Some(root_id),
        PointerEvent::down(root_id, (13.0, 14.0), PointerButton::Left),
    )
    .unwrap();

    // Click 3 at t=600ms (delta 250ms <= 400ms), (13, 14) -> count 3
    rt.advance_time(Duration::from_millis(600));
    rt.dispatch_pointer(
        Some(root_id),
        PointerEvent::down(root_id, (13.0, 14.0), PointerButton::Left),
    )
    .unwrap();

    // Click 4 at t=1100ms (delta 500ms > 400ms) -> resets to 1
    rt.advance_time(Duration::from_millis(1100));
    rt.dispatch_pointer(
        Some(root_id),
        PointerEvent::down(root_id, (13.0, 14.0), PointerButton::Left),
    )
    .unwrap();

    // Click 5 at t=1200ms, (30, 14) (dist 17.0 > 5.0) -> resets to 1
    rt.advance_time(Duration::from_millis(1200));
    rt.dispatch_pointer(
        Some(root_id),
        PointerEvent::down(root_id, (30.0, 14.0), PointerButton::Left),
    )
    .unwrap();

    // Click 6 at t=1300ms, Right button -> resets to 1
    rt.advance_time(Duration::from_millis(1300));
    rt.dispatch_pointer(
        Some(root_id),
        PointerEvent::down(root_id, (30.0, 14.0), PointerButton::Right),
    )
    .unwrap();

    assert_eq!(*counts.borrow(), vec![1, 2, 3, 1, 1, 1]);
}
