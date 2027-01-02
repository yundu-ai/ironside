//! Active WHATWG Infra conformance tests backed by real shipped `ironside_core::text` APIs
//! (UTF-16/UTF-8 boundary conversion, UAX #29 grapheme boundaries, UAX #9 BiDi resolution,
//! and UTF-8/scalar-safe `TextEditor`/`TextEditorModel`).

use ironside_core::text::{
    TextDirection, TextEditor, TextEditorModel, base_direction, byte_offset_to_utf16_offset,
    is_strong_ltr, is_strong_rtl, layout_bidi_line, layout_bidi_line_with_direction,
    logical_to_visual_x, next_grapheme_boundary, prev_grapheme_boundary, resolve_bidi_paragraph,
    selection_visual_spans, utf16_offset_to_byte_offset, visual_x_to_logical,
};

/// WPT-grade UTF-16 ↔ UTF-8 boundary roundtrip matrix covering ASCII, Latin-1, CJK,
/// supplementary-plane astral scalars (surrogate pairs), Emoji ZWJ, flags, combining marks,
/// CRLF/LF, and mixed RTL/LTR scripts via `byte_offset_to_utf16_offset` & `utf16_offset_to_byte_offset`.
#[test]
fn infra_utf16_utf8_offset_roundtrip_matrix() {
    let corpus: &[&str] = &[
        "",
        "a",
        "hello, world!",
        "\r\n\n\r\t ",
        "café naïve Ωmega Яблоко",
        "中文日本語한국어€",
        "😀🎉🚀𝄞𠀀",
        "a😀b中c𝄞d",
        "👨‍👩‍👧‍👦👩‍🚀👍🏽",
        "🇨🇳🇺🇸🇯🇵",
        "e\u{0301} vs é vs a\u{0300}\u{0301}",
        "Hello مرحبا שלום 世界 🌍\r\nLine 2",
    ];

    for &text in corpus {
        let total_u16 = text.encode_utf16().count();
        assert_eq!(byte_offset_to_utf16_offset(text, 0), 0);
        assert_eq!(utf16_offset_to_byte_offset(text, 0), 0);
        assert_eq!(byte_offset_to_utf16_offset(text, text.len()), total_u16);
        assert_eq!(utf16_offset_to_byte_offset(text, total_u16), text.len());

        // Every valid UTF-8 char boundary must roundtrip losslessly.
        let mut expected_u16 = 0usize;
        for (byte_idx, ch) in text.char_indices() {
            assert_eq!(
                byte_offset_to_utf16_offset(text, byte_idx),
                expected_u16,
                "byte->utf16 mismatch at byte {byte_idx} in {text:?}"
            );
            assert_eq!(
                utf16_offset_to_byte_offset(text, expected_u16),
                byte_idx,
                "utf16->byte mismatch at u16 {expected_u16} in {text:?}"
            );

            // Mid-surrogate offset (for non-BMP scalar with len_utf16 == 2) snaps cleanly to scalar start.
            if ch.len_utf16() == 2 {
                let mid = expected_u16 + 1;
                let snapped = utf16_offset_to_byte_offset(text, mid);
                assert_eq!(snapped, byte_idx, "mid-surrogate must snap to scalar start");
                assert!(text.is_char_boundary(snapped));
            }

            // Interior UTF-8 continuation bytes clamp backward to the owning scalar boundary.
            for inner in (byte_idx + 1)..(byte_idx + ch.len_utf8()) {
                assert_eq!(byte_offset_to_utf16_offset(text, inner), expected_u16);
            }

            expected_u16 += ch.len_utf16();
        }
        assert_eq!(expected_u16, total_u16);

        // Out-of-bounds offsets clamp safely without panic.
        for oob in [text.len() + 1, text.len() + 64, usize::MAX] {
            assert_eq!(byte_offset_to_utf16_offset(text, oob), total_u16);
        }
        for oob in [total_u16 + 1, total_u16 + 64, usize::MAX] {
            assert_eq!(utf16_offset_to_byte_offset(text, oob), text.len());
        }
    }
}

