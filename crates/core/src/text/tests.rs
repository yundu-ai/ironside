use super::*;

#[test]
fn test_text_editor_insert() {
    let mut editor = TextEditor::new();
    editor.insert("Hello");
    assert_eq!(editor.text, "Hello");
    assert_eq!(editor.cursor_position, 5);
}

#[test]
fn test_text_editor_delete() {
    let mut editor = TextEditor::new();
    editor.insert("Hello");
    editor.delete();
    assert_eq!(editor.text, "Hell");
}

#[test]
fn test_grapheme_cluster_navigation_and_deletion() {
    // Family emoji joined with ZWJ + combining accent.
    let mut editor = TextEditor::with_text("e\u{0301}👨‍👩‍👧‍👦x");
    editor.move_left(false); // before 'x'
    editor.delete_backward(); // deletes entire ZWJ family cluster in one step
    assert_eq!(editor.text, "e\u{0301}x");
    editor.delete_backward(); // deletes 'e' + combining acute together
    assert_eq!(editor.text, "x");
}

#[test]
fn test_cjk_word_navigation_and_double_click_selection() {
    let mut editor = TextEditor::with_text("hello 世界 world");
    editor.select_word_at_byte(1);
    assert_eq!(editor.selected_text(), Some("hello"));

    editor.set_cursor_at_byte(editor.text.len(), false);
    editor.move_word_left(false);
    assert_eq!(&editor.text[editor.cursor_position..], "world");
    editor.move_word_left(false);
    assert_eq!(&editor.text[editor.cursor_position..], "界 world");
}

#[test]
fn test_undo_coalescing_and_bounded_stack() {
    let mut editor = TextEditor::new();
    for ch in ['a', 'b', 'c'] {
        editor.insert(&ch.to_string());
    }
    // Contiguous typing coalesces into one undo step.
    assert_eq!(editor.undo_len(), 1);
    assert!(editor.undo());
    assert_eq!(editor.text, "");

    // Bounded undo cap never grows without limit.
    for i in 0..400 {
        editor.insert(&format!("{i} "));
    }
    assert!(editor.undo_len() <= 256);
}

#[test]
fn model_grapheme_safety_for_zwj_emoji_flags_and_combining_marks() {
    let mut model = TextEditorModel::with_text("A👨‍👩‍👧‍👦🇨🇳👍🏽e\u{0301}Z");
    model.delete_backward_at_ms(100); // deletes 'Z'
    assert_eq!(model.text(), "A👨‍👩‍👧‍👦🇨🇳👍🏽e\u{0301}");
    model.delete_backward_at_ms(700); // deletes e + combining acute as one grapheme
    assert_eq!(model.text(), "A👨‍👩‍👧‍👦🇨🇳👍🏽");
    model.delete_backward_at_ms(1300); // deletes 👍🏽 as one grapheme
    assert_eq!(model.text(), "A👨‍👩‍👧‍👦🇨🇳");
    model.delete_backward_at_ms(1900); // deletes 🇨🇳 flag pair as one grapheme
    assert_eq!(model.text(), "A👨‍👩‍👧‍👦");
    model.delete_backward_at_ms(2500); // deletes ZWJ family as one grapheme
    assert_eq!(model.text(), "A");
}

#[test]
fn model_ime_preedit_isolation_and_time_window_undo() {
    let mut model = TextEditorModel::new();
    model.insert_at_ms("a", 0);
    model.insert_at_ms("b", 100);
    model.insert_at_ms("c", 200);
    // Within 500ms coalescing window -> single undo removes "abc".
    model.set_preedit("ni", Some((2, 2)));
    assert_eq!(model.text(), "abc");
    assert_eq!(model.display_text_with_preedit(), "abcni");
    model.cancel_preedit();
    assert_eq!(model.text(), "abc");

    // Commit Chinese candidate as an atomic undoable step.
    model.set_preedit("nihao", Some((5, 5)));
    model.commit_preedit(Some("你好"), 900);
    assert_eq!(model.text(), "abc你好");
    assert!(model.preedit().is_none());

    assert!(model.undo());
    assert_eq!(model.text(), "abc");
    assert!(model.undo());
    assert_eq!(model.text(), "");
    assert!(model.redo());
    assert_eq!(model.text(), "abc");
    assert!(model.redo());
    assert_eq!(model.text(), "abc你好");
}

#[test]
fn model_bidi_visual_mapping_selection_and_hit_test() {
    let line = "Hi مرحبا 世界";
    let runs = super::layout_bidi_line(line, 10.0);
    assert!(
        runs.iter()
            .any(|r| r.direction == super::TextDirection::Rtl)
    );
    assert!(
        runs.iter()
            .any(|r| r.direction == super::TextDirection::Ltr)
    );

    let mut model = TextEditorModel::with_text(line);
    model.editor_mut().set_cursor_at_byte(0, false);
    model.editor_mut().set_cursor_at_byte(line.len(), true);
    let rects = model.selection_visual_rects(20.0, 10.0);
    assert!(rects.len() >= 2);
    for rect in &rects {
        assert!(rect.width > 0.0 && rect.height == 20.0);
    }

    let hit = model.hit_test_visual(5.0, 4.0, 20.0, 10.0);
    assert!(line.is_char_boundary(hit));
    let caret = model.caret_visual_rect(20.0, 10.0);
    assert_eq!(caret.height, 20.0);
}

#[test]
fn model_edit_lease_arbitration_and_large_document_edit() {
    let mut model = TextEditorModel::with_text("hello ".repeat(3000));
    assert!(model.text().len() >= 18_000);

    // Conflicting lease rejected without mutating text.
    let err = model
        .apply_leased_replace("agent-2", Some("human-1"), 0, 5, "world", 100)
        .unwrap_err();
    assert_eq!(err.active_holder, "human-1");
    assert!(model.text().starts_with("hello "));

    // Matching lease holder succeeds and is undoable.
    model
        .apply_leased_replace("human-1", Some("human-1"), 0, 5, "world", 200)
        .unwrap();
    assert!(model.text().starts_with("world "));
    assert!(model.undo());
    assert!(model.text().starts_with("hello "));
}

#[test]
fn replace_utf16_range_replaces_middle_cjk_while_caret_at_end_and_handles_surrogates() {
    let mut ed = TextEditor::with_text("甲乙丙");
    assert_eq!(ed.cursor_position, "甲乙丙".len());
    ed.replace_utf16_range(1, 2, "中");
    assert_eq!(ed.text, "甲中丙");
    assert_eq!(ed.cursor_position, "甲中".len());
    assert!(!ed.has_selection());
    assert!(ed.undo());
    assert_eq!(ed.text, "甲乙丙");

    // Surrogate-pair emoji (😀 = 2 UTF-16 code units, 4 UTF-8 bytes).
    let mut emoji_ed = TextEditor::with_text("A😀B");
    assert_eq!(utf16_offset_to_byte_offset(&emoji_ed.text, 1), 1);
    assert_eq!(utf16_offset_to_byte_offset(&emoji_ed.text, 3), 5);
    assert_eq!(byte_offset_to_utf16_offset(&emoji_ed.text, 5), 3);
    emoji_ed.replace_utf16_range(1, 3, "中");
    assert_eq!(emoji_ed.text, "A中B");
}
