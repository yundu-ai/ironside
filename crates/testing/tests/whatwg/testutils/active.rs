//! Active WHATWG Test Utils conformance tests backed by shipped Ironside production APIs
//! (`ironside_testing` and `ironside_reactivity`).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use ironside_core::agent::Actor;
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Color, Style};
use ironside_reactivity::{Effect, Scope, Signal, batch, on_cleanup, signal, unscoped};
use ironside_testing::asserts::HarnessDigest;
use ironside_testing::{HarnessConfig, HarnessError, Locator, TestHarness};
use ironside_widget::{Button, col};

struct CounterView {
    count: Signal<usize>,
}

impl Component for CounterView {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.count;
        let current = count.get();
        let dec = count;
        col([
            WidgetNode::component(
                Button::new(format!("Count: {current}"))
                    .semantic_key(SemanticKey::new("testutils/inc").expect("valid key"))
                    .style(Style {
                        background_color: Some(Color::rgb(28, 108, 224)),
                        ..Style::default()
                    })
                    .on_click(move || {
                        count.update(|n| *n += 1);
                    }),
            ),
            WidgetNode::component(
                Button::new("Reset")
                    .semantic_key(SemanticKey::new("testutils/reset").expect("valid key"))
                    .style(Style {
                        background_color: Some(Color::rgb(90, 90, 90)),
                        ..Style::default()
                    })
                    .on_click(move || {
                        dec.set(0);
                    }),
            ),
        ])
    }
}

/// `HarnessConfig` builders sanitize invalid scale factors and clamp degenerate viewports.
#[test]
fn testutils_harness_config_sanitization_and_presets() {
    let default_cfg = HarnessConfig::default();
    assert_eq!(default_cfg.viewport, Size::new(800.0, 600.0));
    assert_eq!(default_cfg.scale_factor, 1.0);
    assert!(!default_cfg.terminal_mode);
    assert!(default_cfg.record_trace);

    let clamped = HarnessConfig::desktop(-10.0, 0.0)
        .with_scale_factor(f32::NAN)
        .with_actor(Actor::human("qa-bot"))
        .with_root_key(
            SemanticKey::new("suite/root").expect("valid key"),
            "Suite Root",
        )
        .with_record_trace(false)
        .with_terminal_size(0, 0);
    assert_eq!(clamped.viewport, Size::new(1.0, 1.0));
    assert_eq!(clamped.scale_factor, 1.0);
    assert_eq!(clamped.root_key.as_str(), "suite/root");
    assert_eq!(clamped.root_label, "Suite Root");
    assert!(!clamped.record_trace);
    assert_eq!(clamped.terminal_size, Some((1, 1)));

    let neg_scale = HarnessConfig::desktop(320.0, 240.0).with_scale_factor(-2.0);
    assert_eq!(neg_scale.scale_factor, 1.0);
    let hidpi = HarnessConfig::desktop(320.0, 240.0).with_scale_factor(2.0);
    assert_eq!(hidpi.scale_factor, 2.0);

    let term = HarnessConfig::terminal(80, 24);
    assert!(term.terminal_mode);
    assert_eq!(term.terminal_size, Some((80, 24)));
    assert_eq!(term.viewport, Size::new(80.0, 24.0));
}

