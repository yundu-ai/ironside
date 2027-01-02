use std::sync::Arc;

use crate::geometry::Point;

use super::super::bidi::TextDirection;
use super::{
    FallbackTextLayoutEngine, FixedCellTextLayoutEngine, ParagraphSpec, RichSpanSpec,
    TextLayoutAffinity, TextLayoutEngine, WrapMode, active_text_layout_engine,
    with_scoped_text_layout_engine,
};

#[test]
fn empty_and_trailing_newline_lines_have_valid_caret_geometry() {
    let engine = FallbackTextLayoutEngine::new();
    let empty = engine.layout_paragraph(&ParagraphSpec::plain("", 14.0));
    assert_eq!(empty.lines().len(), 1);
    let hit = empty.hit_test_point(Point::new(10.0, 5.0));
    assert_eq!(hit.byte_offset, 0);
    let caret = empty.caret_rect(0, TextLayoutAffinity::Downstream);
    assert_eq!(caret.line_index, 0);
    assert_eq!(caret.rect.x, 0.0);

    let trailing = engine.layout_paragraph(&ParagraphSpec::plain("ab\n", 14.0));
    assert_eq!(trailing.lines().len(), 2);
    let caret_line1 = trailing.caret_rect(3, TextLayoutAffinity::Downstream);
    assert_eq!(caret_line1.line_index, 1);
    assert!(caret_line1.rect.y > 0.0);
    assert_eq!(caret_line1.rect.x, 0.0);
}

#[test]
fn mixed_cjk_latin_and_zwj_emoji_hit_test_snaps_to_grapheme_boundaries() {
    let engine = FallbackTextLayoutEngine::new();
    let text = "Hello世界👨‍👩‍👧‍👦Rust";
    let layout = engine.layout_paragraph(&ParagraphSpec::plain(text, 14.0));
    let line = &layout.lines()[0];
    let clusters: Vec<_> = line.runs.iter().flat_map(|r| r.clusters.iter()).collect();

    // Find the compound ZWJ family emoji cluster and verify it is a single atomic cluster.
    let emoji_start = text.find("👨‍👩‍👧‍👦").unwrap();
    let emoji_end = emoji_start + "👨‍👩‍👧‍👦".len();
    let emoji_cluster = clusters
        .iter()
        .find(|c| c.byte_start == emoji_start)
        .expect("compound ZWJ emoji cluster");
    assert_eq!(emoji_cluster.byte_end, emoji_end);

    // Click slightly left of center -> snaps to emoji_start; slightly right -> emoji_end.
    let left_hit = layout.hit_test_point(Point::new(emoji_cluster.x_start + 1.0, 5.0));
    assert_eq!(left_hit.byte_offset, emoji_start);
    let right_hit = layout.hit_test_point(Point::new(emoji_cluster.x_end - 1.0, 5.0));
    assert_eq!(right_hit.byte_offset, emoji_end);

    // Every cluster midpoint round-trips within <= 1.0 logical px.
    for c in clusters {
        let caret_start = layout.caret_rect(c.byte_start, TextLayoutAffinity::Downstream);
        assert!((caret_start.rect.x - c.x_start).abs() <= 1e-3);
        let hit_left = layout.hit_test_point(Point::new(c.x_start + c.width() * 0.25, 5.0));
        assert_eq!(hit_left.byte_offset, c.byte_start);
        assert!((hit_left.visual_x - c.x_start).abs() <= 1.0);
    }
}

