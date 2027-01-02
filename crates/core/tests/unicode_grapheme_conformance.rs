//! Offline Unicode 18.0.0 UAX #29 extended grapheme cluster conformance tests (ADR-0050).

mod support;

use ironside_core::text::{
    TextEditor, TextEditorModel, next_grapheme_boundary, prev_grapheme_boundary,
};
use unicode_segmentation::UnicodeSegmentation;

const GRAPHEME_BREAK_TEST: &str = "18.0.0/GraphemeBreakTest.txt.gz";
const GRAPHEME_BREAK_TEST_SHA256: &str =
    "b0cf047ee94485bbdc846de2b902f5f8a815f6b674f9d04223cddadd91c9df31";
const EXPECTED_GRAPHEME_CASES: usize = 853;

fn assert_bidirectional_grapheme_parity(sample: &str) {
    let expected: Vec<usize> = sample
        .grapheme_indices(true)
        .map(|(idx, _)| idx)
        .chain(std::iter::once(sample.len()))
        .collect();

    let mut forward = vec![0usize];
    let mut pos = 0usize;
    while pos < sample.len() {
        let next = next_grapheme_boundary(sample, pos);
        assert!(
            next > pos,
            "forward boundary must strictly advance on {sample:?}"
        );
        forward.push(next);
        pos = next;
    }
    assert_eq!(
        forward, expected,
        "forward boundaries mismatch for {sample:?}"
    );

    let mut backward = vec![sample.len()];
    let mut pos = sample.len();
    while pos > 0 {
        let prev = prev_grapheme_boundary(sample, pos);
        assert!(
            prev < pos,
            "backward boundary must strictly retreat on {sample:?}"
        );
        backward.push(prev);
        pos = prev;
    }
    backward.reverse();
    assert_eq!(
        backward, expected,
        "backward boundaries mismatch for {sample:?}"
    );
}

fn parse_grapheme_break_line(line: &str) -> Option<(String, Vec<usize>)> {
    let body = line.split('#').next().unwrap_or("").trim();
    if body.is_empty() {
        return None;
    }
    let mut sample = String::new();
    let mut boundaries = Vec::new();
    for token in body.split_whitespace() {
        match token {
            "÷" => boundaries.push(sample.len()),
            "×" => {}
            hex => {
                let code_point = u32::from_str_radix(hex, 16)
                    .unwrap_or_else(|error| panic!("bad code point {hex}: {error}"));
                let ch = char::from_u32(code_point)
                    .unwrap_or_else(|| panic!("invalid scalar value U+{hex}"));
                sample.push(ch);
            }
        }
    }
    Some((sample, boundaries))
}

fn forward_boundaries(sample: &str) -> Vec<usize> {
    let mut boundaries = vec![0usize];
    let mut pos = 0usize;
    while pos < sample.len() {
        let next = next_grapheme_boundary(sample, pos);
        if next <= pos {
            break;
        }
        boundaries.push(next);
        pos = next;
    }
    boundaries
}

fn backward_boundaries(sample: &str) -> Vec<usize> {
    let mut boundaries = vec![sample.len()];
    let mut pos = sample.len();
    while pos > 0 {
        let prev = prev_grapheme_boundary(sample, pos);
        if prev >= pos {
            break;
        }
        boundaries.push(prev);
        pos = prev;
    }
    boundaries.reverse();
    boundaries
}

#[test]
fn grapheme_break_test_18_0_0_full_conformance() {
    let text = support::load_verified_fixture(GRAPHEME_BREAK_TEST, GRAPHEME_BREAK_TEST_SHA256);
    support::assert_header(&text, "# GraphemeBreakTest-18.0.0.txt");

    let mut cases = 0usize;
    let mut boundary_checks = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for (line_index, line) in text.lines().enumerate() {
        let Some((sample, expected)) = parse_grapheme_break_line(line) else {
            continue;
        };
        cases += 1;
        boundary_checks += expected.len();
        let forward = forward_boundaries(&sample);
        let backward = backward_boundaries(&sample);
        if forward != expected || backward != expected {
            failures.push(format!(
                "line {}: sample {sample:?} expected {expected:?} forward {forward:?} backward {backward:?}",
                line_index + 1
            ));
        }
    }

    println!(
        "GraphemeBreakTest-18.0.0: cases={cases} matched={} boundary_checks={boundary_checks}",
        cases - failures.len()
    );
    assert!(
        failures.is_empty(),
        "GraphemeBreakTest failures ({}/{}):\n{}",
        failures.len(),
        cases,
        failures.join("\n")
    );
    assert_eq!(
        cases, EXPECTED_GRAPHEME_CASES,
        "expected {EXPECTED_GRAPHEME_CASES} GraphemeBreakTest cases"
    );
}

#[test]
fn grapheme_a_zwj_b_backspace_deletes_only_b_and_undo_restores() {
    let text = "a\u{200D}b";
    assert_bidirectional_grapheme_parity(text);

    let mut model = TextEditorModel::with_text(text);
    model.delete_backward_at_ms(1_000);
    assert_eq!(model.text(), "a\u{200D}");
    assert!(model.undo());
    assert_eq!(model.text(), text);
}

#[test]
fn grapheme_scripts_hangul_devanagari_arabic_flags_zwj_move_delete_undo() {
    // Decomposed Hangul (L+V+T: ᄒ + ᅡ + ᆫ), Devanagari conjunct (क + ् + ष),
    // Arabic base + harakat (م + َ + ّ), regional flag (🇨🇳), ZWJ family (👨‍👩‍👧‍👦).
    let hangul = "\u{1112}\u{1161}\u{11AB}";
    let devanagari = "\u{0915}\u{094D}\u{0937}";
    let arabic = "\u{0645}\u{064E}\u{0651}";
    let flag = "\u{1F1E8}\u{1F1F3}";
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";

    for sample in [
        hangul,
        devanagari,
        arabic,
        flag,
        family,
        "\r\n",
        "e\u{0301}",
    ] {
        assert_bidirectional_grapheme_parity(sample);
        assert_eq!(next_grapheme_boundary(sample, 0), sample.len());
        assert_eq!(prev_grapheme_boundary(sample, sample.len()), 0);
    }

    let combined = format!("{hangul}{devanagari}{arabic}{flag}{family}");
    assert_bidirectional_grapheme_parity(&combined);

    let mut editor = TextEditor::with_text(&combined);
    editor.set_cursor_at_byte(0, false);
    editor.move_right(true);
    assert_eq!(editor.selected_text(), Some(hangul));
    editor.delete_forward();
    assert_eq!(editor.text, format!("{devanagari}{arabic}{flag}{family}"));

    let mut model = TextEditorModel::with_text(&combined);
    model.delete_backward_at_ms(100);
    assert_eq!(model.text(), format!("{hangul}{devanagari}{arabic}{flag}"));
    assert!(model.undo());
    assert_eq!(model.text(), combined);
}
