use proptest::prelude::*;

use super::{
    ActionLogEntry, ActionLogOutcome, Actor, LogicalTick, MAX_TRACESTATE_BYTES,
    MAX_TRACESTATE_ENTRIES, ParsedTraceParent, ParsedTraceState, Revision, TraceContext,
    TraceContextError, TraceField,
};

const VALID_TP: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

#[test]
fn parses_valid_v0_traceparent_and_helpers() {
    let parsed = ParsedTraceParent::parse(VALID_TP).expect("valid v0 traceparent");
    assert_eq!(parsed.version, 0x00);
    assert!(parsed.is_sampled());
    assert_eq!(parsed.trace_id_hex(), "4bf92f3577b34da6a3ce929d0e0e4736");
    assert_eq!(parsed.parent_id_hex(), "00f067aa0ba902b7");
    assert_eq!(parsed.to_canonical_header(), VALID_TP);

    let child = parsed.with_parent_id([0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
    assert_eq!(
        child.to_canonical_header(),
        "00-4bf92f3577b34da6a3ce929d0e0e4736-1122334455667788-01"
    );

    let trimmed = ParsedTraceParent::parse(&format!(" \t{VALID_TP}  ")).expect("trimmed ows");
    assert_eq!(trimmed, parsed);
}

#[test]
fn accepts_forward_compatible_future_versions_and_rejects_ff() {
    let future_exact = "01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-00";
    let parsed = ParsedTraceParent::parse(future_exact).expect("v01 exact");
    assert_eq!(parsed.version, 0x01);
    assert!(!parsed.is_sampled());
    assert_eq!(parsed.to_canonical_header(), future_exact);

    let future_ext = "fe-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01-ext1-ext2";
    let parsed_ext = ParsedTraceParent::parse(future_ext).expect("vfe with extension");
    assert_eq!(parsed_ext.version, 0xfe);
    assert_eq!(
        parsed_ext.to_canonical_header(),
        "fe-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01"
    );

    let bad_future = "01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01extra";
    assert_eq!(
        ParsedTraceParent::parse(bad_future),
        Err(TraceContextError::InvalidTraceParentFormat)
    );

    let bad_v0 = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01-extra";
    assert_eq!(
        ParsedTraceParent::parse(bad_v0),
        Err(TraceContextError::InvalidTraceParentLength)
    );

    let bad_ff = "ff-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
    assert_eq!(
        ParsedTraceParent::parse(bad_ff),
        Err(TraceContextError::InvalidTraceParentVersion)
    );
}

#[test]
fn rejects_all_zero_ids_uppercase_hex_and_control_chars() {
    assert_eq!(
        ParsedTraceParent::parse("00-00000000000000000000000000000000-00f067aa0ba902b7-01"),
        Err(TraceContextError::AllZeroTraceId)
    );
    assert_eq!(
        ParsedTraceParent::parse("00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01"),
        Err(TraceContextError::AllZeroParentId)
    );
    assert_eq!(
        ParsedTraceParent::parse("00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01"),
        Err(TraceContextError::InvalidTraceParentHex)
    );
    assert_eq!(
        ParsedTraceParent::parse("00-4bf92f3577b34da6a3ce929d0e0e4736-00F067AA0BA902B7-01"),
        Err(TraceContextError::InvalidTraceParentHex)
    );
    assert_eq!(
        ParsedTraceParent::parse(&format!("{VALID_TP}\n")),
        Err(TraceContextError::InvalidTraceParentFormat)
    );
}

#[test]
fn normalizes_tracestate_dedup_limits_and_drops_when_traceparent_invalid() {
    let ctx = TraceContext::from_traceparent(VALID_TP).with_tracestate(
        " rojo=00f067aa0ba902b7 , 1tenant@vendor=val 1 , BADKEY=1, rojo=second, empty=, bad=a=b, ctrl=x\x07y ",
    );
    let outcome = ctx.normalize();
    let norm = outcome.normalized.expect("normalized trace");
    assert_eq!(norm.traceparent.as_deref(), Some(VALID_TP));
    assert_eq!(
        norm.tracestate.as_deref(),
        Some("rojo=00f067aa0ba902b7,1tenant@vendor=val 1")
    );
    assert!(
        outcome
            .diagnostics
            .contains(&TraceContextError::InvalidTraceStateEntry)
    );
    assert!(
        outcome
            .diagnostics
            .contains(&TraceContextError::DuplicateTraceStateKey)
    );
    assert_eq!(
        outcome.parsed_state.as_ref().and_then(|s| s.get("rojo")),
        Some("00f067aa0ba902b7")
    );

    let invalid = TraceContext::from_traceparent("ff-bad").with_tracestate("rojo=1");
    let invalid_out = invalid.normalize();
    assert!(invalid_out.normalized.is_none());
    assert!(invalid_out.parsed_parent.is_none());
    assert!(invalid_out.parsed_state.is_none());
    assert_eq!(invalid_out.diagnostics.len(), 1);
    assert_eq!(invalid_out.diagnostics[0].field(), TraceField::TraceParent);

    let orphan = TraceContext {
        traceparent: None,
        tracestate: Some("rojo=1".into()),
    };
    let orphan_out = orphan.normalize();
    assert!(orphan_out.normalized.is_none());
    assert_eq!(
        orphan_out.diagnostics,
        vec![TraceContextError::TraceStateDroppedWithoutTraceParent]
    );
}

#[test]
fn enforces_tracestate_entry_and_byte_limits() {
    let too_many = (0..40)
        .map(|i| format!("k{i}=v{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let (parsed, diags) = ParsedTraceState::parse_sanitized(&too_many);
    let parsed = parsed.expect("kept up to 32 entries");
    assert_eq!(parsed.len(), MAX_TRACESTATE_ENTRIES);
    assert!(diags.contains(&TraceContextError::TraceStateTooManyEntries));

    let long_val = "a".repeat(200);
    let too_long = format!("k1={long_val},k2={long_val},k3={long_val}");
    let (parsed_long, diags_long) = ParsedTraceState::parse_sanitized(&too_long);
    let header = parsed_long
        .expect("kept entries within 512 bytes")
        .to_header_value();
    assert!(header.len() <= MAX_TRACESTATE_BYTES);
    assert!(diags_long.contains(&TraceContextError::TraceStateTooLong));
}

#[test]
fn action_log_entry_traceparent_accessor_works() {
    let entry = ActionLogEntry {
        seq: 1,
        revision_before: Revision::initial(),
        revision_after: Revision::new(1),
        tick: LogicalTick::new(0),
        actor: Actor::human("alice"),
        action: "demo.op".into(),
        target: None,
        params: serde_json::json!({}),
        outcome: ActionLogOutcome::Applied {
            output: serde_json::json!({}),
        },
        trace: Some(TraceContext::from_traceparent(VALID_TP)),
        patch: None,
    };
    assert_eq!(entry.traceparent(), Some(VALID_TP));
}

proptest! {
    #[test]
    fn normalize_never_panics_and_output_is_always_valid_canonical(
        raw_tp in proptest::option::of(".*"),
        raw_ts in proptest::option::of(".*"),
    ) {
        let ctx = TraceContext {
            traceparent: raw_tp,
            tracestate: raw_ts,
        };
        let out = ctx.normalize();
        if let Some(norm) = out.normalized {
            let tp = norm.traceparent.as_deref().expect("normalized always has traceparent");
            prop_assert_eq!(tp.len(), 55);
            prop_assert!(ParsedTraceParent::parse(tp).is_ok());
            if let Some(ts) = norm.tracestate.as_deref() {
                prop_assert!(ts.len() <= MAX_TRACESTATE_BYTES);
                let (reparsed, diags) = ParsedTraceState::parse_sanitized(ts);
                prop_assert!(diags.is_empty());
                prop_assert!(reparsed.expect("non-empty").len() <= MAX_TRACESTATE_ENTRIES);
            }
        }
    }
}
