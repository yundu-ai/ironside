use super::*;

#[test]
fn cell_rect_geometry_and_intersection() {
    let a = CellRect::new(2, 3, 6, 4);
    assert_eq!(a.right(), 8);
    assert_eq!(a.bottom(), 7);
    assert!(a.contains(2, 3));
    assert!(a.contains(7, 6));
    assert!(!a.contains(1, 3));
    assert!(!a.contains(8, 3));
    assert!(!a.contains(2, 7));

    let b = CellRect::new(5, 5, 10, 10);
    assert_eq!(a.intersect(&b), Some(CellRect::new(5, 5, 3, 2)));

    let disjoint = CellRect::new(8, 3, 2, 2);
    assert_eq!(a.intersect(&disjoint), None);

    let empty = CellRect::new(3, 4, 0, 2);
    assert_eq!(a.intersect(&empty), None);
    assert!(!empty.contains(3, 4));
}

#[test]
fn buffer_creation_clear_resize_and_oob_safety() {
    let mut buf = CellBuffer::new(5, 2);
    assert_eq!(buf.width(), 5);
    assert_eq!(buf.height(), 2);
    assert_eq!(buf.bounds(), CellRect::new(0, 0, 5, 2));
    assert_eq!(buf.get(0, 0), Some(&Cell::blank()));
    assert_eq!(buf.get(5, 0), None);
    assert_eq!(buf.get(0, 2), None);

    buf.set_cell(5, 0, 'X', None, None);
    buf.set_cell(0, 2, 'Y', None, None);
    assert_eq!(buf.write_str(5, 0, "abc", None, None, None), 0);
    assert_eq!(buf.write_str(0, 2, "abc", None, None, None), 0);

    let fg = Some(Color::rgb(255, 255, 255));
    let bg = Some(Color::rgb(10, 20, 30));
    let advanced = buf.write_str(0, 0, "hello", fg, bg, None);
    assert_eq!(advanced, 5);
    assert_eq!(buf.write_str(1, 1, "ok", fg, None, None), 2);
    assert_eq!(buf.to_plain_text(), "hello\n ok  ");
    assert_eq!(
        buf.get(0, 0),
        Some(&Cell {
            ch: 'h',
            fg,
            bg,
            modifiers: TextModifiers::NONE,
            continuation: false,
            ..Cell::blank()
        })
    );

    buf.clear();
    assert_eq!(buf.to_plain_text(), "     \n     ");
    assert_eq!(buf.get(0, 0), Some(&Cell::blank()));

    buf.set_cell(0, 0, 'Z', fg, bg);
    buf.resize(3, 1);
    assert_eq!(buf.width(), 3);
    assert_eq!(buf.height(), 1);
    assert_eq!(buf.to_plain_text(), "   ");
    assert_eq!(buf.get(0, 0), Some(&Cell::blank()));

    buf.set_cell(0, 0, 'Q', fg, bg);
    buf.resize(4, 2);
    assert_eq!(buf.to_plain_text(), "    \n    ");

    let mut empty = CellBuffer::new(0, 0);
    empty.set_cell(0, 0, 'A', None, None);
    empty.fill_rect(CellRect::new(0, 0, 2, 2), Color::black(), None);
    assert_eq!(empty.write_str(0, 0, "abc", None, None, None), 0);
    assert_eq!(empty.to_plain_text(), "");
}

#[test]
fn write_str_preserves_existing_background_when_bg_is_none() {
    let mut buf = CellBuffer::new(6, 1);
    let panel_bg = Color::rgb(30, 40, 50);
    let text_fg = Color::rgb(240, 240, 240);

    buf.fill_rect(CellRect::new(0, 0, 6, 1), panel_bg, None);
    buf.write_str(1, 0, "Hi", Some(text_fg), None, None);

    assert_eq!(buf.to_plain_text(), " Hi   ");
    assert_eq!(buf.get(1, 0).unwrap().bg, Some(panel_bg));
    assert_eq!(buf.get(1, 0).unwrap().fg, Some(text_fg));
    assert_eq!(buf.get(2, 0).unwrap().bg, Some(panel_bg));
}

