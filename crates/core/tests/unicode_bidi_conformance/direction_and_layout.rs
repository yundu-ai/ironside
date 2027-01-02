use ironside_core::text::{
    BidiParagraphResolution, TextDirection, base_direction, layout_bidi_line,
    layout_bidi_line_with_direction, resolve_bidi_paragraph,
};

fn assert_permutation(order: &[usize], len: usize) {
    let mut sorted = order.to_vec();
    sorted.sort_unstable();
    let expected: Vec<usize> = (0..len).collect();
    assert_eq!(sorted, expected, "visual order must be a char permutation");
}

fn visual_text(resolution: &BidiParagraphResolution, input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    resolution
        .visual_char_order
        .iter()
        .map(|index| chars[*index])
        .collect()
}

#[test]
fn bidi_auto_and_explicit_paragraph_directions_and_reordering() {
    let mixed = "مرحبا 123 world";
    let auto_res = resolve_bidi_paragraph(mixed, None);
    assert_eq!(auto_res.paragraph_direction, TextDirection::Rtl);
    assert_eq!(auto_res.char_levels.len(), mixed.chars().count());
    assert_eq!(auto_res.visual_char_order.len(), mixed.chars().count());
    assert_permutation(&auto_res.visual_char_order, mixed.chars().count());

    let forced_ltr = resolve_bidi_paragraph(mixed, Some(TextDirection::Ltr));
    assert_eq!(forced_ltr.paragraph_direction, TextDirection::Ltr);
    assert_permutation(&forced_ltr.visual_char_order, mixed.chars().count());
    // Logical order is preserved by the input string and char_levels indexing.
    assert_eq!(forced_ltr.char_levels.len(), mixed.chars().count());
    assert!(forced_ltr.char_levels.contains(&1));
    assert!(forced_ltr.char_levels.contains(&0));
    let runs_ltr = layout_bidi_line_with_direction(mixed, 8.0, Some(TextDirection::Ltr));
    let runs_rtl = layout_bidi_line_with_direction(mixed, 8.0, Some(TextDirection::Rtl));
    assert!(!runs_ltr.is_empty() && !runs_rtl.is_empty());
    // In RTL paragraph, trailing "world" appears visually before leading Arabic run.
    let rtl_text: String = runs_rtl
        .iter()
        .map(|run| &mixed[run.byte_start..run.byte_end])
        .collect();
    let world = rtl_text.find("world").expect("latin run present");
    let arabic = rtl_text.find("مرحبا").expect("arabic run present");
    assert!(world < arabic, "expected visual order world before arabic");
    let ltr_text: String = runs_ltr
        .iter()
        .map(|run| &mixed[run.byte_start..run.byte_end])
        .collect();
    assert!(
        ltr_text.find("مرحبا").expect("arabic run") < ltr_text.find("world").expect("latin run"),
        "explicit LTR puts logical runs left-to-right"
    );

    // Mixed digits/punctuation with auto vs explicit paragraph direction.
    let digits_punct = "(45) مرحبا 123, שלום!";
    let auto_digits = resolve_bidi_paragraph(digits_punct, None);
    assert_eq!(auto_digits.paragraph_direction, TextDirection::Rtl);
    assert_permutation(&auto_digits.visual_char_order, digits_punct.chars().count());
    let explicit_ltr = resolve_bidi_paragraph(digits_punct, Some(TextDirection::Ltr));
    assert_eq!(explicit_ltr.paragraph_direction, TextDirection::Ltr);
    assert_permutation(
        &explicit_ltr.visual_char_order,
        digits_punct.chars().count(),
    );

    let auto_runs = layout_bidi_line(digits_punct, 8.0);
    let auto_run_text: String = auto_runs
        .iter()
        .map(|run| &digits_punct[run.byte_start..run.byte_end])
        .collect();
    assert!(auto_run_text.contains("123"), "digits run present");
    let auto_digit_run = auto_runs
        .iter()
        .find(|run| digits_punct[run.byte_start..run.byte_end].contains("123"))
        .expect("digit run");
    assert_eq!(
        auto_digit_run.direction,
        TextDirection::Ltr,
        "digits stay an LTR run inside an RTL paragraph"
    );
    for (needle, expected) in [("مرحبا", TextDirection::Rtl), ("שלום", TextDirection::Rtl)]
    {
        let run = auto_runs
            .iter()
            .find(|run| digits_punct[run.byte_start..run.byte_end].contains(needle))
            .unwrap_or_else(|| panic!("missing run for {needle}"));
        assert_eq!(run.direction, expected, "run direction for {needle}");
    }

    let ltr_runs = layout_bidi_line_with_direction(digits_punct, 8.0, Some(TextDirection::Ltr));
    let ltr_run_text: String = ltr_runs
        .iter()
        .map(|run| &digits_punct[run.byte_start..run.byte_end])
        .collect();
    let ltr_digits = ltr_run_text.find("123").expect("digits run present");
    let ltr_hebrew = ltr_run_text.find("שלום").expect("hebrew run present");
    let ltr_arabic = ltr_run_text.find("مرحبا").expect("arabic run present");
    assert!(
        ltr_hebrew < ltr_digits && ltr_digits < ltr_arabic,
        "explicit LTR reorders embedded RTL runs around the level-2 digit run, got {ltr_run_text:?}"
    );
    assert_ne!(
        auto_runs
            .iter()
            .map(|run| run.byte_start)
            .collect::<Vec<_>>(),
        ltr_runs
            .iter()
            .map(|run| run.byte_start)
            .collect::<Vec<_>>(),
        "explicit paragraph direction changes visual run order"
    );

    // Nested direction changes via isolates: LRI … PDI inside an RTL paragraph.
    let nested = "שלום \u{2066}hello مرحبا\u{2069} עולם world";
    let nested_res = resolve_bidi_paragraph(nested, None);
    assert_eq!(nested_res.paragraph_direction, TextDirection::Rtl);
    assert_eq!(nested_res.char_levels.len(), nested.chars().count());
    assert_permutation(&nested_res.visual_char_order, nested.chars().count());
    assert!(
        nested_res.char_levels.iter().any(|level| *level >= 2),
        "isolated LTR text inside RTL must use a deeper embedding level"
    );
    let forced_nested_ltr = resolve_bidi_paragraph(nested, Some(TextDirection::Ltr));
    assert_eq!(forced_nested_ltr.paragraph_direction, TextDirection::Ltr);
    assert_permutation(&forced_nested_ltr.visual_char_order, nested.chars().count());
    assert_ne!(
        nested_res.char_levels, forced_nested_ltr.char_levels,
        "explicit paragraph direction must change resolved embedding levels: rtl={:?} ltr={:?}",
        nested_res.char_levels, forced_nested_ltr.char_levels
    );
    assert_ne!(
        nested_res.visual_char_order, forced_nested_ltr.visual_char_order,
        "explicit paragraph direction must change visual order: rtl={:?} ltr={:?}",
        nested_res.visual_char_order, forced_nested_ltr.visual_char_order
    );
    let nested_runs = layout_bidi_line(nested, 8.0);
    assert!(
        nested_runs
            .iter()
            .any(|run| run.direction == TextDirection::Ltr)
            && nested_runs
                .iter()
                .any(|run| run.direction == TextDirection::Rtl),
        "nested paragraph should produce both LTR and RTL visual runs"
    );
    let nested_visual = visual_text(&nested_res, nested);
    assert_eq!(nested_visual.chars().count(), nested.chars().count());
}

