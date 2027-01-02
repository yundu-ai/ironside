use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;

#[test]
fn test_signal_basic() {
    let sig = Signal::new(5);
    assert_eq!(sig.get(), 5);
    sig.set(10);
    assert_eq!(sig.get(), 10);
}

#[test]
fn test_write_signal_notifies_like_signal_set() {
    let sig = signal(0);
    let (read, write) = split_signal(sig);

    let sig_hits = Rc::new(Cell::new(0));
    let read_hits = Rc::new(Cell::new(0));

    let sig_hits_cb = Rc::clone(&sig_hits);
    let _sub1 = sig.subscribe(move || sig_hits_cb.set(sig_hits_cb.get() + 1));

    let read_hits_cb = Rc::clone(&read_hits);
    let _sub2 = read.subscribe(move || read_hits_cb.set(read_hits_cb.get() + 1));

    sig.set(1);
    assert_eq!(sig_hits.get(), 1);
    assert_eq!(read_hits.get(), 1);

    write.set(2);
    assert_eq!(sig_hits.get(), 2);
    assert_eq!(read_hits.get(), 2);
    assert_eq!(read.get(), 2);
}

#[test]
fn test_subscription_unsubscribe_and_drop_cancel_notifications() {
    let sig = signal(0);
    let explicit_hits = Rc::new(Cell::new(0));
    let drop_hits = Rc::new(Cell::new(0));

    let explicit_cb = Rc::clone(&explicit_hits);
    let sub_explicit = sig.subscribe(move || explicit_cb.set(explicit_cb.get() + 1));

    let drop_cb = Rc::clone(&drop_hits);
    let sub_drop = sig.subscribe(move || drop_cb.set(drop_cb.get() + 1));

    sig.set(1);
    assert_eq!(explicit_hits.get(), 1);
    assert_eq!(drop_hits.get(), 1);

    sub_explicit.unsubscribe();
    sig.set(2);
    assert_eq!(explicit_hits.get(), 1);
    assert_eq!(drop_hits.get(), 2);

    drop(sub_drop);
    sig.set(3);
    assert_eq!(explicit_hits.get(), 1);
    assert_eq!(drop_hits.get(), 2);
}

#[test]
fn test_subscriber_can_read_same_signal_without_panic() {
    let sig = signal(1);
    let observed = Rc::new(RefCell::new(Vec::new()));

    let observed_cb = Rc::clone(&observed);
    let _sub = sig.subscribe(move || {
        observed_cb.borrow_mut().push(sig.get());
    });

    sig.set(42);
    sig.set(99);
    assert_eq!(*observed.borrow(), vec![42, 99]);
}

#[test]
fn test_subscriber_can_write_and_subscribe_reentrantly() {
    let sig = signal(0);
    let extra_sub: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));
    let extra_hits = Rc::new(Cell::new(0));

    let extra_sub_cb = Rc::clone(&extra_sub);
    let extra_hits_cb = Rc::clone(&extra_hits);
    let _sub = sig.subscribe(move || {
        if sig.get() == 1 {
            let hits = Rc::clone(&extra_hits_cb);
            *extra_sub_cb.borrow_mut() = Some(sig.subscribe(move || {
                hits.set(hits.get() + 1);
            }));
            sig.set(2);
        }
    });

    sig.set(1);
    assert_eq!(sig.get(), 2);
    assert_eq!(extra_hits.get(), 1);
}

#[test]
fn test_subscriber_can_cancel_later_subscriber_during_notification() {
    let sig = signal(0);
    let second_sub: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));
    let second_hits = Rc::new(Cell::new(0));

    let second_sub_cb = Rc::clone(&second_sub);
    let _first = sig.subscribe(move || {
        if let Some(sub) = second_sub_cb.borrow_mut().take() {
            sub.unsubscribe();
        }
    });

    let second_hits_cb = Rc::clone(&second_hits);
    *second_sub.borrow_mut() = Some(sig.subscribe(move || {
        second_hits_cb.set(second_hits_cb.get() + 1);
    }));

    sig.set(1);
    assert_eq!(second_hits.get(), 0);
}

#[test]
fn test_with_observer_tracks_signal_and_read_signal_and_ignores_outside_reads() {
    let tracked_sig = signal(10);
    let split_sig = signal(20);
    let (read_sig, write_sig) = split_signal(split_sig);
    let untracked_sig = signal(30);

    let _ = untracked_sig.get();

    let hits = Rc::new(Cell::new(0));
    let hits_cb = Rc::clone(&hits);
    let (sum, sub) = with_observer(
        move || hits_cb.set(hits_cb.get() + 1),
        || tracked_sig.get() + read_sig.get(),
    );
    assert_eq!(sum, 30);

    let _ = untracked_sig.get();

    untracked_sig.set(31);
    assert_eq!(hits.get(), 0);

    tracked_sig.set(11);
    assert_eq!(hits.get(), 1);

    write_sig.set(21);
    assert_eq!(hits.get(), 2);

    sub.unsubscribe();
    tracked_sig.set(12);
    write_sig.set(22);
    assert_eq!(hits.get(), 2);
}