#[test]
fn cjk_wide_chars_occupy_two_columns_and_roundtrip_plain_text() {
    let mut buf = CellBuffer::new(10, 2);
    let fg = Some(Color::rgb(255, 255, 255));
    let bg = Some(Color::rgb(0, 64, 128));

    let advanced = buf.write_str(0, 0, "买牛奶", fg, bg, None);
    assert_eq!(advanced, 6);
    assert_eq!(buf.get(0, 0).unwrap().ch, '买');
    assert!(!buf.get(0, 0).unwrap().continuation);
    assert!(buf.get(1, 0).unwrap().continuation);
    assert_eq!(buf.get(1, 0).unwrap().bg, bg);
    assert_eq!(buf.get(2, 0).unwrap().ch, '牛');
    assert!(buf.get(3, 0).unwrap().continuation);
    assert_eq!(buf.get(4, 0).unwrap().ch, '奶');
    assert!(buf.get(5, 0).unwrap().continuation);
    assert_eq!(buf.get(6, 0).unwrap().ch, ' ');

    let mixed = buf.write_str(0, 1, "A中B文!", fg, None, None);
    assert_eq!(mixed, 7);
    assert_eq!(buf.get(0, 1).unwrap().ch, 'A');
    assert_eq!(buf.get(1, 1).unwrap().ch, '中');
    assert!(buf.get(2, 1).unwrap().continuation);
    assert_eq!(buf.get(3, 1).unwrap().ch, 'B');
    assert_eq!(buf.get(4, 1).unwrap().ch, '文');
    assert!(buf.get(5, 1).unwrap().continuation);
    assert_eq!(buf.get(6, 1).unwrap().ch, '!');

    assert_eq!(buf.to_plain_text(), "买牛奶    \nA中B文!   ");
}

#[test]
fn cjk_truncated_cleanly_at_buffer_and_clip_right_edges() {
    let mut buf = CellBuffer::new(5, 1);
    let advanced = buf.write_str(0, 0, "买牛奶!", None, None, None);
    assert_eq!(advanced, 4);
    assert_eq!(buf.to_plain_text(), "买牛 ");
    assert_eq!(buf.get(4, 0), Some(&Cell::blank()));

    let mut clipped = CellBuffer::new(8, 1);
    let panel_bg = Color::rgb(15, 25, 35);
    let stale_fg = Color::rgb(200, 10, 10);
    clipped.fill_rect(CellRect::new(0, 0, 8, 1), panel_bg, None);
    clipped.write_str(0, 0, "01234567", Some(stale_fg), None, None);
    let clip = CellRect::new(2, 0, 3, 1);
    let written = clipped.write_str(2, 0, "买牛奶", None, None, Some(clip));
    assert_eq!(written, 2);
    assert_eq!(clipped.get(2, 0).unwrap().ch, '买');
    assert!(clipped.get(3, 0).unwrap().continuation);
    assert_eq!(clipped.get(4, 0).unwrap().ch, ' ');
    assert_eq!(clipped.get(4, 0).unwrap().fg, None);
    assert_eq!(clipped.get(4, 0).unwrap().bg, Some(panel_bg));
    assert!(!clipped.get(4, 0).unwrap().continuation);
    assert_eq!(clipped.get(5, 0).unwrap().ch, '5');
    assert_eq!(clipped.get(5, 0).unwrap().fg, Some(stale_fg));
    assert_eq!(clipped.to_plain_text(), "01买 567");
}

#[test]
fn overwriting_either_half_of_wide_char_sanitizes_its_partner() {
    let mut buf = CellBuffer::new(6, 1);
    let bg = Color::rgb(12, 34, 56);
    buf.fill_rect(CellRect::new(0, 0, 6, 1), bg, None);
    buf.write_str(0, 0, "中文", None, None, None);

    buf.set_cell(1, 0, 'X', None, Some(bg));
    assert_eq!(buf.get(0, 0).unwrap().ch, ' ');
    assert!(!buf.get(0, 0).unwrap().continuation);
    assert_eq!(buf.get(0, 0).unwrap().bg, Some(bg));
    assert_eq!(buf.get(1, 0).unwrap().ch, 'X');
    assert_eq!(buf.to_plain_text(), " X文  ");

    buf.write_str(0, 0, "中文", None, None, None);
    buf.set_cell(2, 0, 'Y', None, Some(bg));
    assert_eq!(buf.get(2, 0).unwrap().ch, 'Y');
    assert_eq!(buf.get(3, 0).unwrap().ch, ' ');
    assert!(!buf.get(3, 0).unwrap().continuation);
    assert_eq!(buf.to_plain_text(), "中Y   ");

    buf.write_str(0, 0, "中文", None, None, None);
    buf.write_str(1, 0, "好", None, None, None);
    assert_eq!(buf.get(0, 0).unwrap().ch, ' ');
    assert_eq!(buf.get(1, 0).unwrap().ch, '好');
    assert!(buf.get(2, 0).unwrap().continuation);
    assert_eq!(buf.get(3, 0).unwrap().ch, ' ');
    assert!(!buf.get(3, 0).unwrap().continuation);
    assert_eq!(buf.to_plain_text(), " 好   ");
}

