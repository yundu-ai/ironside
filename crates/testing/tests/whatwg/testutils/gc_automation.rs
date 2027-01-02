//! WHATWG Test Utils Living Standard §3–§4 WPT-grade spec-gap acceptance vectors.
//!
//! Covers:
//! - §3 `TestUtils` namespace exposure (`[Exposed=*]`, automation-only gating, non-constructible
//!   WebIDL namespace object invariants).
//! - §4 `TestUtils.gc()` async `Promise<undefined>` contract (non-synchronous parallel GC,
//!   microtask checkpoint non-blocking, queued task resolution with `undefined`, concurrent call
//!   settling, and `WeakRef` / `FinalizationRegistry` reclamation semantics).

/// WHATWG Test Utils §3 Availability & `[Exposed=*]` realm exposure matrix:
/// `TestUtils` is `[Exposed=*]` across `Window`, `DedicatedWorker`, `SharedWorker`,
/// `ServiceWorker`, and `Worklet` realms, MUST NOT be exposed in standard non-automated browsing
/// contexts, and MUST only be enabled under explicit automation / test-runner mode (12 cases).
#[test]
#[ignore = "spec gap: WHATWG Test Utils §3 [Exposed=*] realm exposure and automation-only gating not applicable/implemented in pure-Rust Ironside"]
fn testutils_gap_namespace_exposure_and_automation_gate() {
    #[derive(Debug, Clone, Copy)]
    enum RealmKind {
        Window,
        DedicatedWorker,
        SharedWorker,
        ServiceWorker,
        AudioWorklet,
        PaintWorklet,
    }

    #[derive(Debug)]
    struct ExposureCase {
        realm: RealmKind,
        automation_enabled: bool,
        expected_exposed: bool,
        expected_global_own_property: bool,
        expected_typeof_global: &'static str,
    }

    let cases: &[ExposureCase] = &[
        // Automation mode enabled: [Exposed=*] exposes TestUtils in every global realm.
        ExposureCase {
            realm: RealmKind::Window,
            automation_enabled: true,
            expected_exposed: true,
            expected_global_own_property: true,
            expected_typeof_global: "object",
        },
        ExposureCase {
            realm: RealmKind::DedicatedWorker,
            automation_enabled: true,
            expected_exposed: true,
            expected_global_own_property: true,
            expected_typeof_global: "object",
        },
        ExposureCase {
            realm: RealmKind::SharedWorker,
            automation_enabled: true,
            expected_exposed: true,
            expected_global_own_property: true,
            expected_typeof_global: "object",
        },
        ExposureCase {
            realm: RealmKind::ServiceWorker,
            automation_enabled: true,
            expected_exposed: true,
            expected_global_own_property: true,
            expected_typeof_global: "object",
        },
        ExposureCase {
            realm: RealmKind::AudioWorklet,
            automation_enabled: true,
            expected_exposed: true,
            expected_global_own_property: true,
            expected_typeof_global: "object",
        },
        ExposureCase {
            realm: RealmKind::PaintWorklet,
            automation_enabled: true,
            expected_exposed: true,
            expected_global_own_property: true,
            expected_typeof_global: "object",
        },
        // Standard non-automated browsing contexts: MUST NOT expose TestUtils in any realm.
        ExposureCase {
            realm: RealmKind::Window,
            automation_enabled: false,
            expected_exposed: false,
            expected_global_own_property: false,
            expected_typeof_global: "undefined",
        },
        ExposureCase {
            realm: RealmKind::DedicatedWorker,
            automation_enabled: false,
            expected_exposed: false,
            expected_global_own_property: false,
            expected_typeof_global: "undefined",
        },
        ExposureCase {
            realm: RealmKind::SharedWorker,
            automation_enabled: false,
            expected_exposed: false,
            expected_global_own_property: false,
            expected_typeof_global: "undefined",
        },
        ExposureCase {
            realm: RealmKind::ServiceWorker,
            automation_enabled: false,
            expected_exposed: false,
            expected_global_own_property: false,
            expected_typeof_global: "undefined",
        },
        ExposureCase {
            realm: RealmKind::AudioWorklet,
            automation_enabled: false,
            expected_exposed: false,
            expected_global_own_property: false,
            expected_typeof_global: "undefined",
        },
        ExposureCase {
            realm: RealmKind::PaintWorklet,
            automation_enabled: false,
            expected_exposed: false,
            expected_global_own_property: false,
            expected_typeof_global: "undefined",
        },
    ];

    if let Some(first) = cases.first() {
        unimplemented!(
            "WHATWG Test Utils §3 exposure {:?} automation={} -> exposed={} own_prop={} typeof={} [{} cases]",
            first.realm,
            first.automation_enabled,
            first.expected_exposed,
            first.expected_global_own_property,
            first.expected_typeof_global,
            cases.len(),
        );
    }
}