#[test]
fn test_with_observer_deduplicates_repeated_reads_of_same_signal() {
    let sig = signal(1);
    let (read, write) = split_signal(sig);

    let hits = Rc::new(Cell::new(0));
    let hits_cb = Rc::clone(&hits);
    let (total, sub) = with_observer(
        move || hits_cb.set(hits_cb.get() + 1),
        || sig.get() + sig.get() + read.get(),
    );
    assert_eq!(total, 3);

    sig.set(2);
    assert_eq!(hits.get(), 1);

    write.set(3);
    assert_eq!(hits.get(), 2);

    drop(sub);
    sig.set(4);
    assert_eq!(hits.get(), 2);
}

#[test]
fn test_nested_observer_scopes_isolate_dependencies() {
    let outer_before = signal(1);
    let inner_only = signal(2);
    let outer_after = signal(3);
    let shared = signal(4);

    let outer_hits = Rc::new(Cell::new(0));
    let inner_hits = Rc::new(Cell::new(0));

    let outer_cb = Rc::clone(&outer_hits);
    let inner_cb = Rc::clone(&inner_hits);
    let ((outer_sum, inner_sub), outer_sub) = with_observer(
        move || outer_cb.set(outer_cb.get() + 1),
        || {
            let a = outer_before.get() + shared.get();
            let (b, inner_sub) = with_observer(
                move || inner_cb.set(inner_cb.get() + 1),
                || inner_only.get() + shared.get(),
            );
            let c = outer_after.get();
            (a + b + c, inner_sub)
        },
    );
    assert_eq!(outer_sum, 14);

    inner_only.set(20);
    assert_eq!(inner_hits.get(), 1);
    assert_eq!(outer_hits.get(), 0);

    outer_before.set(10);
    assert_eq!(inner_hits.get(), 1);
    assert_eq!(outer_hits.get(), 1);

    outer_after.set(30);
    assert_eq!(inner_hits.get(), 1);
    assert_eq!(outer_hits.get(), 2);

    shared.set(40);
    assert_eq!(inner_hits.get(), 2);
    assert_eq!(outer_hits.get(), 3);

    inner_sub.unsubscribe();
    inner_only.set(21);
    shared.set(41);
    assert_eq!(inner_hits.get(), 2);
    assert_eq!(outer_hits.get(), 4);

    outer_sub.unsubscribe();
    outer_before.set(11);
    outer_after.set(31);
    shared.set(42);
    assert_eq!(outer_hits.get(), 4);
}

#[cfg(panic = "unwind")]
#[test]
fn test_with_observer_restores_stack_and_cleans_up_on_panic() {
    let sig_before_panic = signal(1);
    let sig_after_panic = signal(2);
    let panic_hits = Rc::new(Cell::new(0));
    let next_hits = Rc::new(Cell::new(0));

    let panic_cb = Rc::clone(&panic_hits);
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = with_observer(
            move || panic_cb.set(panic_cb.get() + 1),
            || {
                let _ = sig_before_panic.get();
                panic!("simulated observer failure");
            },
        );
    }));
    assert!(res.is_err());

    sig_before_panic.set(10);
    assert_eq!(panic_hits.get(), 0);

    let _ = sig_after_panic.get();
    sig_after_panic.set(20);
    assert_eq!(panic_hits.get(), 0);

    let next_cb = Rc::clone(&next_hits);
    let (val, _sub) = with_observer(
        move || next_cb.set(next_cb.get() + 1),
        || sig_after_panic.get(),
    );
    assert_eq!(val, 20);
    sig_after_panic.set(21);
    assert_eq!(next_hits.get(), 1);
    assert_eq!(panic_hits.get(), 0);
}

#[test]
fn test_reads_inside_notification_callback_do_not_leak_to_outer_observer() {
    let trigger = signal(0);
    let leaked_candidate = signal(100);
    let outer_after = signal(200);
    let inner_cb_hits = Rc::new(Cell::new(0));
    let inner_cb_sub: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));

    let inner_hits_for_cb = Rc::clone(&inner_cb_hits);
    let inner_sub_for_cb = Rc::clone(&inner_cb_sub);
    let _trigger_sub = trigger.subscribe(move || {
        let _ = leaked_candidate.get();

        let hits = Rc::clone(&inner_hits_for_cb);
        let (_, sub) = with_observer(move || hits.set(hits.get() + 1), || leaked_candidate.get());
        *inner_sub_for_cb.borrow_mut() = Some(sub);
    });

    let outer_hits = Rc::new(Cell::new(0));
    let outer_cb = Rc::clone(&outer_hits);
    let (_, _outer_sub) = with_observer(
        move || outer_cb.set(outer_cb.get() + 1),
        || {
            trigger.set(1);
            let _ = outer_after.get();
        },
    );

    leaked_candidate.set(101);
    assert_eq!(outer_hits.get(), 0);
    assert_eq!(inner_cb_hits.get(), 1);

    outer_after.set(201);
    assert_eq!(outer_hits.get(), 1);
}