#[test]
fn wide_char_truncated_at_edge_sanitizes_previous_wide_char_half() {
    let mut buf = CellBuffer::new(4, 1);
    buf.write_str(2, 0, "好", None, None, None);
    assert_eq!(buf.to_plain_text(), "  好");

    let advanced = buf.write_str(3, 0, "中", None, None, None);
    assert_eq!(advanced, 0);
    assert_eq!(buf.to_plain_text(), "    ");
    assert!(!buf.get(2, 0).unwrap().continuation);
    assert!(!buf.get(3, 0).unwrap().continuation);
}

#[test]
fn fill_rect_cleans_orphaned_wide_char_halves_along_both_edges() {
    let mut buf = CellBuffer::new(6, 1);
    buf.write_str(0, 0, "买牛奶", None, None, None);
    assert_eq!(buf.to_plain_text(), "买牛奶");

    let fill_bg = Color::rgb(80, 80, 80);
    buf.fill_rect(CellRect::new(1, 0, 4, 1), fill_bg, None);

    assert_eq!(buf.to_plain_text(), "      ");
    for col in 0..6 {
        assert!(!buf.get(col, 0).unwrap().continuation);
    }
    assert_eq!(buf.get(0, 0).unwrap().bg, None);
    assert_eq!(buf.get(1, 0).unwrap().bg, Some(fill_bg));
    assert_eq!(buf.get(4, 0).unwrap().bg, Some(fill_bg));
    assert_eq!(buf.get(5, 0).unwrap().bg, None);

    let clip_bg = Color::rgb(10, 20, 30);
    buf.fill_rect(
        CellRect::new(0, 0, 6, 1),
        clip_bg,
        Some(CellRect::new(2, 0, 2, 1)),
    );
    assert_eq!(buf.get(1, 0).unwrap().bg, Some(fill_bg));
    assert_eq!(buf.get(2, 0).unwrap().bg, Some(clip_bg));
    assert_eq!(buf.get(3, 0).unwrap().bg, Some(clip_bg));
    assert_eq!(buf.get(4, 0).unwrap().bg, Some(fill_bg));
}

#[test]
fn set_cell_handles_wide_and_zero_width_chars_safely() {
    let mut buf = CellBuffer::new(3, 1);
    buf.set_cell(0, 0, '中', None, None);
    assert_eq!(buf.to_plain_text(), "中 ");
    assert!(buf.get(1, 0).unwrap().continuation);

    buf.set_cell(2, 0, '文', None, None);
    assert_eq!(buf.to_plain_text(), "中 ");
    assert!(!buf.get(2, 0).unwrap().continuation);

    buf.set_cell(0, 0, '\n', None, None);
    assert_eq!(buf.to_plain_text(), "中 ");
}

#[test]
fn write_str_skips_zero_width_and_handles_left_clip_wide_char() {
    let mut buf = CellBuffer::new(6, 1);
    let adv = buf.write_str(0, 0, "a\0\u{0301}b", None, None, None);
    assert_eq!(adv, 2);
    assert_eq!(buf.to_plain_text(), "a\u{0301}b    ");

    buf.clear();
    buf.write_str(0, 0, "012345", None, None, None);
    let clip = CellRect::new(1, 0, 4, 1);
    let written = buf.write_str(0, 0, "买牛奶", None, None, Some(clip));
    assert_eq!(written, 4);
    assert_eq!(buf.get(0, 0).unwrap().ch, '0');
    assert_eq!(buf.get(1, 0).unwrap().ch, ' ');
    assert_eq!(buf.get(2, 0).unwrap().ch, '牛');
    assert!(buf.get(3, 0).unwrap().continuation);
    assert_eq!(buf.get(4, 0).unwrap().ch, ' ');
    assert_eq!(buf.get(5, 0).unwrap().ch, '5');
    assert_eq!(buf.to_plain_text(), "0 牛 5");
}

