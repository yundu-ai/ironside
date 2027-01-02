//! Real `cosmic-text` glyph-level layout accuracy integration tests (ADR-0036).
//!
//! Verifies <= 1.0 logical px hit-testing, caret placement, BiDi multi-segment selection,
//! mixed CJK/Latin/ZWJ Emoji clustering, and visual-X vertical movement using the live OS
//! proportional font stack via [`CosmicTextLayoutEngine`].

use std::sync::Arc;

use ironside_core::geometry::Point;
use ironside_core::text::{
    GlyphClusterBox, ParagraphLayout, ParagraphSpec, RichSpanSpec, TextDirection,
    TextLayoutAffinity, TextLayoutEngine, with_scoped_text_layout_engine,
};
use ironside_engine::layout::{TextLayoutMeasurer, TextMeasurer, shape_paragraph};
use ironside_render_gpu::CosmicTextLayoutEngine;

const MAX_LOGICAL_PX_ERROR: f32 = 1.0;

fn expected_edges(
    cluster: GlyphClusterBox,
) -> (usize, TextLayoutAffinity, usize, TextLayoutAffinity) {
    match cluster.direction {
        TextDirection::Ltr => (
            cluster.byte_start,
            TextLayoutAffinity::Downstream,
            cluster.byte_end,
            TextLayoutAffinity::Upstream,
        ),
        TextDirection::Rtl => (
            cluster.byte_end,
            TextLayoutAffinity::Upstream,
            cluster.byte_start,
            TextLayoutAffinity::Downstream,
        ),
    }
}

fn assert_all_clusters_within_one_px(layout: &ParagraphLayout, label: &str) {
    for line in layout.lines() {
        let mid_y = 0.5 * (line.top + line.bottom);
        for run in &line.runs {
            for &c in &run.clusters {
                let w = c.width();
                if w <= 0.25 {
                    continue;
                }
                let (left_byte, left_aff, right_byte, right_aff) = expected_edges(c);
                let mid_x = 0.5 * (c.x_start + c.x_end);

                // Probe both near the visual left edge and just left of glyph center.
                for probe_x in [c.x_start + w * 0.15, (mid_x - w * 0.15).max(c.x_start)] {
                    let hit = layout.hit_test_point(Point::new(probe_x, mid_y));
                    assert_eq!(
                        hit.byte_offset, left_byte,
                        "[{label}] left probe x={probe_x:.2} inside cluster {c:?} hit wrong byte"
                    );
                    assert!(
                        (hit.visual_x - c.x_start).abs() <= MAX_LOGICAL_PX_ERROR,
                        "[{label}] left visual_x {:.2} vs x_start {:.2} exceeded 1.0px",
                        hit.visual_x,
                        c.x_start
                    );
                }

                // Probe both just right of glyph center and near the visual right edge.
                for probe_x in [(mid_x + w * 0.15).min(c.x_end), c.x_end - w * 0.15] {
                    let hit = layout.hit_test_point(Point::new(probe_x, mid_y));
                    assert_eq!(
                        hit.byte_offset, right_byte,
                        "[{label}] right probe x={probe_x:.2} inside cluster {c:?} hit wrong byte"
                    );
                    assert!(
                        (hit.visual_x - c.x_end).abs() <= MAX_LOGICAL_PX_ERROR,
                        "[{label}] right visual_x {:.2} vs x_end {:.2} exceeded 1.0px",
                        hit.visual_x,
                        c.x_end
                    );
                }

                // Caret rectangles for both edges must snap within <= 1.0 logical px.
                let left_caret = layout.caret_rect(left_byte, left_aff);
                assert!(
                    (left_caret.rect.x - c.x_start).abs() <= MAX_LOGICAL_PX_ERROR,
                    "[{label}] caret_rect({left_byte}, {left_aff:?}).x={:.2} vs x_start={:.2}",
                    left_caret.rect.x,
                    c.x_start
                );
                let right_caret = layout.caret_rect(right_byte, right_aff);
                assert!(
                    (right_caret.rect.x - c.x_end).abs() <= MAX_LOGICAL_PX_ERROR,
                    "[{label}] caret_rect({right_byte}, {right_aff:?}).x={:.2} vs x_end={:.2}",
                    right_caret.rect.x,
                    c.x_end
                );

                // Selection rectangle for this exact cluster must cover [x_start, x_end] within 1.0px.
                let sel = layout.selection_rects(c.byte_start..c.byte_end);
                assert_eq!(
                    sel.len(),
                    1,
                    "[{label}] cluster {c:?} should produce 1 selection rect, got {sel:?}"
                );
                assert!((sel[0].rect.x - c.x_start).abs() <= MAX_LOGICAL_PX_ERROR);
                assert!(
                    ((sel[0].rect.x + sel[0].rect.width) - c.x_end).abs() <= MAX_LOGICAL_PX_ERROR
                );
            }
        }
    }
}

#[test]
fn proportional_system_font_glyph_centers_and_edges_hit_within_one_logical_px() {
    let engine = CosmicTextLayoutEngine::new();
    if engine.font_face_count() == 0 {
        return;
    }

    let narrow = engine.layout_paragraph(&ParagraphSpec::plain("iiiiii", 16.0));
    let wide = engine.layout_paragraph(&ParagraphSpec::plain("WWWWWW", 16.0));
    assert!(
        wide.size().width > narrow.size().width * 1.8,
        "proportional sans-serif 'WWWWWW' ({:.2}) must far exceed 'iiiiii' ({:.2})",
        wide.size().width,
        narrow.size().width
    );

    let mixed = engine.layout_paragraph(&ParagraphSpec::plain("iilI1| WWWMMM Quick Fox!", 16.0));
    assert_all_clusters_within_one_px(&narrow, "narrow-i");
    assert_all_clusters_within_one_px(&wide, "wide-W");
    assert_all_clusters_within_one_px(&mixed, "proportional-mixed");
}