/// WHATWG Test Utils §3 WebIDL namespace object invariants:
/// `typeof TestUtils === "object"`, `Object.prototype.toString.call(TestUtils) === "[object TestUtils]"`,
/// non-constructible (`new TestUtils()` and `TestUtils()` throw `TypeError`), prototype is
/// `Object.prototype`, and `TestUtils.gc` descriptor/length/name contracts (10 assertions).
#[test]
#[ignore = "spec gap: WHATWG Test Utils §3 WebIDL namespace object shape and non-constructibility not applicable/implemented in pure-Rust Ironside"]
fn testutils_gap_namespace_webidl_shape_and_non_constructible() {
    #[derive(Debug)]
    struct NamespaceInvariant {
        expression: &'static str,
        expected_outcome: &'static str,
        throws_type_error: bool,
    }

    let invariants: &[NamespaceInvariant] = &[
        NamespaceInvariant {
            expression: "typeof globalThis.TestUtils",
            expected_outcome: "object",
            throws_type_error: false,
        },
        NamespaceInvariant {
            expression: "Object.prototype.toString.call(TestUtils)",
            expected_outcome: "[object TestUtils]",
            throws_type_error: false,
        },
        NamespaceInvariant {
            expression: "TestUtils[Symbol.toStringTag]",
            expected_outcome: "TestUtils",
            throws_type_error: false,
        },
        NamespaceInvariant {
            expression: "Object.getPrototypeOf(TestUtils) === Object.prototype",
            expected_outcome: "true",
            throws_type_error: false,
        },
        NamespaceInvariant {
            expression: "new TestUtils()",
            expected_outcome: "TypeError: TestUtils is not a constructor",
            throws_type_error: true,
        },
        NamespaceInvariant {
            expression: "TestUtils()",
            expected_outcome: "TypeError: TestUtils is not a function",
            throws_type_error: true,
        },
        NamespaceInvariant {
            expression: "typeof TestUtils.gc",
            expected_outcome: "function",
            throws_type_error: false,
        },
        NamespaceInvariant {
            expression: "TestUtils.gc.length",
            expected_outcome: "0",
            throws_type_error: false,
        },
        NamespaceInvariant {
            expression: "TestUtils.gc.name",
            expected_outcome: "gc",
            throws_type_error: false,
        },
        NamespaceInvariant {
            expression: "new TestUtils.gc()",
            expected_outcome: "TypeError: TestUtils.gc is not a constructor",
            throws_type_error: true,
        },
    ];

    if let Some(first) = invariants.first() {
        unimplemented!(
            "WHATWG Test Utils §3 namespace invariant `{}` -> `{}` throws_type_error={} [{} checks]",
            first.expression,
            first.expected_outcome,
            first.throws_type_error,
            invariants.len(),
        );
    }
}