#[test]
fn bidi_paragraph_produces_multi_segment_selection_rects_and_accurate_rtl_hits() {
    let engine = FallbackTextLayoutEngine::new();
    let text = "Hello مرحبا 123";
    let layout = engine.layout_paragraph(&ParagraphSpec::plain(text, 16.0));
    let line = &layout.lines()[0];

    let rtl_run = line
        .runs
        .iter()
        .find(|r| r.direction == TextDirection::Rtl)
        .expect("RTL run for Arabic word");
    assert!(!rtl_run.clusters.is_empty());

    // Selecting from middle of "Hello" into middle of Arabic word produces 2 disjoint visual rects.
    let arabic_start = text.find("مرحبا").unwrap();
    let mid_arabic = arabic_start + "مرح".len();
    let rects = layout.selection_rects(3..mid_arabic);
    assert!(
        rects.len() >= 2,
        "BiDi partial selection must split across LTR and RTL runs, got {rects:?}"
    );
    for r in &rects {
        assert!(r.rect.width > 0.0 && r.rect.height > 0.0);
    }

    // Visual right edge of first Arabic cluster maps to its logical start (RTL).
    let rightmost_rtl = rtl_run.clusters.last().unwrap();
    let hit = layout.hit_test_point(Point::new(rightmost_rtl.x_end - 0.5, 6.0));
    assert_eq!(hit.byte_offset, rightmost_rtl.byte_start);
}

#[test]
fn rich_spans_share_line_baseline_and_preserve_visual_x_across_vertical_moves() {
    let engine = FallbackTextLayoutEngine::new();
    let spec = ParagraphSpec {
        spans: vec![
            RichSpanSpec::plain("small ").font_size(12.0),
            RichSpanSpec::plain("LARGE\n").font_size(28.0),
            RichSpanSpec::plain("world12345").font_size(12.0),
        ],
        font_size: 14.0,
        ..ParagraphSpec::default()
    };
    let layout = engine.layout_paragraph(&spec);
    assert_eq!(layout.lines().len(), 2);
    let line0 = &layout.lines()[0];
    assert_eq!(line0.runs.len(), 2);
    assert!((line0.runs[0].baseline_y - line0.runs[1].baseline_y).abs() < 1e-3);
    assert!(line0.height() > layout.lines()[1].height());

    // Move vertically from end of "LARGE" (wide x on line 0) down to line 1 using visual X.
    let text = layout.text();
    let large_end = text.find('\n').unwrap();
    let caret0 = layout.caret_rect(large_end, TextLayoutAffinity::Upstream);
    let moved = layout.move_vertically(large_end, caret0.rect.x, 1);
    let caret1 = layout.caret_rect(moved, TextLayoutAffinity::Downstream);
    assert_eq!(caret1.line_index, 1);
    assert!(
        caret1.rect.x > 40.0,
        "vertical move must preserve visual X across different font sizes, got x={}",
        caret1.rect.x
    );
}

#[test]
fn soft_wrap_affinity_distinguishes_previous_line_end_and_next_line_start() {
    let engine = FixedCellTextLayoutEngine::new(10.0, Some(20.0));
    let spec = ParagraphSpec::plain("hello world", 14.0)
        .max_width(Some(60.0))
        .wrap(WrapMode::Word);
    let layout = engine.layout_paragraph(&spec);
    assert_eq!(layout.lines().len(), 2);
    let boundary = layout.lines()[1].byte_start;
    let up = layout.caret_rect(boundary, TextLayoutAffinity::Upstream);
    let down = layout.caret_rect(boundary, TextLayoutAffinity::Downstream);
    assert_eq!(up.line_index, 0);
    assert_eq!(down.line_index, 1);
    assert_eq!(down.rect.x, 0.0);
}

#[test]
fn scoped_text_layout_engine_overrides_active_engine_only_inside_scope() {
    let custom: Arc<dyn TextLayoutEngine> = Arc::new(FixedCellTextLayoutEngine::new(12.0, None));
    let custom_fp = custom.metrics_fingerprint();
    let before_fp = active_text_layout_engine().metrics_fingerprint();
    with_scoped_text_layout_engine(custom, || {
        assert_eq!(active_text_layout_engine().metrics_fingerprint(), custom_fp);
    });
    assert_eq!(active_text_layout_engine().metrics_fingerprint(), before_fp);
}
