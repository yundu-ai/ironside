//! Option A `#[ignore = "spec gap: ..."]` conformance tests for WHATWG DOM Living Standard
//! requirements not yet implemented in Ironside production crates.

/// WHATWG DOM §3.1/§3.2 `AbortController` and `AbortSignal`:
/// Idempotent `abort(reason)`, default `"AbortError"` reason, listener invocation order,
/// `AbortSignal.abort(reason)`, `AbortSignal.timeout(ms)`, and `AbortSignal.any(signals)`.
#[test]
#[ignore = "spec gap: WHATWG DOM §3.1/§3.2 — AbortController and AbortSignal are not implemented in ironside-core or ironside-engine"]
fn dom_gap_abort_controller_and_abort_signal() {
    // Normative WPT matrix: (operation, initial_reason, second_reason, expected_aborted, expected_reason)
    let vectors = [
        (
            "abort(Some(\"timeout\"))",
            Some("timeout"),
            Some("ignored"),
            true,
            "timeout",
        ),
        (
            "abort(None) default",
            None,
            Some("ignored"),
            true,
            "AbortError",
        ),
        (
            "AbortSignal.abort(Some(\"cancelled\"))",
            Some("cancelled"),
            None,
            true,
            "cancelled",
        ),
        (
            "AbortSignal.any([live, pre_aborted])",
            Some("first"),
            None,
            true,
            "first",
        ),
        (
            "AbortSignal.timeout(50)",
            Some("TimeoutError"),
            None,
            true,
            "TimeoutError",
        ),
    ];
    assert_eq!(vectors.len(), 5);
    unimplemented!(
        "spec gap: WHATWG DOM §3.1/§3.2 AbortController/AbortSignal missing ({} WPT vectors: {:?})",
        vectors.len(),
        vectors[0]
    );
}

/// WHATWG DOM §4.2.2 Shadow trees & §2.9 Event retargeting / `composedPath()`:
/// Open vs closed shadow roots, `Event.composed` boundary crossing, and target retargeting.
#[test]
#[ignore = "spec gap: WHATWG DOM §4.2.2/§2.9 — Shadow DOM trees, composedPath(), and event retargeting are not implemented"]
fn dom_gap_shadow_dom_and_composed_path() {
    // Normative WPT matrix: (shadow_mode, event_composed, expected_crosses_shadow, expected_retargeted_to_host)
    let vectors = [
        ("open", true, true, true),
        ("open", false, false, false),
        ("closed", true, true, true),
        ("closed", false, false, false),
    ];
    assert_eq!(vectors.len(), 4);
    unimplemented!(
        "spec gap: WHATWG DOM §4.2.2/§2.9 Shadow DOM missing ({} WPT vectors: {:?})",
        vectors.len(),
        vectors[0]
    );
}

/// WHATWG DOM §4.3 `MutationObserver`:
/// Microtask-batched `MutationRecord` delivery for `childList`, `attributes`, `characterData`,
/// `subtree`, `takeRecords()`, and `disconnect()`.
#[test]
#[ignore = "spec gap: WHATWG DOM §4.3 — MutationObserver microtask mutation records are not implemented"]
fn dom_gap_mutation_observer_microtask_delivery() {
    let vectors = [
        (
            "childList",
            true,
            "addedNodes/removedNodes record queued in microtask",
        ),
        (
            "attributes",
            false,
            "attributeName + oldValue record queued",
        ),
        (
            "characterData",
            true,
            "oldValue text mutation record queued",
        ),
        (
            "takeRecords",
            false,
            "returns pending queue and empties it synchronously",
        ),
        (
            "disconnect",
            false,
            "stops future deliveries and clears pending queue",
        ),
    ];
    assert_eq!(vectors.len(), 5);
    unimplemented!(
        "spec gap: WHATWG DOM §4.3 MutationObserver missing ({} WPT vectors: {:?})",
        vectors.len(),
        vectors[0]
    );
}

/// WHATWG DOM §5 Ranges (`Range` and `StaticRange`):
/// Live boundary adjustment under insertion/removal, `extractContents`, `cloneContents`,
/// `compareBoundaryPoints`, and `StaticRange` immutability.
#[test]
#[ignore = "spec gap: WHATWG DOM §5 — Live Range and StaticRange APIs are not implemented"]
fn dom_gap_live_range_and_static_range() {
    let vectors = [
        ("insert_before_start", (2usize, 5usize), (4usize, 7usize)),
        ("remove_inside_range", (1, 6), (1, 4)),
        ("collapse_to_start", (3, 8), (3, 3)),
        ("static_range_no_live_update", (2, 5), (2, 5)),
    ];
    assert_eq!(vectors.len(), 4);
    unimplemented!(
        "spec gap: WHATWG DOM §5 Range/StaticRange missing ({} WPT vectors: {:?})",
        vectors.len(),
        vectors[0]
    );
}

/// WHATWG DOM §2.2/§2.6 `CustomEvent` and `AddEventListenerOptions`:
/// `once: true` auto-removal, `passive: true` ignoring `preventDefault()`, and `signal` removal.
#[test]
#[ignore = "spec gap: WHATWG DOM §2.2/§2.6 — CustomEvent and AddEventListenerOptions (once, passive, signal) are not implemented"]
fn dom_gap_custom_event_and_listener_options() {
    let vectors = [
        (
            "once: true",
            "listener runs once and auto-detaches on second dispatch",
        ),
        (
            "passive: true",
            "preventDefault() is a no-op and defaultPrevented stays false",
        ),
        (
            "signal: AbortSignal",
            "listener auto-detaches when signal aborts",
        ),
        (
            "CustomEvent.detail",
            "arbitrary typed detail payload carried across phases",
        ),
    ];
    assert_eq!(vectors.len(), 4);
    unimplemented!(
        "spec gap: WHATWG DOM §2.2/§2.6 missing ({} WPT vectors: {:?})",
        vectors.len(),
        vectors[0]
    );
}