/// WHATWG Test Utils §4 `TestUtils.gc()` async `Promise<undefined>` scheduling contract:
/// returns a `[NewObject] Promise<undefined>` (never synchronous), runs implementation-defined GC
/// in parallel without blocking the current microtask checkpoint, and queues a global task to
/// resolve with `undefined` (7 ordering & contract steps).
#[test]
#[ignore = "spec gap: WHATWG Test Utils §4 TestUtils.gc() async Promise<undefined> and parallel GC scheduling not applicable/implemented in pure-Rust Ironside"]
fn testutils_gap_gc_async_promise_and_microtask_ordering() {
    #[derive(Debug)]
    struct SchedulingStep {
        label: &'static str,
        is_synchronous: bool,
        runs_before_gc_resolution: bool,
        expected_resolved_value: Option<&'static str>,
    }

    let steps: &[SchedulingStep] = &[
        // 1. Calling TestUtils.gc() synchronously returns a fresh Promise instance.
        SchedulingStep {
            label: "const p = TestUtils.gc(); assert(p instanceof Promise)",
            is_synchronous: true,
            runs_before_gc_resolution: true,
            expected_resolved_value: None,
        },
        // 2. Synchronous code after TestUtils.gc() runs immediately without waiting for GC.
        SchedulingStep {
            label: "log.push('sync-after-gc-call')",
            is_synchronous: true,
            runs_before_gc_resolution: true,
            expected_resolved_value: None,
        },
        // 3. Microtasks queued before the GC task settle during the current microtask checkpoint.
        SchedulingStep {
            label: "queueMicrotask(() => log.push('microtask-before-gc-settle'))",
            is_synchronous: false,
            runs_before_gc_resolution: true,
            expected_resolved_value: None,
        },
        // 4. Promise.resolve().then(...) also drains prior to the queued GC resolution task.
        SchedulingStep {
            label: "Promise.resolve().then(() => log.push('promise-microtask'))",
            is_synchronous: false,
            runs_before_gc_resolution: true,
            expected_resolved_value: None,
        },
        // 5. Extra arguments passed to TestUtils.gc(1, 'ignored') are ignored per WebIDL.
        SchedulingStep {
            label: "TestUtils.gc(1, 'ignored') returns Promise<undefined>",
            is_synchronous: true,
            runs_before_gc_resolution: true,
            expected_resolved_value: Some("undefined"),
        },
        // 6. Implementation-defined GC runs in parallel, then queues a task to resolve p.
        SchedulingStep {
            label: "p.then((v) => { assert(v === undefined); log.push('gc-resolved'); })",
            is_synchronous: false,
            runs_before_gc_resolution: false,
            expected_resolved_value: Some("undefined"),
        },
        // 7. Distinct invocation produces a distinct [NewObject] Promise instance.
        SchedulingStep {
            label: "assert(TestUtils.gc() !== p)",
            is_synchronous: true,
            runs_before_gc_resolution: true,
            expected_resolved_value: Some("undefined"),
        },
    ];

    if let Some(first) = steps.first() {
        unimplemented!(
            "WHATWG Test Utils §4 gc() step `{}` sync={} before_resolve={} val={:?} [{} steps]",
            first.label,
            first.is_synchronous,
            first.runs_before_gc_resolution,
            first.expected_resolved_value,
            steps.len(),
        );
    }
}

/// WHATWG Test Utils §4 concurrent `TestUtils.gc()` invocations:
/// overlapping calls each return a distinct `[NewObject] Promise<undefined>`, never reject or
/// deadlock, and all settle cleanly with `undefined` (4 concurrency scenarios).
#[test]
#[ignore = "spec gap: WHATWG Test Utils §4 concurrent TestUtils.gc() Promise settling not applicable/implemented in pure-Rust Ironside"]
fn testutils_gap_gc_concurrent_invocations_settle_cleanly() {
    #[derive(Debug)]
    struct ConcurrencyCase {
        scenario: &'static str,
        call_count: usize,
        distinct_promises_required: bool,
        all_fulfill_with_undefined: bool,
        allows_rejection: bool,
    }

    let cases: &[ConcurrencyCase] = &[
        ConcurrencyCase {
            scenario: "two overlapping TestUtils.gc() calls via Promise.all",
            call_count: 2,
            distinct_promises_required: true,
            all_fulfill_with_undefined: true,
            allows_rejection: false,
        },
        ConcurrencyCase {
            scenario: "burst of 16 simultaneous TestUtils.gc() calls in single turn",
            call_count: 16,
            distinct_promises_required: true,
            all_fulfill_with_undefined: true,
            allows_rejection: false,
        },
        ConcurrencyCase {
            scenario: "chained sequential await TestUtils.gc() inside .then() callback",
            call_count: 4,
            distinct_promises_required: true,
            all_fulfill_with_undefined: true,
            allows_rejection: false,
        },
        ConcurrencyCase {
            scenario: "cross-realm TestUtils.gc() invoked from same-origin iframe Window",
            call_count: 2,
            distinct_promises_required: true,
            all_fulfill_with_undefined: true,
            allows_rejection: false,
        },
    ];

    if let Some(first) = cases.first() {
        unimplemented!(
            "WHATWG Test Utils §4 concurrency `{}` calls={} distinct={} undef={} reject={} [{} cases]",
            first.scenario,
            first.call_count,
            first.distinct_promises_required,
            first.all_fulfill_with_undefined,
            first.allows_rejection,
            cases.len(),
        );
    }
}

