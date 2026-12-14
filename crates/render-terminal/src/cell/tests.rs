use super::*;

// ========================================================================
// Slice 1: 创建、clear、resize、越界安全、ASCII 写入与纯文本导出
// ========================================================================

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

    // Out-of-bounds writes must be silently ignored.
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
            continuation: false,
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

    // Growing resize also yields a clean blank grid, and zero-sized buffers never panic.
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

// ========================================================================
// Slice 2: 中文宽字符对齐、边界截断与覆写半格清理
// ========================================================================

#[test]
fn cjk_wide_chars_occupy_two_columns_and_roundtrip_plain_text() {
    let mut buf = CellBuffer::new(10, 2);
    let fg = Some(Color::rgb(255, 255, 255));
    let bg = Some(Color::rgb(0, 64, 128));

    // Row 0: "买牛奶" (3 * 2 = 6 cols)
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

    // Row 1: mixed ASCII + CJK ("A中B文!" = 1 + 2 + 1 + 2 + 1 = 7 cols)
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
    // Buffer width = 5: "买牛" fits (4 cols), "奶" needs cols 4..6 -> truncated cleanly.
    let mut buf = CellBuffer::new(5, 1);
    let advanced = buf.write_str(0, 0, "买牛奶!", None, None, None);
    assert_eq!(advanced, 4);
    assert_eq!(buf.to_plain_text(), "买牛 ");
    assert_eq!(buf.get(4, 0), Some(&Cell::blank()));

    // Clip right edge = col 5 (cols 2..5, width 3): "买" fits at 2..4, "牛" truncated at col 4.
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
    // Col 4 must be cleared to space (no stale '4' or stale fg) while keeping panel_bg;
    // col 5 outside clip must remain completely untouched.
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
    // Overwriting continuation cell clears the leading half.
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

    // Overwriting leading half clears the continuation cell.
    buf.write_str(0, 0, "中文", None, None, None);
    buf.set_cell(2, 0, 'Y', None, Some(bg));
    assert_eq!(buf.get(2, 0).unwrap().ch, 'Y');
    assert_eq!(buf.get(3, 0).unwrap().ch, ' ');
    assert!(!buf.get(3, 0).unwrap().continuation);
    assert_eq!(buf.to_plain_text(), "中Y   ");

    // Overwriting with another wide char straddling both existing wide chars cleans both ends.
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

    // Attempting to write a wide char at col 3 (the continuation of '好') cannot fit,
    // and must cleanly sanitize the pre-existing wide char at cols 2..4.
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

    // Fill cols 1..5: cuts across '买' (0..2) on the left and '奶' (4..6) on the right.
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

    // Clipped fill_rect only paints within the intersection of rect and clip.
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

    // Wide char at last column does not fit and is ignored without leaving half-glyphs.
    buf.set_cell(2, 0, '文', None, None);
    assert_eq!(buf.to_plain_text(), "中 ");
    assert!(!buf.get(2, 0).unwrap().continuation);

    // Zero-width control char is ignored.
    buf.set_cell(0, 0, '\n', None, None);
    assert_eq!(buf.to_plain_text(), "中 ");
}

#[test]
fn write_str_skips_zero_width_and_handles_left_clip_wide_char() {
    let mut buf = CellBuffer::new(6, 1);
    // Zero-width control & combining chars are skipped safely.
    let adv = buf.write_str(0, 0, "a\0\u{0301}b", None, None, None);
    assert_eq!(adv, 2);
    assert_eq!(buf.to_plain_text(), "ab    ");

    // Wide char straddling left clip boundary (col 0..2 vs clip 1..5) leaves blank space
    // inside clip instead of stale '1' or half-glyph, without touching col 0 or col 5.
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
