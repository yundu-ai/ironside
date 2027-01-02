use std::sync::Arc;

use ironside_core::geometry::Point;
use ironside_core::text::{
    ParagraphSpec, RichSpanSpec, TextDirection, TextLayoutAffinity, TextLayoutEngine,
};

use super::CosmicTextLayoutEngine;
use crate::SharedFontRegistry;

#[test]
fn proportional_font_distinguishes_narrow_i_from_wide_w_with_subpixel_hit_accuracy() {
    let engine = CosmicTextLayoutEngine::new();
    if engine.font_face_count() == 0 {
        return;
    }

    let narrow = engine.layout_paragraph(&ParagraphSpec::plain("iiiiii", 16.0));
    let wide = engine.layout_paragraph(&ParagraphSpec::plain("WWWWWW", 16.0));
    assert!(
        wide.size().width > narrow.size().width * 1.8,
        "proportional sans-serif 'WWWWWW' ({}) must be much wider than 'iiiiii' ({})",
        wide.size().width,
        narrow.size().width
    );

    // Every cluster edge in both strings round-trips through hit_test_point within <= 1.0 logical px.
    for layout in [&narrow, &wide] {
        let line = &layout.lines()[0];
        let mid_y = 0.5 * (line.top + line.bottom);
        for run in &line.runs {
            for c in &run.clusters {
                let left_hit =
                    layout.hit_test_point(Point::new(c.x_start + c.width() * 0.2, mid_y));
                assert_eq!(left_hit.byte_offset, c.byte_start);
                assert!(
                    (left_hit.visual_x - c.x_start).abs() <= 1.0,
                    "left hit visual_x {} diverged from glyph x_start {}",
                    left_hit.visual_x,
                    c.x_start
                );
                let right_hit = layout.hit_test_point(Point::new(c.x_end - c.width() * 0.2, mid_y));
                assert_eq!(right_hit.byte_offset, c.byte_end);
                assert!((right_hit.visual_x - c.x_end).abs() <= 1.0);
            }
        }
    }
}

#[test]
fn mixed_cjk_latin_and_compound_zwj_emoji_hit_test_is_glyph_accurate() {
    let engine = CosmicTextLayoutEngine::new();
    if engine.font_face_count() == 0 {
        return;
    }

    let text = "Hello世界👨‍👩‍👧‍👦Rust";
    let layout = engine.layout_paragraph(&ParagraphSpec::plain(text, 16.0));
    let line = &layout.lines()[0];
    let mid_y = 0.5 * (line.top + line.bottom);

    let emoji_start = text.find("👨‍👩‍👧‍👦").unwrap();
    let emoji_end = emoji_start + "👨‍👩‍👧‍👦".len();
    let clusters: Vec<_> = line.runs.iter().flat_map(|r| r.clusters.iter()).collect();
    let emoji_cluster = clusters
        .iter()
        .find(|c| c.byte_start == emoji_start)
        .expect("compound ZWJ emoji must produce an atomic cluster");
    assert_eq!(emoji_cluster.byte_end, emoji_end);

    let hit_left = layout.hit_test_point(Point::new(
        emoji_cluster.x_start + emoji_cluster.width() * 0.2,
        mid_y,
    ));
    assert_eq!(hit_left.byte_offset, emoji_start);
    assert!((hit_left.visual_x - emoji_cluster.x_start).abs() <= 1.0);

    let hit_right = layout.hit_test_point(Point::new(
        emoji_cluster.x_end - emoji_cluster.width() * 0.2,
        mid_y,
    ));
    assert_eq!(hit_right.byte_offset, emoji_end);
    assert!((hit_right.visual_x - emoji_cluster.x_end).abs() <= 1.0);
}