#[test]
fn translucent_fill_rect_blends_over_existing_cells_and_preserves_glyphs() {
    let mut buf = CellBuffer::new(4, 1);
    buf.fill_rect(CellRect::new(0, 0, 4, 1), Color::rgb(100, 100, 100), None);
    buf.write_str_styled(
        0,
        0,
        "Hi",
        Some(Color::rgb(200, 200, 200)),
        None,
        TextModifiers::BOLD,
        None,
    );

    // 50% black scrim darkens background & foreground while keeping glyphs intact.
    buf.fill_rect(CellRect::new(0, 0, 4, 1), Color::rgba(0, 0, 0, 128), None);
    let cell = buf.get(0, 0).unwrap();
    assert_eq!(cell.ch, 'H');
    assert_eq!(cell.modifiers, TextModifiers::BOLD);
    assert!(cell.bg.unwrap().r < 60 && cell.bg.unwrap().r > 40);
    assert!(cell.fg.unwrap().r < 110 && cell.fg.unwrap().r > 90);
}

#[test]
fn combining_marks_variation_selectors_and_zwj_emoji_are_preserved_in_cells() {
    let mut buf = CellBuffer::new(10, 1);
    buf.write_str(0, 0, "e\u{0301}👍🏽", None, None, None);
    let plain = buf.to_plain_text();
    assert!(
        plain.starts_with("e\u{0301}👍🏽"),
        "expected preserved grapheme clusters, got {plain:?}"
    );
}

#[test]
fn cell_diff_emits_only_changed_cells_and_handles_wide_char_transitions() {
    let mut a = CellBuffer::new(6, 2);
    a.write_str(0, 0, "买牛奶", Some(Color::white()), None, None);
    a.write_str(0, 1, "abcdef", Some(Color::white()), None, None);

    let mut b = a.clone();
    assert!(b.diff(&a).is_empty());

    // Replace middle wide char '牛' (cols 2..4) with two narrow chars "XY".
    b.write_str(2, 0, "XY", Some(Color::white()), None, None);
    let patches = b.diff(&a);
    assert_eq!(patches.len(), 2);
    assert_eq!(
        (patches[0].col, patches[0].row, patches[0].cell.ch),
        (2, 0, 'X')
    );
    assert_eq!(
        (patches[1].col, patches[1].row, patches[1].cell.ch),
        (3, 0, 'Y')
    );

    // Replace narrow "bc" on row 1 with wide '中'.
    let mut c = b.clone();
    c.write_str(1, 1, "中", Some(Color::white()), None, None);
    let patches_c = c.diff(&b);
    assert_eq!(patches_c.len(), 1);
    assert_eq!(
        (patches_c[0].col, patches_c[0].row, patches_c[0].cell.ch),
        (1, 1, '中')
    );
}

#[test]
fn unified_grapheme_clusters_handle_flags_vs16_vs15_skin_tone_and_zwj() {
    let samples: Vec<(&str, usize)> = graphemes("🇺🇸🇨🇳❤️❤\u{FE0E}👍🏽👨‍👩‍👧‍👦👩🏽‍💻🏳️‍🌈a\u{200D}b")
        .map(|g| (g.text, g.width))
        .collect();
    assert_eq!(
        samples,
        vec![
            ("🇺🇸", 2),
            ("🇨🇳", 2),
            ("❤️", 2),
            ("❤\u{FE0E}", 1),
            ("👍🏽", 2),
            ("👨‍👩‍👧‍👦", 2),
            ("👩🏽‍💻", 2),
            ("🏳️‍🌈", 2),
            ("a\u{200D}", 1),
            ("b", 1),
        ]
    );
    assert_eq!(display_width("🇺🇸🇨🇳"), 4);
    assert_eq!(display_width("❤️"), 2);
    assert_eq!(display_width("❤\u{FE0E}"), 1);
    assert_eq!(display_width("⚡\u{FE0E}"), 1);
    assert_eq!(display_width("1\u{FE0F}\u{20E3}"), 2);

    let mut buf = CellBuffer::new(12, 1);
    let adv = buf.write_str(0, 0, "🇺🇸❤️👨‍👩‍👧‍👦X", None, None, None);
    assert_eq!(adv, 7);
    assert_eq!(buf.get(0, 0).unwrap().display_width(), 2);
    assert!(buf.get(1, 0).unwrap().continuation);
    assert_eq!(buf.get(2, 0).unwrap().display_width(), 2);
    assert!(buf.get(3, 0).unwrap().continuation);
    assert_eq!(buf.get(4, 0).unwrap().display_width(), 2);
    assert!(buf.get(5, 0).unwrap().continuation);
    assert_eq!(buf.get(6, 0).unwrap().ch, 'X');
    assert_eq!(buf.to_plain_text(), "🇺🇸❤️👨‍👩‍👧‍👦X     ");
}

