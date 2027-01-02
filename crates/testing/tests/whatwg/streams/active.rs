//! Active WHATWG Streams tests exercising real shipped Ironside incremental streaming APIs.
//!
//! - `ironside_widget::StreamingMarkdownState` (chunked streaming Markdown parser
//!   with settled-block sealing and sub-quadratic reparse accounting)
//! - `ironside_kernel::InMemoryEventStore` (bounded ring-buffer event/patch stream
//!   with cursor catch-up and compaction window eviction)

use ironside_core::agent::{
    ActionLogEntry, ActionLogOutcome, Actor, LogicalTick, Revision, RevisionPatch,
};
use ironside_kernel::{EventStore, InMemoryEventStore, PatchRange};
use ironside_widget::{StreamingBlock, StreamingMarkdownState};
use serde_json::json;

fn make_patch_entry(seq: u64, from: u64, to: u64) -> ActionLogEntry {
    ActionLogEntry {
        seq,
        revision_before: Revision::new(from),
        revision_after: Revision::new(to),
        tick: LogicalTick::new(seq),
        actor: Actor::human("stream-test"),
        action: "stream.append".into(),
        target: None,
        params: json!({ "seq": seq }),
        outcome: ActionLogOutcome::Applied {
            output: json!({ "rev": to }),
        },
        trace: None,
        patch: Some(RevisionPatch {
            from: Revision::new(from),
            to: Revision::new(to),
            operations: vec![json!({ "op": "replace", "path": "/v", "value": to })],
        }),
    }
}

/// Active: real `StreamingMarkdownState` produces chunk-invariant output and seals settled blocks.
#[test]
fn streams_active_real_streaming_markdown_chunk_invariance_and_sealing() {
    let doc = concat!(
        "# Stream Title\n\n",
        "First paragraph line.\n\n",
        "```rust\nlet x = 1;\n```\n",
        "[[slot:approval-1]]\n",
        "- [x] done\n- [ ] pending\n\n",
        "Trailing text without newline"
    );

    let mut whole = StreamingMarkdownState::new();
    whole.push_chunk(doc);
    whole.finish();
    let expected = whole.blocks();
    assert_eq!(expected.len(), 6);
    assert!(matches!(
        expected[0],
        StreamingBlock::Heading { level: 1, .. }
    ));
    assert!(matches!(expected[2], StreamingBlock::CodeBlock { .. }));
    assert!(matches!(
        expected[3],
        StreamingBlock::InlineSlot { ref slot_id } if slot_id == "approval-1"
    ));

    // Chunked streaming across 1-byte, 3-byte, and 11-byte boundaries MUST match whole-doc parse.
    for chunk_size in [1usize, 3, 11] {
        let mut streamed = StreamingMarkdownState::new();
        streamed.push_chunk("");
        assert_eq!(streamed.settled_len(), 0);

        let mut prev_settled = 0usize;
        for bytes in doc.as_bytes().chunks(chunk_size) {
            let s = std::str::from_utf8(bytes).expect("ASCII fixture");
            streamed.push_chunk(s);
            assert!(
                streamed.settled_len() >= prev_settled,
                "settled_len must be monotonically non-decreasing"
            );
            prev_settled = streamed.settled_len();
        }
        assert!(
            streamed.settled_len() >= 4,
            "completed blocks must seal early"
        );
        streamed.finish();
        assert_eq!(streamed.blocks(), expected);
        // Second finish() is idempotent.
        let bytes_after_first = streamed.total_reparse_bytes();
        streamed.finish();
        assert_eq!(streamed.total_reparse_bytes(), bytes_after_first);
    }
}

/// Active: real `InMemoryEventStore` enforces bounded ring-buffer eviction and cursor catch-up.
#[test]
fn streams_active_real_kernel_event_store_patch_stream_and_window() {
    let mut store = InMemoryEventStore::with_capacity(3);
    assert_eq!(store.capacity(), 3);
    assert!(!store.is_truncated());

    for i in 1..=3 {
        store.append(make_patch_entry(i, i - 1, i)).unwrap();
    }
    assert!(!store.is_truncated());
    assert_eq!(
        store
            .patches_since(Revision::new(3), Revision::new(3))
            .unwrap(),
        PatchRange::UpToDate
    );
    assert_eq!(
        store
            .patches_since(Revision::new(5), Revision::new(3))
            .unwrap(),
        PatchRange::InvalidRange {
            since: Revision::new(5),
            current: Revision::new(3),
        }
    );

    let range = store
        .patches_since(Revision::new(0), Revision::new(3))
        .unwrap();
    assert!(matches!(range, PatchRange::Patches(ref p) if p.len() == 3));

    // Appending a 4th entry evicts seq=1 (capacity 3) and marks stream truncated.
    store.append(make_patch_entry(4, 3, 4)).unwrap();
    assert!(store.is_truncated());
    assert_eq!(store.oldest_patch_base().unwrap(), Some(Revision::new(1)));
    assert!(matches!(
        store.patches_since(Revision::new(0), Revision::new(4)).unwrap(),
        PatchRange::WindowExceeded {
            oldest_available: Some(rev)
        } if rev == Revision::new(1)
    ));

    // Pruning patches advances window floor cleanly.
    let pruned = store.prune_patches_before(Revision::new(2)).unwrap();
    assert_eq!(pruned, 1);
    assert!(matches!(
        store
            .patches_since(Revision::new(1), Revision::new(4))
            .unwrap(),
        PatchRange::WindowExceeded { .. }
    ));
    let tail = store
        .patches_since(Revision::new(2), Revision::new(4))
        .unwrap();
    assert!(matches!(tail, PatchRange::Patches(ref p) if p.len() == 2));
}
