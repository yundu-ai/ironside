use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::text::TextEditorModel;
use ironside_reactivity::{Effect, Memo, Scope, batch, signal};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    // -----------------------------------------------------------------------
    // 3. TextEditorModel: preedit cancel leaves zero residue & mid-selection replace
    // -----------------------------------------------------------------------
    #[test]
    fn prop_text_editor_preedit_cancel_and_mid_replace_invariants(
        prefix_idx in 0usize..6,
        mid_idx in 0usize..6,
        suffix_idx in 0usize..6,
        repl_idx in 0usize..6,
    ) {
        let chunks = ["abc", "阅读", "📚", "👨‍👩‍👧‍👦", "e\u{0301}", "🇺🇸"];
        let prefix = chunks[prefix_idx];
        let mid = chunks[mid_idx];
        let suffix = chunks[suffix_idx];
        let repl = chunks[repl_idx];

        let mut model = TextEditorModel::new();
        let initial = format!("{prefix}{mid}{suffix}");
        model.insert_at_ms(&initial, 100);
        let before_text = model.text().to_string();
        let before_cursor = model.cursor_byte();

        // Preedit followed by cancel must restore exact text and cursor.
        model.set_preedit("yue", Some((0, 3)));
        model.cancel_preedit();
        prop_assert_eq!(model.text(), before_text.as_str());
        prop_assert_eq!(model.cursor_byte(), before_cursor);

        // Selecting middle chunk and replacing must preserve prefix and suffix byte-for-byte.
        let start = prefix.len();
        let end = start + mid.len();
        model.editor_mut().set_cursor_at_byte(start, false);
        model.editor_mut().set_cursor_at_byte(end, true);
        model.insert_at_ms(repl, 800);
        let expected = format!("{prefix}{repl}{suffix}");
        prop_assert_eq!(model.text(), expected.as_str());
        prop_assert!(model.text().is_char_boundary(model.cursor_byte()));
    }

    // -----------------------------------------------------------------------
    // 4. Reactivity: glitch-free diamond DAG & generational Copy handle ABA safety
    // -----------------------------------------------------------------------
    #[test]
    fn prop_reactivity_diamond_is_glitch_free_and_scope_prevents_aba(
        values in proptest::collection::vec(-1000i32..1000, 1..25),
        k1 in 1i32..5,
        k2 in 1i32..5,
    ) {
        let scope = Scope::new();
        scope.run(|| {
            let src = signal(0i32);
            let left = Memo::new(move || src.get() * k1 + 1);
            let right = Memo::new(move || src.get() * k2 + 2);
            let sum = Memo::new(move || left.get() + right.get());

            let observed = Rc::new(RefCell::new(Vec::<(i32, i32)>::new()));
            let obs_ref = Rc::clone(&observed);
            let _fx = Effect::new(move || {
                obs_ref.borrow_mut().push((src.get(), sum.get()));
            });
            observed.borrow_mut().clear();

            for v in &values {
                let prev = src.get();
                batch(|| src.set(*v));
                let expected = (*v * k1 + 1) + (*v * k2 + 2);
                assert_eq!(sum.get(), expected);
                if *v != prev {
                    let log = observed.borrow();
                    assert_eq!(log.len(), 1, "diamond effect must fire at most once per batch");
                    assert_eq!(log[0], (*v, expected));
                }
                observed.borrow_mut().clear();
            }
        });
        drop(scope);

        // Generational arena ABA guard: dropping a scope invalidates old Copy handles even
        // after allocating fresh signals that reuse the same arena slot.
        let mut stale = None;
        {
            let inner = Scope::new();
            inner.run(|| {
                stale = Some(signal(42i32));
            });
            let stale_sig = stale.expect("signal created in scope");
            prop_assert_eq!(stale_sig.try_get(), Some(42));
        }
        let stale_sig = stale.expect("signal handle");
        let fresh = signal(999i32);
        prop_assert_eq!(fresh.get(), 999);
        prop_assert_eq!(stale_sig.try_get(), None, "disposed handle must never alias new slot");
    }
}