/// WHATWG Test Utils §4 `WeakRef` & `FinalizationRegistry` reclamation semantics after
/// `await TestUtils.gc()`: unreachable targets (including cyclic graphs) are collected across
/// event-loop turn boundaries while strongly reachable targets remain intact (6 cases).
#[test]
#[ignore = "spec gap: WHATWG Test Utils §4 WeakRef and FinalizationRegistry reclamation via TestUtils.gc() not applicable/implemented in pure-Rust Ironside"]
fn testutils_gap_gc_weakref_and_finalization_registry_reclamation() {
    #[derive(Debug)]
    struct ReclamationCase {
        scenario: &'static str,
        target_strongly_reachable: bool,
        expected_weakref_deref_is_undefined: bool,
        expected_finalizer_invoked: bool,
        expected_held_value: Option<&'static str>,
    }

    let cases: &[ReclamationCase] = &[
        ReclamationCase {
            scenario: "unreachable plain object released in prior turn before await TestUtils.gc()",
            target_strongly_reachable: false,
            expected_weakref_deref_is_undefined: true,
            expected_finalizer_invoked: true,
            expected_held_value: Some("plain-obj-token"),
        },
        ReclamationCase {
            scenario: "strongly reachable object retained in closure survives await TestUtils.gc()",
            target_strongly_reachable: true,
            expected_weakref_deref_is_undefined: false,
            expected_finalizer_invoked: false,
            expected_held_value: None,
        },
        ReclamationCase {
            scenario: "unreachable mutual reference cycle (a.peer = b; b.peer = a) reclaimed",
            target_strongly_reachable: false,
            expected_weakref_deref_is_undefined: true,
            expected_finalizer_invoked: true,
            expected_held_value: Some("cycle-token"),
        },
        ReclamationCase {
            scenario: "detached closure capturing large ArrayBuffer reclaimed after await TestUtils.gc()",
            target_strongly_reachable: false,
            expected_weakref_deref_is_undefined: true,
            expected_finalizer_invoked: true,
            expected_held_value: Some("buffer-token"),
        },
        ReclamationCase {
            scenario: "unregistered FinalizationRegistry token suppresses cleanup callback",
            target_strongly_reachable: false,
            expected_weakref_deref_is_undefined: true,
            expected_finalizer_invoked: false,
            expected_held_value: None,
        },
        ReclamationCase {
            scenario: "WeakRef deref() in same turn keeps target alive until next turn + TestUtils.gc()",
            target_strongly_reachable: false,
            expected_weakref_deref_is_undefined: true,
            expected_finalizer_invoked: true,
            expected_held_value: Some("keep-during-job-token"),
        },
    ];

    if let Some(first) = cases.first() {
        unimplemented!(
            "WHATWG Test Utils §4 reclamation `{}` reachable={} deref_undef={} finalizer={} held={:?} [{} cases]",
            first.scenario,
            first.target_strongly_reachable,
            first.expected_weakref_deref_is_undefined,
            first.expected_finalizer_invoked,
            first.expected_held_value,
            cases.len(),
        );
    }
}