/// UAX #29 extended grapheme cluster boundary traversal symmetry and invalid-byte clamping
/// via `next_grapheme_boundary` and `prev_grapheme_boundary`.
#[test]
fn infra_grapheme_boundaries_symmetry_and_crlf_zwj() {
    let cases: &[(&str, usize)] = &[
        ("", 0),
        ("abc", 3),
        ("\r\n", 1),
        ("a\r\nb\nc", 5),
        ("e\u{0301}", 1),
        ("a\u{0300}\u{0301}b", 2),
        ("中文", 2),
        ("👨‍👩‍👧‍👦", 1),
        ("👍🏽", 1),
        ("🇯🇵🇨🇳", 2),
        ("A👨‍👩‍👧‍👦B\r\n中e\u{0301}", 6),
    ];

    for &(text, expected_clusters) in cases {
        let mut forward = vec![0usize];
        let mut pos = 0usize;
        while pos < text.len() {
            let next = next_grapheme_boundary(text, pos);
            assert!(next > pos, "forward grapheme progress stalled in {text:?}");
            assert!(text.is_char_boundary(next));
            forward.push(next);
            pos = next;
        }
        assert_eq!(
            forward.len() - 1,
            expected_clusters,
            "cluster count for {text:?}"
        );

        let mut backward = vec![text.len()];
        let mut rpos = text.len();
        while rpos > 0 {
            let prev = prev_grapheme_boundary(text, rpos);
            assert!(
                prev < rpos,
                "backward grapheme progress stalled in {text:?}"
            );
            assert!(text.is_char_boundary(prev));
            backward.push(prev);
            rpos = prev;
        }
        backward.reverse();
        assert_eq!(forward, backward, "forward/backward mismatch for {text:?}");

        // Interior non-char-boundary offsets and OOB offsets must never panic.
        for b in 0..=text.len().saturating_add(4) {
            let n = next_grapheme_boundary(text, b);
            let p = prev_grapheme_boundary(text, b);
            assert!(n <= text.len() && text.is_char_boundary(n));
            assert!(p <= text.len() && text.is_char_boundary(p));
        }
    }
}

/// UAX #9 BiDi scalar directionality predicates (`is_strong_ltr`, `is_strong_rtl`) and
/// paragraph base direction P2/P3 resolution (`base_direction`, `resolve_bidi_paragraph`).
#[test]
fn infra_bidi_scalar_classes_and_paragraph_resolution() {
    for c in ['A', 'z', 'Ω', 'Я', '中', 'あ', '한'] {
        assert!(is_strong_ltr(c), "{c:?} should be strong LTR");
        assert!(!is_strong_rtl(c));
    }
    for c in ['א', 'ש', 'ת', 'ا', 'ب', 'م', 'ي'] {
        assert!(is_strong_rtl(c), "{c:?} should be strong RTL");
        assert!(!is_strong_ltr(c));
    }
    for c in [' ', '0', '9', '.', '!', '-', '😀', '\n'] {
        assert!(!is_strong_ltr(c));
        assert!(!is_strong_rtl(c));
    }

    let dir_cases: &[(&str, TextDirection)] = &[
        ("", TextDirection::Ltr),
        ("12345 !@#", TextDirection::Ltr),
        ("Hello مرحبا", TextDirection::Ltr),
        ("   123 مرحبا Hello", TextDirection::Rtl),
        ("שלום world", TextDirection::Rtl),
        ("中文 + שלום", TextDirection::Ltr),
    ];

    for &(text, expected_dir) in dir_cases {
        assert_eq!(
            base_direction(text),
            expected_dir,
            "base_direction({text:?})"
        );

        let auto = resolve_bidi_paragraph(text, None);
        assert_eq!(auto.paragraph_direction, expected_dir);
        let char_count = text.chars().count();
        assert_eq!(auto.char_levels.len(), char_count);
        assert_eq!(auto.visual_char_order.len(), char_count);

        // Visual char order must be a valid permutation of 0..char_count.
        let mut sorted = auto.visual_char_order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..char_count).collect::<Vec<_>>());

        // Explicit direction override must honor requested base direction.
        let forced_rtl = resolve_bidi_paragraph(text, Some(TextDirection::Rtl));
        assert_eq!(forced_rtl.paragraph_direction, TextDirection::Rtl);
        let forced_ltr = resolve_bidi_paragraph(text, Some(TextDirection::Ltr));
        assert_eq!(forced_ltr.paragraph_direction, TextDirection::Ltr);
    }
}

/// BiDi visual run segmentation and logical ↔ visual coordinate mapping invariants.
#[test]
fn infra_bidi_visual_runs_and_coordinate_mapping() {
    let lines = ["", "Hello World", "مرحبا بالعالم", "Hello مرحبا 123 世界"];
    let advance = 8.0_f32;

    for &line in &lines {
        let runs = layout_bidi_line(line, advance);
        if line.is_empty() {
            assert!(runs.is_empty());
            assert_eq!(logical_to_visual_x(line, 0, advance), 0.0);
            assert_eq!(visual_x_to_logical(line, 10.0, advance), 0);
            assert!(selection_visual_spans(line, 0, 0, advance).is_empty());
            continue;
        }

        // Visual runs must be contiguous left-to-right and slice valid UTF-8 boundaries.
        let mut prev_x = 0.0_f32;
        for run in &runs {
            assert!(line.is_char_boundary(run.byte_start));
            assert!(line.is_char_boundary(run.byte_end));
            assert!(run.byte_start < run.byte_end);
            assert!((run.visual_x_start - prev_x).abs() < 1e-4);
            assert!(run.visual_x_end > run.visual_x_start);
            prev_x = run.visual_x_end;
        }

        let explicit_rtl = layout_bidi_line_with_direction(line, advance, Some(TextDirection::Rtl));
        assert!(!explicit_rtl.is_empty());

        // Every logical char boundary maps to a finite non-negative x within line width.
        for (byte_idx, _) in line.char_indices() {
            let vx = logical_to_visual_x(line, byte_idx, advance);
            assert!(vx.is_finite() && vx >= 0.0 && vx <= prev_x + 1e-3);
            let mapped_back = visual_x_to_logical(line, vx, advance);
            assert!(mapped_back <= line.len() && line.is_char_boundary(mapped_back));
        }

        // Reversed selection endpoints produce identical non-empty visual spans.
        let fwd_spans = selection_visual_spans(line, 0, line.len(), advance);
        let rev_spans = selection_visual_spans(line, line.len(), 0, advance);
        assert_eq!(fwd_spans, rev_spans);
        assert!(!fwd_spans.is_empty());
        for (x0, x1) in fwd_spans {
            assert!(x1 > x0);
        }
    }
}