#[test]
fn test_subscription_does_not_keep_disposed_signal_alive() {
    struct DropFlag(Rc<Cell<bool>>);
    impl Drop for DropFlag {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }

    let dropped = Rc::new(Cell::new(false));
    let (sig, sub) = {
        let scope = Scope::new();
        scope.run(|| {
            let sig = signal(DropFlag(Rc::clone(&dropped)));
            let sub = sig.subscribe(|| {});
            (sig, sub)
        })
    };
    assert!(dropped.get());
    assert!(sig.is_disposed());
    sub.unsubscribe();

    let dropped_explicit = Rc::new(Cell::new(false));
    let sig2 = signal(DropFlag(Rc::clone(&dropped_explicit)));
    let sub2 = sig2.subscribe(|| {});
    assert!(!dropped_explicit.get());
    sig2.dispose();
    assert!(dropped_explicit.get());
    assert!(sig2.is_disposed());
    sub2.unsubscribe();
}

#[test]
fn test_arena_free_list_reuses_slot_id_and_bumps_generation_against_aba() {
    let first = Signal::new(String::from("v1"));
    let first_id = first.key.id;
    let first_gen = first.key.generation;

    first.dispose();
    assert!(first.is_disposed());
    assert_eq!(first.try_get(), None);

    let second = Signal::new(String::from("v2"));
    assert_eq!(
        second.key.id, first_id,
        "disposed slot must be reused from the arena free-list"
    );
    assert!(
        second.key.generation > first_gen,
        "reused slot must carry a strictly newer generation to prevent ABA"
    );

    // Stale handle must remain disposed and must not disturb the newly allocated occupant.
    assert!(first.is_disposed());
    assert_eq!(first.try_get(), None);
    assert!(!first.try_set(String::from("stale")));
    first.dispose();

    assert!(!second.is_disposed());
    assert_eq!(second.get(), "v2");
    second.dispose();
}

#[cfg(panic = "unwind")]
#[test]
fn test_inner_observer_panic_preserves_outer_observer() {
    let outer_sig = signal(1);
    let inner_sig = signal(2);
    let outer_hits = Rc::new(Cell::new(0));
    let inner_hits = Rc::new(Cell::new(0));

    let outer_cb = Rc::clone(&outer_hits);
    let inner_cb = Rc::clone(&inner_hits);
    let (_, _outer_sub) = with_observer(
        move || outer_cb.set(outer_cb.get() + 1),
        || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = with_observer(
                    move || inner_cb.set(inner_cb.get() + 1),
                    || {
                        let _ = inner_sig.get();
                        panic!("inner failure");
                    },
                );
            }));
            assert!(res.is_err());
            let _ = outer_sig.get();
        },
    );

    inner_sig.set(20);
    assert_eq!(inner_hits.get(), 0);
    assert_eq!(outer_hits.get(), 0);

    outer_sig.set(10);
    assert_eq!(outer_hits.get(), 1);
}

#[cfg(all(feature = "debug", debug_assertions))]
#[test]
fn debug_probes_emit_signal_write_and_effect_run_with_typed_fields() {
    use ironside_debug::{DebugEventKind, DebugLayer, DebugValue, LayerMask};

    ironside_debug::set_layer_mask(LayerMask::ALL);
    let _ = ironside_debug::drain_events();

    let sig = Signal::new(1u32);
    let hits = Rc::new(Cell::new(0));
    let hits_cb = Rc::clone(&hits);
    let _sub = sig.subscribe(move || hits_cb.set(hits_cb.get() + 1));

    sig.set(2);
    assert_eq!(hits.get(), 1);

    let events = ironside_debug::drain_events();
    let write_ev = events
        .iter()
        .find(|e| e.layer == DebugLayer::Reactivity && e.kind == DebugEventKind::SignalWrite)
        .expect("missing ui.signal.write");
    assert_eq!(write_ev.target, "ui.signal.write");
    assert!(write_ev.fields.iter().any(|(k, _)| k == "signal.id"));
    assert!(
        write_ev
            .fields
            .iter()
            .any(|(k, v)| k == "signal.subscribers" && *v == DebugValue::Int(1))
    );

    let effect_ev = events
        .iter()
        .find(|e| e.layer == DebugLayer::Reactivity && e.kind == DebugEventKind::EffectRun)
        .expect("missing ui.effect.run");
    assert_eq!(effect_ev.target, "ui.effect.run");
    assert!(effect_ev.fields.iter().any(|(k, _)| k == "signal.id"));
}