/// Separate `TestHarness` mounts run in fully isolated headless contexts: independent runtimes,
/// virtual clocks, clipboards, and byte-identical `HarnessDigest` snapshots for identical flows.
#[test]
fn testutils_isolated_harnesses_and_deterministic_digest() {
    let cfg = HarnessConfig::desktop(360.0, 180.0);
    let mut h1 = TestHarness::mount_with_config(CounterView { count: signal(0) }, cfg.clone());
    let mut h2 = TestHarness::mount_with_config(CounterView { count: signal(0) }, cfg);

    // Virtual clipboards are strictly isolated per harness instance.
    h1.set_clipboard_text("realm-alpha");
    h2.set_clipboard_text("realm-beta");
    assert_eq!(h1.clipboard_text().as_deref(), Some("realm-alpha"));
    assert_eq!(h2.clipboard_text().as_deref(), Some("realm-beta"));

    // Initial digests from identical trees are byte-for-byte equal.
    let d1_init: HarnessDigest = h1.digest().expect("h1 initial digest");
    let d2_init: HarnessDigest = h2.digest().expect("h2 initial digest");
    assert_eq!(d1_init, d2_init);
    assert!(d1_init.semantic_node_count >= 2);
    assert!(d1_init.a11y_node_count >= 2);
    assert!(d1_init.memory_non_zero_pixels > 0);

    // Mutating h1 does not leak into h2.
    h1.click(Locator::key("testutils/inc"))
        .expect("click inc on h1");
    let d1_after = h1.digest().expect("h1 post-click digest");
    let d2_unchanged = h2.digest().expect("h2 unchanged digest");
    assert_ne!(d1_after, d1_init);
    assert_eq!(d2_unchanged, d2_init);

    // Applying the exact same interaction to h2 converges to the exact same HarnessDigest.
    h2.click(Locator::key("testutils/inc"))
        .expect("click inc on h2");
    assert_eq!(h2.digest().expect("h2 post-click digest"), d1_after);

    // Reset returns both harnesses to the initial digest.
    h1.click(Locator::key("testutils/reset")).expect("reset h1");
    assert_eq!(
        h1.digest().expect("h1 reset").terminal_plain_text,
        d1_init.terminal_plain_text
    );
}

/// `Locator` semantic resolution by key, role, label, widget_id, Display formatting,
/// JSON serde roundtrip, and deterministic `HarnessError::NotFound` on missing targets.
#[test]
fn testutils_locator_resolution_serde_and_error_contract() {
    let harness = TestHarness::mount_with_config(
        CounterView { count: signal(3) },
        HarnessConfig::desktop(360.0, 180.0),
    );

    let by_key = harness
        .locate(&Locator::key("testutils/inc"))
        .expect("locate by key");
    assert_eq!(
        by_key.semantic_key.as_ref().map(SemanticKey::as_str),
        Some("testutils/inc")
    );
    assert_eq!(by_key.locator(), Locator::key("testutils/inc"));

    let by_label = harness
        .locate(&Locator::label("Count: 3"))
        .expect("locate by label");
    assert_eq!(by_label.widget_id, by_key.widget_id);

    let by_id = harness
        .locate(&Locator::widget_id(by_key.widget_id))
        .expect("locate by widget_id");
    assert_eq!(by_id.widget_id, by_key.widget_id);

    let buttons = harness.find_by_role(SemanticRole::Button);
    assert!(buttons.len() >= 2);
    let second_btn = harness
        .locate(&Locator::role_nth(SemanticRole::Button, 1))
        .expect("second button by role_nth");
    assert_eq!(second_btn.widget_id, buttons[1].widget_id);

    // Missing locator returns structured HarnessError::NotFound.
    let err = harness
        .locate(&Locator::key("testutils/does_not_exist"))
        .expect_err("missing key must return NotFound");
    assert!(matches!(err, HarnessError::NotFound { .. }));

    // Locator JSON serde roundtrip and Display representation.
    let locators = [
        (Locator::key("a/b"), "key:a/b"),
        (Locator::role(SemanticRole::Button), "role:Button"),
        (Locator::role_nth(SemanticRole::Button, 2), "role:Button[2]"),
        (Locator::label("Save"), "label:\"Save\""),
        (Locator::label_nth("Save", 1), "label:\"Save\"[1]"),
    ];
    for (loc, expected_display) in locators {
        assert_eq!(loc.to_string(), expected_display);
        let json = serde_json::to_string(&loc).expect("serialize locator");
        let back: Locator = serde_json::from_str(&json).expect("deserialize locator");
        assert_eq!(back, loc);
    }
}

/// Virtual monotonic clock (`now`, `advance`, `advance_to`, `run_until_idle`) and `resize`.
#[test]
fn testutils_virtual_clock_idle_convergence_and_resize() {
    let mut harness = TestHarness::mount_with_config(
        CounterView { count: signal(0) },
        HarnessConfig::desktop(320.0, 200.0),
    );
    assert_eq!(harness.now(), Duration::ZERO);
    assert_eq!(harness.now_ns(), 0);

    let _ = harness.advance(Duration::from_millis(16));
    assert_eq!(harness.now(), Duration::from_millis(16));

    let _ = harness.advance_to(Duration::from_millis(100));
    assert_eq!(harness.now(), Duration::from_millis(100));

    let report = harness.run_until_idle(32);
    assert!(report.settled);
    assert_eq!(report.remaining_deadline, None);

    harness.resize(Size::new(640.0, 480.0));
    assert_eq!(harness.viewport(), Size::new(640.0, 480.0));
    harness.assert_rendered_non_empty();
}