/// Scalar-safe `TextEditor` byte/UTF-16 range editing, reversed/OOB clamping, multiline navigation,
/// password masking, IME preedit isolation, and bounded undo history (`<= 256`).
#[test]
fn infra_text_editor_scalar_safe_editing_and_bounded_undo() {
    let mut ed = TextEditor::with_text("A😀中B");
    // UTF-16 offsets: A=[0,1), 😀=[1,3), 中=[3,4), B=[4,5)
    assert_eq!(ed.byte_index_for_char_index(0), 0);
    assert_eq!(ed.byte_index_for_char_index(1), 1);
    assert_eq!(ed.byte_index_for_char_index(2), 5);
    assert_eq!(ed.byte_index_for_char_index(3), 8);
    assert_eq!(ed.byte_index_for_char_index(99), ed.text.len());

    // Reversed UTF-16 selection range selects "😀中".
    ed.set_selection_utf16_range(4, 1);
    assert_eq!(ed.selected_text(), Some("😀中"));

    // Mid-surrogate replacement snaps cleanly without panicking or producing invalid UTF-8.
    ed.replace_utf16_range(2, 4, "!");
    assert_eq!(ed.text, "A!B");
    assert!(ed.undo());
    assert_eq!(ed.text, "A😀中B");
    assert!(ed.redo());
    assert_eq!(ed.text, "A!B");

    // Non-char-boundary byte range replacement clamps cleanly.
    let mut ed2 = TextEditor::with_text("中文测试");
    ed2.replace_byte_range(1, 5, "X");
    assert!(ed2.text.is_char_boundary(ed2.cursor_position));
    assert_eq!(ed2.text, "X文测试");

    // Password masking counts Unicode scalars, not UTF-8 bytes, and splices IME preedit safely.
    let mut pw = TextEditor::with_text("A😀中");
    pw.set_preedit("ni".to_string(), Some((0, 99)));
    assert_eq!(pw.preedit_cursor, Some((0, 2)));
    assert_eq!(pw.display_text(true), "•••ni");
    pw.commit_ime("你");
    assert_eq!(pw.text, "A😀中你");
    assert!(pw.preedit.is_none());

    // Multiline navigation preserves column across UTF-8 multibyte lines.
    let mut multi = TextEditor::with_text("alpha\n中文行\nend");
    multi.set_cursor_at_byte(multi.text.len(), false);
    multi.move_up(false);
    multi.move_line_start(false);
    multi.move_right(true);
    assert_eq!(multi.selected_text(), Some("中"));

    // Bounded undo stack caps at 256 snapshots.
    let mut bounded = TextEditor::new();
    for i in 0..300 {
        bounded.break_undo_coalesce();
        bounded.insert(&format!("{i} "));
    }
    assert_eq!(bounded.undo_len(), 256);
}

/// `TextEditorModel` time-windowed undo coalescing, isolated preedit, and EditLease conflict check.
#[test]
fn infra_text_editor_model_coalescing_and_lease_arbitration() {
    let mut model = TextEditorModel::new();
    model.insert_at_ms("a", 100);
    model.insert_at_ms("b", 200); // within 500ms window -> coalesced
    model.insert_at_ms("c", 900); // > 500ms -> new undo transaction
    assert_eq!(model.text(), "abc");

    assert!(model.undo());
    assert_eq!(model.text(), "ab");
    assert!(model.undo());
    assert_eq!(model.text(), "");

    // Conflicting EditLease must be rejected without mutating text.
    model.insert_at_ms("hello world", 1000);
    let conflict = model
        .apply_leased_replace("agent-b", Some("agent-a"), 0, 5, "hi", 1100)
        .expect_err("conflicting lease holder must fail");
    assert_eq!(conflict.requested_by, "agent-b");
    assert_eq!(conflict.active_holder, "agent-a");
    assert_eq!(model.text(), "hello world");

    // Matching lease holder succeeds.
    model
        .apply_leased_replace("agent-a", Some("agent-a"), 0, 5, "hi", 1200)
        .expect("matching lease holder succeeds");
    assert_eq!(model.text(), "hi world");
}
