//! Public text editing, UTF-16 range, hit-test and multi-line BiDi selection contracts
//! backing the offline portions of iOS acceptance tickets 04 and 06 (ADR-0050).

use ironside_core::text::{
    TextEditor, TextEditorModel, byte_offset_to_utf16_offset, layout_bidi_line,
    next_grapheme_boundary, selection_visual_spans, utf16_offset_to_byte_offset,
};

#[test]
fn emoji_backspace_preserves_grapheme_undo_and_utf16_roundtrip() {
    let text = "阅读📚";
    assert_eq!(text.encode_utf16().count(), 4);
    assert_eq!(utf16_offset_to_byte_offset(text, 2), "阅读".len());
    assert_eq!(utf16_offset_to_byte_offset(text, 3), "阅读".len());
    assert_eq!(utf16_offset_to_byte_offset(text, 4), text.len());
    assert_eq!(byte_offset_to_utf16_offset(text, "阅读".len()), 2);
    assert_eq!(byte_offset_to_utf16_offset(text, text.len()), 4);
    assert!(text.is_char_boundary(utf16_offset_to_byte_offset(text, 3)));

    // Backspace deletes the whole non-BMP grapheme cluster, never half a surrogate pair.
    let mut editor = TextEditor::with_text(text);
    editor.delete_backward();
    assert_eq!(editor.text, "阅读");
    assert!(editor.undo());
    assert_eq!(editor.text, text);

    let mut model = TextEditorModel::with_text(text);
    model.delete_backward_at_ms(100);
    assert_eq!(model.text(), "阅读");
    assert!(model.undo());
    assert_eq!(model.text(), text);

    // A UTF-16 range covering the emoji replaces it atomically and undo restores the full cluster.
    let mut replaced = TextEditor::with_text(text);
    replaced.replace_utf16_range(2, 4, "书");
    assert_eq!(replaced.text, "阅读书");
    assert!(replaced.undo());
    assert_eq!(replaced.text, text);

    let family = "A👨‍👩‍👧‍👦B";
    let mut composed = TextEditor::with_text(family);
    composed.set_cursor_at_byte("A👨‍👩‍👧‍👦".len(), false);
    composed.delete_backward();
    assert_eq!(composed.text, "AB");
}

#[test]
fn multiline_mixed_direction_hit_test_selection_and_bidi_contract() {
    let text = "Hello مرحبا\n中文 123 📚\nשלום 45";
    let line_height = 20.0_f32;
    let advance = 10.0_f32;
    let model = TextEditorModel::with_text(text);

    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    assert_eq!(line_starts.len(), 3);

    for (line_idx, &line_start) in line_starts.iter().enumerate() {
        let y = line_idx as f32 * line_height + 4.0;
        let line_end = text[line_start..]
            .find('\n')
            .map(|rel| line_start + rel)
            .unwrap_or(text.len());
        for x in [0.0_f32, 35.0, 200.0] {
            let hit = model.hit_test_visual(x, y, line_height, advance);
            assert!(
                text.is_char_boundary(hit),
                "hit {hit} must be a UTF-8 boundary"
            );
            assert!(
                (line_start..=line_end).contains(&hit),
                "hit {hit} should stay on line {line_idx} ({line_start}..{line_end})"
            );
            let mut aligned = hit == line_start || hit == line_end;
            let mut pos = line_start;
            while pos < line_end {
                let next = next_grapheme_boundary(text, pos).min(line_end);
                assert!(next > pos);
                if hit == next {
                    aligned = true;
                }
                pos = next;
            }
            assert!(aligned, "hit {hit} must align to a grapheme boundary");
        }
    }

    // A selection spanning line breaks, LTR/RTL runs and a non-BMP emoji produces visual rects
    // on each covered line and preserves grapheme-aligned logical boundaries.
    let sel_start = "Hello ".len(); // start of Arabic run on line 0
    let sel_end = text.find("123").unwrap() + "123".len();
    let mut selected = TextEditorModel::with_text(text);
    selected.editor_mut().set_cursor_at_byte(sel_start, false);
    selected.editor_mut().set_cursor_at_byte(sel_end, true);
    assert_eq!(
        selected.editor().selected_text(),
        Some(&text[sel_start..sel_end])
    );
    let rects = selected.selection_visual_rects(line_height, advance);
    let touched_lines: Vec<i32> = rects
        .iter()
        .map(|rect| (rect.y / line_height).round() as i32)
        .collect();
    assert!(touched_lines.contains(&0), "selection should cover line 0");
    assert!(touched_lines.contains(&1), "selection should cover line 1");
    assert!(
        rects
            .iter()
            .all(|r| r.width >= 0.0 && (r.height - line_height).abs() < 1e-3)
    );

    for line in text.split('\n') {
        let spans = selection_visual_spans(line, 0, line.len(), advance);
        assert!(!spans.is_empty(), "full-line selection must emit spans");
        for (x0, x1) in spans {
            assert!(x0.is_finite() && x1.is_finite() && x0 <= x1);
        }
        let runs = layout_bidi_line(line, advance);
        assert!(!runs.is_empty());
        let max_x = runs
            .iter()
            .map(|run| run.visual_x_end)
            .fold(0.0_f32, f32::max);
        assert!(max_x.is_finite() && max_x > 0.0);
    }

    // Hit-testing after replacing a cross-line selection keeps stable grapheme boundaries.
    let mut edited = TextEditorModel::with_text(text);
    edited.editor_mut().set_cursor_at_byte(sel_start, false);
    edited.editor_mut().set_cursor_at_byte(sel_end, true);
    edited.editor_mut().insert("مرحبا 123");
    assert_eq!(edited.text(), "Hello مرحبا 123 📚\nשלום 45");
    let hit = edited.hit_test_visual(0.0, line_height + 4.0, line_height, advance);
    assert!(edited.text().is_char_boundary(hit));
}