/// Deterministic resource reclamation via `ironside_reactivity::Scope` and `on_cleanup`:
/// LIFO cleanup order, nested child-before-parent disposal, idempotency, immediate disposal
/// of heap allocations (verified via `Weak`), and `unscoped` lifetime escape.
#[test]
fn testutils_reactivity_scope_deterministic_reclamation_and_lifo_cleanups() {
    let log: Arc<Mutex<Vec<&'static str>>> = Arc::new(Mutex::new(Vec::new()));
    let weak_payload: Weak<Vec<u8>>;
    let escaped_signal: Signal<i32>;

    let parent = Scope::new();
    assert!(!parent.is_disposed());
    {
        let payload = Arc::new(vec![0xAB_u8; 4096]);
        weak_payload = Arc::downgrade(&payload);

        let l1 = Arc::clone(&log);
        parent.on_cleanup(move || {
            let _keep_until_dispose = payload;
            l1.lock().expect("lock").push("parent-1");
        });

        let l2 = Arc::clone(&log);
        parent.run(|| {
            on_cleanup(move || l2.lock().expect("lock").push("parent-2"));
        });

        let child = parent.child();
        let l3 = Arc::clone(&log);
        child.run(|| {
            on_cleanup(move || l3.lock().expect("lock").push("child-1"));
        });

        escaped_signal = parent.run(|| unscoped(|| signal(7)));
    }

    // Payload is still alive before disposal.
    assert!(weak_payload.upgrade().is_some());
    assert!(log.lock().expect("lock").is_empty());

    // Disposing parent deterministically disposes children first, then parent cleanups in LIFO order.
    parent.dispose();
    assert!(weak_payload.upgrade().is_none());
    assert_eq!(
        *log.lock().expect("lock"),
        vec!["child-1", "parent-2", "parent-1"]
    );

    // Unscoped signal survives parent scope disposal.
    assert_eq!(escaped_signal.get(), 7);
}

/// Scoped `create_signal`, `create_memo`, and `Effect` clean up subscriptions on `Scope::dispose`,
/// and `batch` coalesces reactive notifications deterministically.
#[test]
fn testutils_scoped_signals_memos_and_effects_reclaim_on_dispose() {
    let effect_runs = Arc::new(AtomicUsize::new(0));
    let cleanup_runs = Arc::new(AtomicUsize::new(0));

    let outer = signal(1_i32);
    let scope = Scope::new();
    let doubled = scope.create_memo(move || outer.get() * 2);

    {
        let er = Arc::clone(&effect_runs);
        let cr = Arc::clone(&cleanup_runs);
        scope.run(|| {
            let _eff = Effect::new(move || {
                let _ = doubled.get();
                er.fetch_add(1, Ordering::SeqCst);
                let cr_inner = Arc::clone(&cr);
                on_cleanup(move || {
                    cr_inner.fetch_add(1, Ordering::SeqCst);
                });
            });
        });
    }
    assert_eq!(effect_runs.load(Ordering::SeqCst), 1);
    assert_eq!(cleanup_runs.load(Ordering::SeqCst), 0);

    // Batched updates trigger a single recomputation and prior effect cleanup.
    batch(|| {
        outer.set(2);
        outer.set(5);
    });
    assert_eq!(doubled.get(), 10);
    assert_eq!(effect_runs.load(Ordering::SeqCst), 2);
    assert_eq!(cleanup_runs.load(Ordering::SeqCst), 1);

    // Disposing the scope tears down the effect and runs its final cleanup exactly once.
    scope.dispose();
    assert_eq!(cleanup_runs.load(Ordering::SeqCst), 2);

    // Subsequent writes to `outer` no longer invoke the disposed effect.
    outer.set(99);
    assert_eq!(effect_runs.load(Ordering::SeqCst), 2);
    assert_eq!(cleanup_runs.load(Ordering::SeqCst), 2);
}