#[test]
fn bidi_28_case_auto_direction_regression_subset() {
    let cases: [(&str, TextDirection); 28] = [
        ("", TextDirection::Ltr),
        ("hello", TextDirection::Ltr),
        ("Hello World 123", TextDirection::Ltr),
        ("中文测试", TextDirection::Ltr),
        ("123456", TextDirection::Ltr),
        ("!!! ???", TextDirection::Ltr),
        ("   \t ", TextDirection::Ltr),
        ("مرحبا", TextDirection::Rtl),
        ("שלום", TextDirection::Rtl),
        ("123 مرحبا", TextDirection::Rtl),
        ("... שלום", TextDirection::Rtl),
        ("hello مرحبا", TextDirection::Ltr),
        ("مرحبا hello", TextDirection::Rtl),
        ("中文 مرحبا", TextDirection::Ltr),
        ("مرحبا 中文", TextDirection::Rtl),
        ("(45) مرحبا", TextDirection::Rtl),
        ("[v0.6] hello", TextDirection::Ltr),
        ("\u{200F}123", TextDirection::Rtl),
        ("\u{200E}مرحبا", TextDirection::Ltr),
        ("\u{2067}hello\u{2069} مرحبا", TextDirection::Rtl),
        ("\u{2066}مرحبا\u{2069} hello", TextDirection::Ltr),
        ("2026-12-31 שלום", TextDirection::Rtl),
        ("😀 مرحبا", TextDirection::Rtl),
        ("😀 hello", TextDirection::Ltr),
        ("العربية 100%", TextDirection::Rtl),
        ("עברית 42!", TextDirection::Rtl),
        ("Daypulse · 45m", TextDirection::Ltr),
        ("جلسة قراءة 45m", TextDirection::Rtl),
    ];

    for (idx, (input, expected)) in cases.iter().enumerate() {
        assert_eq!(
            base_direction(input),
            *expected,
            "case #{idx} failed for {input:?}"
        );
        let res = resolve_bidi_paragraph(input, None);
        assert_eq!(
            res.paragraph_direction, *expected,
            "resolve case #{idx} failed"
        );
    }
}
