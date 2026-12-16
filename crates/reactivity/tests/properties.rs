//! Property tests for `ironside-reactivity` invariants and historical bug regressions (commit `30a0762`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ironside_reactivity::{Subscription, signal, split_signal, with_observer};
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum SubOp {
    Subscribe,
    Cancel(usize),
    WriteViaSignal(i32),
    WriteViaWriter(i32),
}

fn sub_op_strategy() -> impl Strategy<Value = SubOp> {
    prop_oneof![
        3 => Just(SubOp::Subscribe),
        2 => (0usize..32).prop_map(SubOp::Cancel),
        3 => any::<i32>().prop_map(SubOp::WriteViaSignal),
        3 => any::<i32>().prop_map(SubOp::WriteViaWriter),
    ]
}

proptest! {
    /// Regression for commit `30a0762`: `WriteSignal::set` must notify subscribers identically to
    /// `Signal::set`, preserving exact FIFO notification order across arbitrary subscribe/cancel sequences.
    #[test]
    fn prop_write_signal_and_signal_set_notify_identically_in_fifo_order(
        ops in prop::collection::vec(sub_op_strategy(), 1..80),
    ) {
        let sig = signal(0i32);
        let (read, write) = split_signal(sig.clone());
        let log: Rc<RefCell<Vec<(usize, i32)>>> = Rc::new(RefCell::new(Vec::new()));
        let mut live_subs: Vec<(usize, Subscription)> = Vec::new();
        let mut next_id = 0usize;

        for op in ops {
            match op {
                SubOp::Subscribe => {
                    let id = next_id;
                    next_id += 1;
                    let log_cb = Rc::clone(&log);
                    let read_cb = read.clone();
                    let sub = if id % 2 == 0 {
                        sig.subscribe(move || log_cb.borrow_mut().push((id, read_cb.get())))
                    } else {
                        read.subscribe(move || log_cb.borrow_mut().push((id, read_cb.get())))
                    };
                    live_subs.push((id, sub));
                }
                SubOp::Cancel(raw_idx) => {
                    if !live_subs.is_empty() {
                        let idx = raw_idx % live_subs.len();
                        let (_, sub) = live_subs.remove(idx);
                        if raw_idx % 2 == 0 {
                            sub.unsubscribe();
                        } else {
                            drop(sub);
                        }
                    }
                }
                SubOp::WriteViaSignal(v) | SubOp::WriteViaWriter(v) => {
                    log.borrow_mut().clear();
                    if matches!(op, SubOp::WriteViaSignal(_)) {
                        sig.set(v);
                    } else {
                        write.set(v);
                    }
                    prop_assert_eq!(sig.get(), v);
                    prop_assert_eq!(read.get(), v);
                    let expected_log: Vec<(usize, i32)> =
                        live_subs.iter().map(|(id, _)| (*id, v)).collect();
                    let actual_log = log.borrow().clone();
                    prop_assert_eq!(actual_log, expected_log);
                }
            }
        }
    }

    /// Regression for commit `30a0762`: re-entrant reads, writes, subscribes, and cancellations
    /// inside notification callbacks must never panic with `RefCell` borrow conflicts.
    #[test]
    fn prop_reentrant_callbacks_never_panic_and_respect_cancellation(
        values in prop::collection::vec(1i32..20, 1..15),
        cancel_second_on_first in any::<bool>(),
        reentrant_write in any::<bool>(),
    ) {
        let sig = signal(0i32);
        let first_hits = Rc::new(Cell::new(0usize));
        let second_hits = Rc::new(Cell::new(0usize));
        let dynamic_hits = Rc::new(Cell::new(0usize));
        let second_sub: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));
        let dynamic_subs: Rc<RefCell<Vec<Subscription>>> = Rc::new(RefCell::new(Vec::new()));
        let depth = Rc::new(Cell::new(0usize));

        let sig_cb = sig.clone();
        let first_hits_cb = Rc::clone(&first_hits);
        let second_sub_cb = Rc::clone(&second_sub);
        let dynamic_subs_cb = Rc::clone(&dynamic_subs);
        let dynamic_hits_cb = Rc::clone(&dynamic_hits);
        let depth_cb = Rc::clone(&depth);

        let _first = sig.subscribe(move || {
            first_hits_cb.set(first_hits_cb.get() + 1);
            let cur = sig_cb.get();
            if cancel_second_on_first {
                if let Some(sub) = second_sub_cb.borrow_mut().take() {
                    sub.unsubscribe();
                }
            }
            if dynamic_subs_cb.borrow().len() < 4 {
                let dh = Rc::clone(&dynamic_hits_cb);
                dynamic_subs_cb.borrow_mut().push(sig_cb.subscribe(move || {
                    dh.set(dh.get() + 1);
                }));
            }
            if reentrant_write && depth_cb.get() == 0 {
                depth_cb.set(1);
                sig_cb.set(cur.wrapping_add(100));
                depth_cb.set(0);
            }
        });

        let second_hits_cb = Rc::clone(&second_hits);
        *second_sub.borrow_mut() = Some(sig.subscribe(move || {
            second_hits_cb.set(second_hits_cb.get() + 1);
        }));

        for v in &values {
            sig.set(*v);
        }

        if cancel_second_on_first {
            prop_assert_eq!(second_hits.get(), 0);
        } else {
            prop_assert!(second_hits.get() >= values.len());
        }
        prop_assert!(first_hits.get() >= values.len());
    }

    /// Observer invariant: nested `with_observer` scopes track only direct reads, deduplicate
    /// repeated reads of the same signal, and leave zero lingering subscriptions after drop or panic.
    #[test]
    fn prop_nested_observers_isolate_deduplicate_and_cleanup(
        outer_reads in prop::collection::vec(0usize..6, 0..12),
        inner_reads in prop::collection::vec(0usize..6, 0..12),
        inner_panics in any::<bool>(),
    ) {
        let signals: Vec<_> = (0i32..6).map(signal).collect();
        let outer_hits = Rc::new(Cell::new(0usize));
        let inner_hits = Rc::new(Cell::new(0usize));

        let outer_cb = Rc::clone(&outer_hits);
        let inner_cb = Rc::clone(&inner_hits);
        let (inner_sub_opt, outer_sub) = with_observer(
            move || outer_cb.set(outer_cb.get() + 1),
            || {
                for &idx in &outer_reads {
                    let _ = signals[idx].get();
                }
                let inner_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    with_observer(
                        move || inner_cb.set(inner_cb.get() + 1),
                        || {
                            for &idx in &inner_reads {
                                let _ = signals[idx].get();
                            }
                            if inner_panics {
                                panic!("intentional observer unwind");
                            }
                        },
                    )
                    .1
                }));
                inner_res.ok()
            },
        );

        let outer_set: std::collections::HashSet<usize> = outer_reads.iter().copied().collect();
        let inner_set: std::collections::HashSet<usize> = inner_reads.iter().copied().collect();

        for (idx, sig) in signals.iter().enumerate() {
            let before_outer = outer_hits.get();
            let before_inner = inner_hits.get();
            sig.set(1000 + idx as i32);

            let expected_outer_delta = usize::from(outer_set.contains(&idx));
            let expected_inner_delta = usize::from(!inner_panics && inner_set.contains(&idx));
            prop_assert_eq!(outer_hits.get() - before_outer, expected_outer_delta);
            prop_assert_eq!(inner_hits.get() - before_inner, expected_inner_delta);
        }

        drop(inner_sub_opt);
        drop(outer_sub);

        let outer_after = outer_hits.get();
        let inner_after = inner_hits.get();
        for (idx, sig) in signals.iter().enumerate() {
            sig.set(2000 + idx as i32);
        }
        prop_assert_eq!(outer_hits.get(), outer_after);
        prop_assert_eq!(inner_hits.get(), inner_after);
    }

    /// Multi-subscription observers share a single `SubscriberNode` across all tracked signals;
    /// cancelling or dropping them across arbitrary interleaved subscribe/cancel cycles must
    /// unlink every signal slot cleanly while preserving strict FIFO order and slot reuse safety.
    #[test]
    fn prop_multi_subscription_shared_node_cancellation_and_slot_reuse(
        signal_subsets in prop::collection::vec(prop::collection::vec(0usize..5, 2..6), 1..20),
        cancel_order in prop::collection::vec(0usize..20, 1..20),
    ) {
        let signals: Vec<_> = (0i32..5).map(signal).collect();
        let fired: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
        let mut live: Vec<(usize, std::collections::HashSet<usize>, Subscription)> = Vec::new();

        for (id, subset) in signal_subsets.into_iter().enumerate() {
            let fired_cb = Rc::clone(&fired);
            let (_, sub) = with_observer(
                move || fired_cb.borrow_mut().push(id),
                || {
                    for &sig_idx in &subset {
                        let _ = signals[sig_idx].get();
                    }
                },
            );
            let unique: std::collections::HashSet<usize> = subset.into_iter().collect();
            live.push((id, unique, sub));
        }

        for raw in cancel_order {
            if !live.is_empty() {
                let idx = raw % live.len();
                let (_, _, sub) = live.remove(idx);
                if raw % 2 == 0 {
                    sub.unsubscribe();
                } else {
                    drop(sub);
                }
            }
            for (sig_idx, sig) in signals.iter().enumerate() {
                fired.borrow_mut().clear();
                sig.set(raw as i32 + sig_idx as i32);
                let expected: Vec<usize> = live
                    .iter()
                    .filter(|(_, deps, _)| deps.contains(&sig_idx))
                    .map(|(id, _, _)| *id)
                    .collect();
                let actual = fired.borrow().clone();
                prop_assert_eq!(actual, expected);
            }
        }
    }
}

