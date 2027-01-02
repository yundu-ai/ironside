use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ironside_reactivity::{
    Effect, Memo, Scope, batch, on_cleanup, signal, split_signal, untrack, with_observer,
};

#[derive(Debug, PartialEq, Eq)]
struct CloneCounter {
    value: i32,
    clones: Rc<Cell<usize>>,
}

impl Clone for CloneCounter {
    fn clone(&self) -> Self {
        self.clones.set(self.clones.get() + 1);
        Self {
            value: self.value,
            clones: Rc::clone(&self.clones),
        }
    }
}

#[test]
fn signal_with_and_update_are_zero_copy_and_set_if_changed_short_circuits() {
    let clones = Rc::new(Cell::new(0usize));
    let sig = signal(CloneCounter {
        value: 10,
        clones: Rc::clone(&clones),
    });
    let (read, write) = split_signal(sig);

    let hits = Rc::new(Cell::new(0usize));
    let hits_cb = Rc::clone(&hits);
    let _sub = read.subscribe(move || hits_cb.set(hits_cb.get() + 1));

    let v = read.with(|c| c.value);
    assert_eq!(v, 10);
    assert_eq!(clones.get(), 0);

    let prev = write.update(|c| {
        let old = c.value;
        c.value = 25;
        old
    });
    assert_eq!(prev, 10);
    assert_eq!(sig.with(|c| c.value), 25);
    assert_eq!(clones.get(), 0);
    assert_eq!(hits.get(), 1);

    // Same value via set_if_changed should not notify.
    let changed = write.set_if_changed(CloneCounter {
        value: 25,
        clones: Rc::clone(&clones),
    });
    assert!(!changed);
    assert_eq!(hits.get(), 1);

    let changed = sig.set_if_changed(CloneCounter {
        value: 30,
        clones: Rc::clone(&clones),
    });
    assert!(changed);
    assert_eq!(hits.get(), 2);
    assert_eq!(clones.get(), 0);
}

#[test]
fn diamond_dependency_is_glitch_free_and_evaluates_once() {
    let a = signal(1i32);
    let b = Memo::new(move || a.get() * 2);
    let c = Memo::new(move || a.get() * 10);

    let d_evals = Rc::new(Cell::new(0usize));
    let d_evals_cb = Rc::clone(&d_evals);
    let d = Memo::new(move || {
        d_evals_cb.set(d_evals_cb.get() + 1);
        let bv = b.get();
        let cv = c.get();
        // Invariant: cv is always 5 * bv (no mixed old/new glitch).
        assert_eq!(cv, bv * 5, "glitch detected: b={bv}, c={cv}");
        bv + cv
    });

    let effect_runs = Rc::new(Cell::new(0usize));
    let observed = Rc::new(RefCell::new(Vec::new()));
    let effect_runs_cb = Rc::clone(&effect_runs);
    let observed_cb = Rc::clone(&observed);
    let _eff = Effect::new(move || {
        effect_runs_cb.set(effect_runs_cb.get() + 1);
        observed_cb.borrow_mut().push(d.get());
    });

    assert_eq!(d.get(), 12);
    assert_eq!(d_evals.get(), 1);
    assert_eq!(effect_runs.get(), 1);
    assert_eq!(*observed.borrow(), vec![12]);

    a.set(3);
    assert_eq!(d.get(), 36);
    assert_eq!(d_evals.get(), 2);
    assert_eq!(effect_runs.get(), 2);
    assert_eq!(*observed.borrow(), vec![12, 36]);

    a.set(5);
    assert_eq!(d.get(), 60);
    assert_eq!(d_evals.get(), 3);
    assert_eq!(effect_runs.get(), 3);
    assert_eq!(*observed.borrow(), vec![12, 36, 60]);
}

