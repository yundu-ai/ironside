use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ironside_reactivity::{
    Effect, Memo, ReadSignal, Scope, Signal, WriteSignal, signal, unscoped, with_observer,
};

fn assert_copy<T: Copy>() {}

#[derive(Debug, PartialEq, Eq)]
struct DropProbe {
    label: String,
    drops: Rc<Cell<usize>>,
}

impl DropProbe {
    fn new(label: impl Into<String>, drops: &Rc<Cell<usize>>) -> Self {
        Self {
            label: label.into(),
            drops: Rc::clone(drops),
        }
    }
}

impl Drop for DropProbe {
    fn drop(&mut self) {
        self.drops.set(self.drops.get() + 1);
    }
}

#[test]
fn non_copy_values_produce_copy_handles_usable_across_multiple_closures_without_clone() {
    assert_copy::<Signal<String>>();
    assert_copy::<ReadSignal<Vec<i32>>>();
    assert_copy::<WriteSignal<String>>();
    assert_copy::<Memo<String>>();

    let scope = Scope::new();
    scope.run(|| {
        let name: Signal<String> = signal(String::from("Ironside"));
        let items: Signal<Vec<i32>> = signal(vec![1, 2, 3]);
        let (read_items, write_items) = items.split();
        let read_name: ReadSignal<String> = name.read_only();
        let write_name: WriteSignal<String> = name.write_only();

        let summary: Memo<String> = Memo::new(move || {
            let n = read_name.with(|s| s.clone());
            let count = read_items.with(Vec::len);
            format!("{n} ({count})")
        });

        let append_exclaim = move || name.update(|s| s.push('!'));
        let set_rust = write_name.setter(String::from("Rust"));
        let push_item = write_items.updater(|v| v.push(42));
        let inspect_summary = move || summary.get();

        assert_eq!(inspect_summary(), "Ironside (3)");
        append_exclaim();
        assert_eq!(inspect_summary(), "Ironside! (3)");
        push_item();
        assert_eq!(inspect_summary(), "Ironside! (4)");
        set_rust();
        assert_eq!(inspect_summary(), "Rust (4)");
        assert_eq!(summary.get_untracked(), "Rust (4)");

        // Original handles remain directly usable after moving copies into 4 closures.
        assert_eq!(name.get(), "Rust");
        assert_eq!(items.with(|v| v.iter().sum::<i32>()), 48);

        // From conversions preserve identity.
        let r_from: ReadSignal<String> = name.into();
        let w_from: WriteSignal<String> = name.into();
        assert_eq!(r_from, read_name);
        assert_eq!(w_from, write_name);
    });
}

#[test]
fn nested_reentrant_reads_writes_allocations_and_self_disposal_never_borrow_panic() {
    let sig_a = signal(String::from("alpha"));
    let sig_b = signal(10i32);
    let created_inside: Rc<RefCell<Option<Signal<String>>>> = Rc::new(RefCell::new(None));
    let created_slot = Rc::clone(&created_inside);

    // Nested with + allocate new signal + write another signal.
    let combined = sig_a.with(|a| {
        let ephemeral = signal(format!("{a}-nested"));
        sig_b.update(|b| *b += ephemeral.with(String::len) as i32);
        *created_slot.borrow_mut() = Some(ephemeral);
        format!("{a}:{}", sig_b.get())
    });
    assert_eq!(combined, "alpha:22");

    // Nested update reading another signal while mutating self.
    let len = sig_a.update(|a| {
        let b_val = sig_b.get();
        a.push_str(&format!("-{b_val}"));
        a.len()
    });
    assert_eq!(len, "alpha-22".len());
    assert_eq!(sig_a.get(), "alpha-22");

    // Self-disposing inside `with` keeps `&T` alive until the closure exits, then frees slot.
    let observed_during_dispose = sig_a.with(|a| {
        sig_a.dispose();
        assert!(sig_a.is_disposed());
        assert_eq!(sig_a.try_get(), None);
        a.to_string()
    });
    assert_eq!(observed_during_dispose, "alpha-22");
    assert!(sig_a.is_disposed());

    sig_b.dispose();
    if let Some(ephemeral) = created_inside.borrow().as_ref() {
        ephemeral.dispose();
    }
}

#[test]
fn scope_disposal_drops_signals_memos_and_child_scopes_realistically() {
    let drop_count = Rc::new(Cell::new(0usize));
    let parent_scope = Scope::new();

    let (parent_sig, child_sig, child_memo) = parent_scope.run(|| {
        let p = signal(DropProbe::new("parent", &drop_count));
        let child_scope = parent_scope.child();
        let (c_sig, c_memo) = child_scope.run(|| {
            let cs = signal(DropProbe::new("child", &drop_count));
            let dc = Rc::clone(&drop_count);
            let cm = Memo::new(move || {
                let tag = cs.with(|v| v.label.clone());
                DropProbe::new(format!("memo:{tag}"), &dc)
            });
            (cs, cm)
        });
        // Disposing child scope releases child signal + child memo immediately, keeping parent alive.
        child_scope.dispose();
        assert_eq!(drop_count.get(), 2);
        assert!(c_sig.is_disposed());
        assert!(c_memo.is_disposed());
        assert_eq!(c_sig.try_with(|v| v.label.clone()), None);
        assert_eq!(c_memo.try_with(|v| v.label.clone()), None);
        assert!(!p.is_disposed());
        (p, c_sig, c_memo)
    });

    assert_eq!(drop_count.get(), 2);
    assert!(parent_sig.with(|v| v.label.as_str() == "parent"));

    parent_scope.dispose();
    assert_eq!(drop_count.get(), 3);
    assert!(parent_sig.is_disposed());
    assert!(child_sig.is_disposed());
    assert!(child_memo.is_disposed());
    assert_eq!(parent_sig.try_with(|v| v.label.clone()), None);
    assert!(!parent_sig.try_set(DropProbe::new("ignored", &drop_count)));
    // The ignored value passed to try_set was dropped too.
    assert_eq!(drop_count.get(), 4);
}

