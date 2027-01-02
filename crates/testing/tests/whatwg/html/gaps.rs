//! Option A `#[ignore = "spec gap: ..."]` conformance tests for WHATWG HTML Living Standard
//! requirements not yet implemented in Ironside production crates.

/// WHATWG HTML §9.2.6 Interpreting an event stream (Server-Sent Events `text/event-stream`):
/// BOM stripping, CRLF/CR/LF normalization, comment lines, single leading space stripping,
/// multiline `data:`, `event:`, `id:` (rejecting U+0000 NULL), and `retry:` (ASCII digits only).
#[test]
#[ignore = "spec gap: WHATWG HTML §9.2.6 — Server-Sent Events (text/event-stream) parser is intentionally out of core framework scope"]
fn html_gap_server_sent_events_stream_parser() {
    // Normative WPT matrix: (raw_stream, expected_event_type, expected_data, expected_last_id, expected_retry_ms)
    let vectors = [
        (
            "\u{FEFF}: keep-alive\r\nid: 42\r\nretry: 3000\r\ndata: first\r\ndata:  second\r\n\r\n",
            "message",
            "first\n second",
            "42",
            Some(3000u64),
        ),
        (
            "event: custom\rid: bad\0id\rretry: 12ms\rdata: payload\r\r",
            "custom",
            "payload",
            "",
            None,
        ),
    ];
    assert_eq!(vectors.len(), 2);
    unimplemented!(
        "spec gap: WHATWG HTML §9.2.6 SSE parser missing ({} WPT vectors: {:?})",
        vectors.len(),
        vectors[0]
    );
}

/// WHATWG HTML §4.10.18 Constraint validation (`ValidityState`):
/// Full `ValidityState` flags (`valueMissing`, `typeMismatch`, `patternMismatch`, `tooLong`,
/// `tooShort`, `rangeUnderflow`, `rangeOverflow`, `stepMismatch`, `badInput`, `customError`),
/// `checkValidity()`, `reportValidity()`, `novalidate`, and disabled control barring.
#[test]
#[ignore = "spec gap: WHATWG HTML §4.10.18 — full HTML ValidityState / checkValidity / reportValidity API is not implemented"]
fn html_gap_native_constraint_validation_api() {
    // Normative WPT matrix: (input_value, required, disabled, min, max, step, expected_flag)
    let vectors = [
        (
            None,
            true,
            false,
            0.0_f64,
            100.0_f64,
            5.0_f64,
            "valueMissing",
        ),
        (Some(-5.0), false, false, 0.0, 100.0, 5.0, "rangeUnderflow"),
        (Some(105.0), false, false, 0.0, 100.0, 5.0, "rangeOverflow"),
        (Some(12.0), false, false, 0.0, 100.0, 5.0, "stepMismatch"),
        (
            None,
            true,
            true,
            0.0,
            100.0,
            5.0,
            "valid (barred by disabled)",
        ),
    ];
    assert_eq!(vectors.len(), 5);
    unimplemented!(
        "spec gap: WHATWG HTML §4.10.18 ValidityState missing ({} WPT vectors: {:?})",
        vectors.len(),
        vectors[0]
    );
}

/// WHATWG HTML §13.2 Parsing HTML documents:
/// Tokenizer states, tree construction insertion modes, adoption agency algorithm, and
/// foster parenting for misnested markup.
#[test]
#[ignore = "spec gap: WHATWG HTML §13.2 — HTML5 tokenizer and tree construction parser are not implemented"]
fn html_gap_html_parser_tokenization_and_tree_construction() {
    let vectors = [
        (
            "<p><b>1<i>2</b>3</i></p>",
            "adoption agency reconstructs active formatting elements",
        ),
        (
            "<table><tr><td>a</td></tr>text</table>",
            "foster parenting moves stray text before table",
        ),
        (
            "<!DOCTYPE html><title>&amp;&lt;</title>",
            "RCDATA entity decoding without tag parsing",
        ),
    ];
    assert_eq!(vectors.len(), 3);
    unimplemented!(
        "spec gap: WHATWG HTML §13.2 HTML parser missing ({} WPT vectors: {:?})",
        vectors.len(),
        vectors[0]
    );
}

/// WHATWG HTML §7.4 Session history and navigation:
/// `History.pushState`, `replaceState`, `popstate`, `hashchange`, `beforeunload`, `pageshow`/`pagehide`.
#[test]
#[ignore = "spec gap: WHATWG HTML §7.4 — Browsing context session history (History API / popstate) is not implemented"]
fn html_gap_browsing_context_session_history_and_navigation() {
    let vectors = [
        (
            "pushState(/a)",
            "increments history.length and clears forward entries",
        ),
        (
            "replaceState(/b)",
            "replaces current entry without changing history.length",
        ),
        ("back()", "activates previous entry and dispatches popstate"),
    ];
    assert_eq!(vectors.len(), 3);
    unimplemented!(
        "spec gap: WHATWG HTML §7.4 History API missing ({} WPT vectors: {:?})",
        vectors.len(),
        vectors[0]
    );
}

/// WHATWG HTML §2.7.3 StructuredSerialize / `structuredClone` and §9.3 `MessageChannel`:
/// Cyclic object graph cloning, `Transferable` detachment, `DataCloneError`, and `MessagePort` queues.
#[test]
#[ignore = "spec gap: WHATWG HTML §2.7.3/§9.3 — structuredClone and MessageChannel/BroadcastChannel are not implemented"]
fn html_gap_structured_clone_and_message_channel() {
    let vectors = [
        (
            "cyclic_object",
            "preserves shared reference identity across cycle",
        ),
        (
            "transfer_array_buffer",
            "detaches source buffer and transfers ownership",
        ),
        ("clone_function", "throws DataCloneError"),
        (
            "message_port_start",
            "buffers posted messages until port.start() is called",
        ),
    ];
    assert_eq!(vectors.len(), 4);
    unimplemented!(
        "spec gap: WHATWG HTML §2.7.3/§9.3 missing ({} WPT vectors: {:?})",
        vectors.len(),
        vectors[0]
    );
}

/// WHATWG HTML §4.13 Custom elements and `<template>` inert document fragments.
#[test]
#[ignore = "spec gap: WHATWG HTML §4.13 — Custom Elements registry and <template> inert fragments are not implemented"]
fn html_gap_custom_elements_and_html_templates() {
    let vectors = [
        (
            "customElements.define",
            "valid custom element name requires ASCII hyphen",
        ),
        (
            "connectedCallback",
            "invoked when upgraded element connects to document",
        ),
        (
            "template.content",
            "inert DocumentFragment does not execute scripts or load media",
        ),
    ];
    assert_eq!(vectors.len(), 3);
    unimplemented!(
        "spec gap: WHATWG HTML §4.13 missing ({} WPT vectors: {:?})",
        vectors.len(),
        vectors[0]
    );
}