/// Verifies `Subscription::Multi` (shared `SubscriberNode`) under re-entrant self-cancellation,
/// cross-cancellation during a notification snapshot, and dropping a captured `Subscription`
/// inside the cancelled callback without `RefCell` borrow conflicts.
#[test]
fn multi_subscription_reentrant_self_and_cross_cancel_with_captured_drop() {
    let sig_a = signal(0i32);
    let sig_b = signal(0i32);
    let sig_c = signal(0i32);

    let self_hits = Rc::new(Cell::new(0usize));
    let victim_hits = Rc::new(Cell::new(0usize));
    let captured_hits = Rc::new(Cell::new(0usize));

    let self_sub_slot: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));
    let victim_sub_slot: Rc<RefCell<Option<Subscription>>> = Rc::new(RefCell::new(None));

    // Subscription captured inside victim's callback; dropped when victim's SubscriberNode drops.
    let captured_hits_cb = Rc::clone(&captured_hits);
    let captured_sub = sig_a.subscribe(move || {
        captured_hits_cb.set(captured_hits_cb.get() + 1);
    });

    // First multi-subscription: cancels itself AND cancels victim during sig_a notification.
    let self_hits_cb = Rc::clone(&self_hits);
    let self_sub_cb = Rc::clone(&self_sub_slot);
    let victim_sub_cb = Rc::clone(&victim_sub_slot);
    let (_, self_sub) = with_observer(
        move || {
            self_hits_cb.set(self_hits_cb.get() + 1);
            if let Some(sub) = self_sub_cb.borrow_mut().take() {
                sub.unsubscribe();
            }
            if let Some(victim) = victim_sub_cb.borrow_mut().take() {
                drop(victim);
            }
        },
        || {
            let _ = sig_a.get();
            let _ = sig_b.get();
        },
    );
    *self_sub_slot.borrow_mut() = Some(self_sub);

    // Second multi-subscription: also subscribed to sig_a, sig_b, sig_c and owns `captured_sub`.
    let victim_hits_cb = Rc::clone(&victim_hits);
    let (_, victim_sub) = with_observer(
        move || {
            let _keep_alive = &captured_sub;
            victim_hits_cb.set(victim_hits_cb.get() + 1);
        },
        || {
            let _ = sig_a.get();
            let _ = sig_b.get();
            let _ = sig_c.get();
        },
    );
    *victim_sub_slot.borrow_mut() = Some(victim_sub);

    // Triggering sig_a runs `self_sub` once, which cancels both itself and `victim_sub`
    // (dropping `captured_sub` cleanly). `victim_sub` must be skipped in this snapshot.
    sig_a.set(1);
    assert_eq!(self_hits.get(), 1);
    assert_eq!(victim_hits.get(), 0);
    // `captured_sub` was subscribed BEFORE `self_sub`, so it ran once before being dropped.
    assert_eq!(captured_hits.get(), 1);

    // Subsequent updates on all signals must not fire any cancelled subscriptions.
    sig_a.set(2);
    sig_b.set(2);
    sig_c.set(2);
    assert_eq!(self_hits.get(), 1);
    assert_eq!(victim_hits.get(), 0);
    assert_eq!(captured_hits.get(), 1);
}