#[test]
fn mixed_cjk_latin_and_compound_zwj_emoji_accuracy_within_one_logical_px() {
    let engine = CosmicTextLayoutEngine::new();
    if engine.font_face_count() == 0 {
        return;
    }

    let text = "Hello世界Rust👨‍👩‍👧‍👦中文👩🏽‍💻👍🏽OK";
    let layout = engine.layout_paragraph(&ParagraphSpec::plain(text, 16.0));
    let clusters: Vec<_> = layout.lines()[0]
        .runs
        .iter()
        .flat_map(|r| r.clusters.iter().copied())
        .collect();

    for compound in ["👨‍👩‍👧‍👦", "👩🏽‍💻", "👍🏽"] {
        let start = text.find(compound).expect("emoji present");
        let end = start + compound.len();
        let found = clusters
            .iter()
            .find(|c| c.byte_start == start && c.byte_end == end)
            .unwrap_or_else(|| {
                panic!(
                    "compound grapheme {compound} ({start}..{end}) must stay atomic: {clusters:?}"
                )
            });
        assert!(
            found.width() > 0.0,
            "emoji cluster must have positive width"
        );
    }

    assert_all_clusters_within_one_px(&layout, "cjk-latin-zwj-emoji");
}

#[test]
fn arabic_and_hebrew_bidi_shaping_hit_test_and_selection_rects_within_one_logical_px() {
    let engine = CosmicTextLayoutEngine::new();
    if engine.font_face_count() == 0 {
        return;
    }

    for (label, text, rtl_word, rtl_prefix) in [
        ("arabic-bidi", "Hello مرحبا بالعالم 2026", "مرحبا", "مرح"),
        ("hebrew-bidi", "Start שלום עולם 42 end", "שלום", "של"),
    ] {
        let layout = engine.layout_paragraph(&ParagraphSpec::plain(text, 16.0));
        let line = &layout.lines()[0];
        assert!(
            line.runs.iter().any(|r| r.direction == TextDirection::Rtl),
            "[{label}] expected RTL run, got {:?}",
            line.runs
        );
        assert!(
            line.runs.iter().any(|r| r.direction == TextDirection::Ltr),
            "[{label}] expected LTR run, got {:?}",
            line.runs
        );

        assert_all_clusters_within_one_px(&layout, label);

        let rtl_start = text.find(rtl_word).expect("rtl word present");
        let mid_rtl = rtl_start + rtl_prefix.len();
        let rects = layout.selection_rects(2..mid_rtl);
        assert!(
            rects.len() >= 2,
            "[{label}] partial LTR+RTL selection must split into >= 2 visual rects, got {rects:?}"
        );
        for seg in &rects {
            assert!(seg.rect.width > 0.0 && seg.rect.height > 0.0);
        }
    }
}

#[test]
fn multiline_vertical_movement_and_rich_baseline_alignment_are_glyph_accurate() {
    let engine = CosmicTextLayoutEngine::new();
    if engine.font_face_count() == 0 {
        return;
    }

    let text = "WWWWWW\niiiiiiiiiiii\n中文世界\nWW";
    let layout = engine.layout_paragraph(&ParagraphSpec::plain(text, 16.0));
    assert_eq!(layout.lines().len(), 4);

    let caret_w2 = layout.caret_rect(2, TextLayoutAffinity::Downstream);
    let moved_down_1 = layout.move_vertically(2, caret_w2.rect.x, 1);
    let line1_start = "WWWWWW\n".len();
    assert!(
        moved_down_1 - line1_start >= 4,
        "moving vertically from after 2nd 'W' (x={:.2}) onto 'iiiiiiiiiiii' must land past col 3, got col {}",
        caret_w2.rect.x,
        moved_down_1 - line1_start
    );
    let caret_on_i = layout.caret_rect(moved_down_1, TextLayoutAffinity::Downstream);
    assert_eq!(caret_on_i.line_index, 1);
    // Snapped caret on narrow 'i' line should stay close to the preferred visual X.
    assert!((caret_on_i.rect.x - caret_w2.rect.x).abs() <= 6.0);

    // Rich spans of mixed sizes share one visual baseline and hit-test within <= 1.0px.
    let rich = engine.layout_paragraph(&ParagraphSpec {
        spans: vec![
            RichSpanSpec::plain("tiny ").font_size(11.0),
            RichSpanSpec::plain("BOLD").font_size(26.0).bold(),
            RichSpanSpec::plain(" mono").font_size(14.0).monospace(),
        ],
        font_size: 14.0,
        ..ParagraphSpec::default()
    });
    assert_eq!(rich.lines().len(), 1);
    let runs = &rich.lines()[0].runs;
    assert!(runs.len() >= 3);
    let b0 = runs[0].baseline_y;
    for r in &runs[1..] {
        assert!((r.baseline_y - b0).abs() <= 0.5);
    }
    assert_all_clusters_within_one_px(&rich, "rich-mixed-sizes");
}

#[test]
fn scoped_cosmic_engine_bridges_cleanly_through_engine_layout_measurer() {
    let engine = Arc::new(CosmicTextLayoutEngine::new());
    if engine.font_face_count() == 0 {
        return;
    }

    with_scoped_text_layout_engine(engine, || {
        let measurer = TextLayoutMeasurer::active();
        let w_i = measurer.measure("iiiiii", None, None).width;
        let w_w = measurer.measure("WWWWWW", None, None).width;
        assert!(w_w > w_i * 1.8);

        let shaped = shape_paragraph(&ParagraphSpec::plain("iW世界", 16.0));
        assert_all_clusters_within_one_px(&shaped, "bridged-cosmic");
    });
}
