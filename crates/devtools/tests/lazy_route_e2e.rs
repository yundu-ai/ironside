//! End-to-end `TestHarness` tests for Ticket 10: `LazyRoute` deferred mounting,
//! zero pre-instantiation, `DestroyOnPop` `Scope` cleanup, and `KeepAlive` preservation.

use std::cell::Cell;
use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_devtools::harness::TestHarness;
use ironside_reactivity::{Signal, on_cleanup};
use ironside_widget::{LazyRoute, NavigationStack, RouteEntry, RouterView, text};

struct CounterRoute {
    label: String,
    counter: Signal<i32>,
}

impl Component for CounterRoute {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        text(format!("{}: {}", self.label, self.counter.get()))
    }
}

#[test]
fn lazy_route_defers_instantiation_and_honors_destroy_on_pop_vs_keep_alive() {
    let home_created = Rc::new(Cell::new(0usize));
    let details_created = Rc::new(Cell::new(0usize));
    let details_disposed = Rc::new(Cell::new(0usize));
    let tab_created = Rc::new(Cell::new(0usize));
    let tab_disposed = Rc::new(Cell::new(0usize));
    let tab_counter_slot: Rc<std::cell::RefCell<Option<Signal<i32>>>> =
        Rc::new(std::cell::RefCell::new(None));

    let hc = Rc::clone(&home_created);
    let dc = Rc::clone(&details_created);
    let dd = Rc::clone(&details_disposed);
    let tc = Rc::clone(&tab_created);
    let td = Rc::clone(&tab_disposed);
    let tslot = Rc::clone(&tab_counter_slot);

    let stack = NavigationStack::new(RouteEntry::new("/home", "Home"));
    let router = RouterView::lazy(
        stack.clone(),
        vec![
            LazyRoute::new("/home", move |_entry, _nav, _scope| {
                hc.set(hc.get() + 1);
                CounterRoute {
                    label: "Home".to_string(),
                    counter: Signal::new(0),
                }
            })
            .keep_alive(),
            LazyRoute::new("/details", move |_entry, _nav, _scope| {
                dc.set(dc.get() + 1);
                let dd_inner = Rc::clone(&dd);
                on_cleanup(move || {
                    dd_inner.set(dd_inner.get() + 1);
                });
                CounterRoute {
                    label: "Details".to_string(),
                    counter: Signal::new(10),
                }
            })
            .destroy_on_pop(),
            LazyRoute::new("/tab", move |_entry, _nav, _scope| {
                tc.set(tc.get() + 1);
                let td_inner = Rc::clone(&td);
                on_cleanup(move || {
                    td_inner.set(td_inner.get() + 1);
                });
                let sig = Signal::new(42);
                *tslot.borrow_mut() = Some(sig);
                CounterRoute {
                    label: "KeepAliveTab".to_string(),
                    counter: sig,
                }
            })
            .keep_alive(),
        ],
    );

    let mut harness = TestHarness::mount(router);

    // Unvisited routes must have ZERO factory calls at startup!
    assert_eq!(home_created.get(), 1);
    assert_eq!(details_created.get(), 0);
    assert_eq!(tab_created.get(), 0);

    // Navigate to `/details` (DestroyOnPop): factory runs once.
    stack.push(RouteEntry::new("/details", "Details"));
    harness.update();
    assert_eq!(details_created.get(), 1);
    assert_eq!(details_disposed.get(), 0);

    // Pop back to `/home`: `/details` Scope must be disposed immediately!
    let _ = stack.pop();
    harness.update();
    assert_eq!(details_disposed.get(), 1);
    assert_eq!(home_created.get(), 1, "KeepAlive /home must not rebuild");

    // Navigate to `/tab` (KeepAlive), mutate its Signal, switch away, and return:
    // state must be preserved with zero re-instantiation and zero disposal!
    stack.push(RouteEntry::new("/tab", "Tab"));
    harness.update();
    assert_eq!(tab_created.get(), 1);
    tab_counter_slot.borrow().as_ref().unwrap().set(99);
    harness.update();

    let _ = stack.pop();
    harness.update();
    assert_eq!(
        tab_disposed.get(),
        0,
        "KeepAlive route must not be disposed"
    );

    stack.push(RouteEntry::new("/tab", "Tab"));
    harness.update();
    assert_eq!(
        tab_created.get(),
        1,
        "KeepAlive route must not re-run factory on re-entry"
    );
    let scene = harness.scene();
    let has_preserved = scene.draw_calls.iter().any(|c| match c {
        ironside_core::scene::DrawCall::Text { text, .. } => text.contains("KeepAliveTab: 99"),
        _ => false,
    });
    assert!(
        has_preserved,
        "KeepAlive route must retain mutated reactive state across route switches"
    );
}