#[cfg(panic = "unwind")]
#[test]
fn accessing_disposed_handles_via_panicking_methods_produces_clear_diagnostic() {
    let scope = Scope::new();
    let (sig, memo) = scope.run(|| {
        let s = signal(String::from("live"));
        let m = Memo::new(move || s.with(String::len));
        (s, m)
    });
    let (read, write) = sig.split();
    scope.dispose();

    assert_eq!(read.try_get(), None);
    assert!(!write.try_set(String::from("x")));
    assert_eq!(write.try_update(|s| s.push('!')), None);
    assert_eq!(memo.try_get(), None);

    // Event callbacks built from disposed handles safely no-op rather than panicking.
    let cb_updater = sig.updater(|s| s.push('!'));
    let cb_setter = write.setter(String::from("nope"));
    cb_updater();
    cb_setter();

    let read_err = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sig.get()))
        .expect_err("Signal::get on disposed handle must panic");
    let msg = read_err
        .downcast_ref::<String>()
        .map(String::as_str)
        .unwrap_or("");
    assert!(
        msg.contains("disposed Signal"),
        "unexpected panic message: {msg}"
    );

    let memo_err = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| memo.get()))
        .expect_err("Memo::get on disposed handle must panic");
    let memo_msg = memo_err
        .downcast_ref::<String>()
        .map(String::as_str)
        .unwrap_or("");
    assert!(
        memo_msg.contains("disposed Memo"),
        "unexpected memo panic message: {memo_msg}"
    );
}

#[test]
fn create_signal_new_in_scope_and_unscoped_lifetimes_work_precisely() {
    let drops = Rc::new(Cell::new(0usize));
    let scope = Scope::new();

    // Explicit ownership without being inside scope.run.
    let explicit_sig = scope.create_signal(DropProbe::new("explicit", &drops));
    let direct_sig = Signal::new_in_scope(&scope, DropProbe::new("direct", &drops));

    // Unscoped signals created inside scope.run survive scope disposal and keep tracking.
    let (global_sig, observer_hits, _sub) = scope.run(|| {
        let global = Signal::new_unscoped(10i32);
        let also_unscoped = unscoped(|| signal(20i32));
        let hits = Rc::new(Cell::new(0usize));
        let hits_cb = Rc::clone(&hits);
        let (sum, sub) = with_observer(
            move || hits_cb.set(hits_cb.get() + 1),
            || unscoped(|| global.get() + also_unscoped.get()),
        );
        assert_eq!(sum, 30);
        also_unscoped.dispose();
        (global, hits, sub)
    });

    scope.dispose();
    assert_eq!(drops.get(), 2);
    assert!(explicit_sig.is_disposed());
    assert!(direct_sig.is_disposed());

    assert!(!global_sig.is_disposed());
    assert_eq!(global_sig.get(), 10);
    global_sig.set(99);
    assert_eq!(observer_hits.get(), 1);
    global_sig.dispose();
}

#[test]
fn drop_impl_reentering_arena_during_dispose_is_safe() {
    struct ReentrantDrop {
        other: Signal<i32>,
        allocated: Rc<RefCell<Option<Signal<i32>>>>,
    }

    impl Drop for ReentrantDrop {
        fn drop(&mut self) {
            self.other.set(777);
            let fresh = Signal::new_unscoped(888);
            *self.allocated.borrow_mut() = Some(fresh);
        }
    }

    let other = Signal::new_unscoped(1);
    let allocated = Rc::new(RefCell::new(None));
    let scope = Scope::new();
    let victim = scope.create_signal(ReentrantDrop {
        other,
        allocated: Rc::clone(&allocated),
    });

    scope.dispose();
    assert!(victim.is_disposed());
    assert_eq!(other.get(), 777);
    let fresh = allocated.borrow().expect("fresh signal created in Drop");
    assert_eq!(fresh.get(), 888);

    other.dispose();
    fresh.dispose();
}

#[test]
fn free_list_slot_reuse_and_generation_prevent_aba_across_many_cycles() {
    let mut stale_handles = Vec::new();
    for cycle in 0..32u32 {
        let s = Signal::new_unscoped(format!("cycle-{cycle}"));
        let debug_before = format!("{s:?}");
        assert!(debug_before.contains("generation"));
        s.dispose();
        stale_handles.push(s);
    }

    let live = Signal::new_unscoped(String::from("active-occupant"));
    let live_hits = Rc::new(Cell::new(0usize));
    let hits_cb = Rc::clone(&live_hits);
    let _eff = Effect::new(move || {
        let _ = live.with(String::len);
        hits_cb.set(hits_cb.get() + 1);
    });
    assert_eq!(live_hits.get(), 1);

    for stale in stale_handles {
        assert_ne!(stale, live);
        assert!(stale.is_disposed());
        assert_eq!(stale.try_get(), None);
        assert!(!stale.try_set(String::from("corrupt")));
        stale.dispose();
    }

    // Live occupant is completely untouched by stale handles.
    assert!(!live.is_disposed());
    assert_eq!(live.get(), "active-occupant");
    live.set(String::from("updated"));
    assert_eq!(live_hits.get(), 2);
    live.dispose();
}