#[test]
fn bidi_uax9_shaping_exposes_rtl_runs_and_multi_segment_selection_rects() {
    let engine = CosmicTextLayoutEngine::new();
    if engine.font_face_count() == 0 {
        return;
    }

    let text = "Hello مرحبا 123";
    let layout = engine.layout_paragraph(&ParagraphSpec::plain(text, 16.0));
    let line = &layout.lines()[0];
    assert!(
        line.runs.iter().any(|r| r.direction == TextDirection::Rtl),
        "expected RTL run for Arabic segment, got runs: {:?}",
        line.runs
    );
    assert!(line.runs.iter().any(|r| r.direction == TextDirection::Ltr));

    let arabic_start = text.find("مرحبا").unwrap();
    let mid_arabic = arabic_start + "مرح".len();
    let rects = layout.selection_rects(2..mid_arabic);
    assert!(
        rects.len() >= 2,
        "partial LTR+RTL selection must return multiple visual rects, got {rects:?}"
    );
}

#[test]
fn rich_spans_align_on_shared_baseline_and_vertical_arrow_preserves_visual_x() {
    let engine = CosmicTextLayoutEngine::new();
    if engine.font_face_count() == 0 {
        return;
    }

    // Multi-style rich paragraph with mixed font sizes on the same line.
    let rich_spec = ParagraphSpec {
        spans: vec![
            RichSpanSpec::plain("normal ").font_size(12.0),
            RichSpanSpec::plain("HUGE").font_size(28.0).bold(),
            RichSpanSpec::plain(" code").font_size(14.0).monospace(),
        ],
        font_size: 14.0,
        ..ParagraphSpec::default()
    };
    let rich = engine.layout_paragraph(&rich_spec);
    assert_eq!(rich.lines().len(), 1);
    let runs = &rich.lines()[0].runs;
    assert!(runs.len() >= 3);
    let b0 = runs[0].baseline_y;
    for r in &runs[1..] {
        assert!((r.baseline_y - b0).abs() <= 0.5);
    }

    // Vertical move from wide "WWWWWW" down to narrow "iiiiii" preserves visual X column.
    let two_lines = engine.layout_paragraph(&ParagraphSpec::plain("WWWWWW\niiiiii", 16.0));
    assert_eq!(two_lines.lines().len(), 2);
    // Caret after 2nd 'W' (byte 2) has a wide visual X.
    let caret_w2 = two_lines.caret_rect(2, TextLayoutAffinity::Downstream);
    let moved = two_lines.move_vertically(2, caret_w2.rect.x, 1);
    let line1_start = "WWWWWW\n".len();
    let col_on_narrow = moved - line1_start;
    assert!(
        col_on_narrow >= 4,
        "moving vertically from after 2nd 'W' (x={}) onto 'iiiiii' must land past col 3, landed at col {col_on_narrow}",
        caret_w2.rect.x
    );
}

#[test]
fn lru_paragraph_cache_hits_and_evicts_bounded_entries() {
    let engine = CosmicTextLayoutEngine::with_registry_and_capacity(SharedFontRegistry::new(), 2);
    if engine.font_face_count() == 0 {
        return;
    }

    let s1 = ParagraphSpec::plain("alpha", 14.0);
    let s2 = ParagraphSpec::plain("beta", 14.0);
    let s3 = ParagraphSpec::plain("gamma", 14.0);

    let p1 = engine.layout_paragraph(&s1);
    let p1_again = engine.layout_paragraph(&s1);
    assert!(Arc::ptr_eq(&p1, &p1_again));
    assert_eq!(engine.cache_stats(), (1, 1));

    let _ = engine.layout_paragraph(&s2);
    // Touch s1 so s2 becomes least recently used.
    let _ = engine.layout_paragraph(&s1);
    let _ = engine.layout_paragraph(&s3);
    assert_eq!(engine.cache_len(), 2);
    // s1 must still be cached while s2 was evicted.
    let p1_third = engine.layout_paragraph(&s1);
    assert!(Arc::ptr_eq(&p1, &p1_third));
}