#[test]
fn copy_from_reuses_buffer_storage_and_syncs_dimensions() {
    let mut src = CellBuffer::new(6, 2);
    src.write_str(0, 0, "🇺🇸OK", Some(Color::white()), None, None);
    let mut dst = CellBuffer::new(6, 2);
    let ptr_before = dst.cells.as_ptr();
    let cap_before = dst.cells.capacity();

    dst.copy_from(&src);
    assert_eq!(dst, src);
    assert_eq!(dst.cells.as_ptr(), ptr_before);
    assert_eq!(dst.cells.capacity(), cap_before);

    let small = CellBuffer::new(2, 1);
    dst.copy_from(&small);
    assert_eq!(dst.width(), 2);
    assert_eq!(dst.height(), 1);
    assert_eq!(dst.cells.capacity(), cap_before);
}

#[test]
fn terminal_layout_engine_handles_cjk_zwj_flags_bidi_wrap_and_vertical_visual_x() {
    use ironside_core::geometry::{Point, Size};
    use ironside_core::text::{ParagraphSpec, TextLayoutAffinity, TextLayoutEngine, WrapMode};

    use crate::{TerminalTextMeasurer, measurer::TerminalTextLayoutEngine};

    let engine = TerminalTextLayoutEngine::new();
    // "A买👨‍👩‍👧‍👦🇺🇸B": A(0..1), 买(1..3), family(3..5), flag(5..7), B(7..8)
    let text = "A买👨‍👩‍👧‍👦🇺🇸B";
    let layout = engine.layout_paragraph(&ParagraphSpec::plain(text, 1.0));
    assert_eq!(layout.size(), Size::new(8.0, 1.0));

    let emoji_start = text.find("👨‍👩‍👧‍👦").unwrap();
    let emoji_end = emoji_start + "👨‍👩‍👧‍👦".len();
    assert_eq!(
        layout
            .caret_rect(emoji_start, TextLayoutAffinity::Downstream)
            .rect
            .x,
        3.0
    );
    assert_eq!(
        layout
            .caret_rect(emoji_end, TextLayoutAffinity::Downstream)
            .rect
            .x,
        5.0
    );
    assert_eq!(
        layout.hit_test_point(Point::new(3.3, 0.5)).byte_offset,
        emoji_start
    );
    assert_eq!(
        layout.hit_test_point(Point::new(4.7, 0.5)).byte_offset,
        emoji_end
    );

    // Constrained column wrapping preserves grapheme integrity and soft-wrap affinity.
    let wrapped = engine.layout_paragraph(
        &ParagraphSpec::plain("买牛奶", 1.0)
            .max_width(Some(5.0))
            .wrap(WrapMode::WordOrGlyph),
    );
    assert_eq!(wrapped.lines().len(), 2);
    assert_eq!(wrapped.size(), Size::new(4.0, 2.0));
    let split = wrapped.lines()[1].byte_start;
    assert_eq!(
        wrapped
            .caret_rect(split, TextLayoutAffinity::Upstream)
            .line_index,
        0
    );
    assert_eq!(
        wrapped
            .caret_rect(split, TextLayoutAffinity::Downstream)
            .line_index,
        1
    );

    // Vertical arrow across wide CJK line ("买牛奶" = 6 cols) down to narrow ("abcdef" = 6 cols).
    let multi = engine.layout_paragraph(&ParagraphSpec::plain("买牛奶\nabcdef", 1.0));
    let after_two_cjk = "买牛".len(); // visual col 4.0
    let c0 = multi.caret_rect(after_two_cjk, TextLayoutAffinity::Downstream);
    assert_eq!(c0.rect.x, 4.0);
    let moved = multi.move_vertically(after_two_cjk, c0.rect.x, 1);
    assert_eq!(moved, "买牛奶\n".len() + 4);

    // BiDi multi-segment selection through TerminalTextMeasurer's TextLayoutEngine impl.
    let bidi = "Hello مرحبا 123";
    let bidi_layout = TerminalTextMeasurer.layout_paragraph(&ParagraphSpec::plain(bidi, 1.0));
    let ar = bidi.find("مرحبا").unwrap();
    let rects = bidi_layout.selection_rects(2..(ar + "مرح".len()));
    assert!(rects.len() >= 2);
}