#[test]
fn memo_equality_cutoff_skips_downstream_memo_and_effect() {
    let source = signal(1i32);
    let parity = Memo::new(move || source.get() % 2);

    let downstream_evals = Rc::new(Cell::new(0usize));
    let d_evals_cb = Rc::clone(&downstream_evals);
    let label = Memo::new(move || {
        d_evals_cb.set(d_evals_cb.get() + 1);
        if parity.get() == 0 { "even" } else { "odd" }
    });

    let effect_runs = Rc::new(Cell::new(0usize));
    let eff_cb = Rc::clone(&effect_runs);
    let _eff = Effect::new(move || {
        let _ = label.get();
        eff_cb.set(eff_cb.get() + 1);
    });

    assert_eq!(label.get(), "odd");
    assert_eq!(downstream_evals.get(), 1);
    assert_eq!(effect_runs.get(), 1);

    // 1 -> 3 keeps parity == 1; downstream memo and effect must not re-run.
    source.set(3);
    assert_eq!(label.get(), "odd");
    assert_eq!(downstream_evals.get(), 1);
    assert_eq!(effect_runs.get(), 1);

    // 3 -> 4 flips parity to 0; downstream memo and effect run once.
    source.set(4);
    assert_eq!(label.get(), "even");
    assert_eq!(downstream_evals.get(), 2);
    assert_eq!(effect_runs.get(), 2);
}

#[test]
fn batch_coalesces_multiple_writes_and_untrack_prevents_tracking() {
    let a = signal(1i32);
    let b = signal(10i32);
    let ignored = signal(100i32);

    let runs = Rc::new(Cell::new(0usize));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let runs_cb = Rc::clone(&runs);
    let seen_cb = Rc::clone(&seen);
    let _eff = Effect::new(move || {
        runs_cb.set(runs_cb.get() + 1);
        let extra = untrack(|| ignored.get());
        seen_cb.borrow_mut().push(a.get() + b.get() + extra);
    });

    assert_eq!(runs.get(), 1);
    assert_eq!(*seen.borrow(), vec![111]);

    ignored.set(200);
    assert_eq!(runs.get(), 1);

    let sub_hits = Rc::new(Cell::new(0usize));
    let sub_hits_cb = Rc::clone(&sub_hits);
    let _sub = with_observer(
        move || sub_hits_cb.set(sub_hits_cb.get() + 1),
        || a.get() + b.get(),
    )
    .1;

    batch(|| {
        a.set(2);
        b.set(20);
        // Nested batch should still defer flush until outermost batch finishes.
        batch(|| {
            a.set(3);
            b.set(30);
        });
        assert_eq!(runs.get(), 1);
        assert_eq!(sub_hits.get(), 0);
    });

    assert_eq!(runs.get(), 2);
    assert_eq!(*seen.borrow(), vec![111, 233]);
    assert_eq!(sub_hits.get(), 1);
}

#[test]
fn scope_disposal_cleans_up_subscriptions_memos_effects_and_cleanups() {
    let sig = signal(1i32);
    let effect_runs = Rc::new(Cell::new(0usize));
    let cleanups = Rc::new(RefCell::new(Vec::new()));
    let sub_hits = Rc::new(Cell::new(0usize));

    let scope = Scope::new();
    let eff_runs_cb = Rc::clone(&effect_runs);
    let cleanups_eff = Rc::clone(&cleanups);
    let cleanups_scope = Rc::clone(&cleanups);
    let sub_hits_cb = Rc::clone(&sub_hits);

    scope.run(|| {
        let sub = sig.subscribe(move || sub_hits_cb.set(sub_hits_cb.get() + 1));
        scope.keep(sub);

        on_cleanup(move || cleanups_scope.borrow_mut().push("scope"));

        let _eff = Effect::new(move || {
            let v = sig.get();
            eff_runs_cb.set(eff_runs_cb.get() + 1);
            let log = Rc::clone(&cleanups_eff);
            on_cleanup(move || {
                log.borrow_mut()
                    .push(if v == 1 { "eff-1" } else { "eff-2" });
            });
        });
    });

    assert_eq!(effect_runs.get(), 1);
    assert!(cleanups.borrow().is_empty());

    sig.set(2);
    assert_eq!(effect_runs.get(), 2);
    assert_eq!(sub_hits.get(), 1);
    assert_eq!(*cleanups.borrow(), vec!["eff-1"]);

    scope.dispose();
    assert_eq!(*cleanups.borrow(), vec!["eff-1", "eff-2", "scope"]);

    // Further updates must not trigger disposed effect or subscription.
    sig.set(3);
    assert_eq!(effect_runs.get(), 2);
    assert_eq!(sub_hits.get(), 1);
}
