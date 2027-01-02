use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::text::{ParagraphSpec, TextLayoutEngine};
use ironside_core::types::WidgetId;
use ironside_engine::layout::{
    Constraints, FlexAlign, FlexDirection, FlexLayout, LayoutMode, LayoutTree, TextMeasurer,
};

use super::measurer::{TERMINAL_FINGERPRINT, TerminalTextLayoutEngine, TerminalTextMeasurer};

#[test]
fn empty_single_and_multiline_measurement() {
    let measurer = TerminalTextMeasurer;
    assert_eq!(
        TextMeasurer::metrics_fingerprint(&measurer),
        Some(TERMINAL_FINGERPRINT)
    );
    assert_eq!(
        TextLayoutEngine::metrics_fingerprint(&measurer),
        Some(TERMINAL_FINGERPRINT)
    );
    assert_eq!(measurer.measure("", None, None), Size::zero());
    assert_eq!(measurer.measure("Todo", None, None), Size::new(4.0, 1.0));
    assert_eq!(measurer.measure("买牛奶", None, None), Size::new(6.0, 1.0));
    assert_eq!(measurer.measure("A买B牛!", None, None), Size::new(7.0, 1.0));
    assert_eq!(
        measurer.measure("hi\n买牛奶\r\n\nok", None, None),
        Size::new(6.0, 4.0)
    );
}

#[test]
fn constrained_wrapping_and_grapheme_widths() {
    let m = TerminalTextMeasurer;
    assert_eq!(m.measure("买牛奶", None, Some(5.0)), Size::new(4.0, 2.0));
    assert_eq!(m.measure("a买b牛", None, Some(4.0)), Size::new(4.0, 2.0));
    assert_eq!(m.measure("a买b", None, Some(2.0)), Size::new(2.0, 3.0));
    assert_eq!(m.measure("买牛奶", None, Some(1.0)), Size::new(2.0, 3.0));
    assert_eq!(m.measure("买牛奶", None, Some(0.0)), Size::new(2.0, 3.0));
    assert_eq!(m.measure("买牛奶", None, Some(-4.0)), Size::new(2.0, 3.0));
    assert_eq!(
        m.measure("a\u{0301}买", None, Some(f32::INFINITY)),
        Size::new(3.0, 1.0)
    );
    assert_eq!(m.measure("🇺🇸🇨🇳", None, Some(3.0)), Size::new(2.0, 2.0));
    assert_eq!(m.measure("A❤️B", None, Some(3.0)), Size::new(3.0, 2.0));
    assert_eq!(m.measure("❤\u{FE0E}", None, None), Size::new(1.0, 1.0));
    assert_eq!(m.measure("👨‍👩‍👧‍👦", None, None), Size::new(2.0, 1.0));
    assert_eq!(m.measure("👩🏽‍💻", None, None), Size::new(2.0, 1.0));
    assert_eq!(m.measure("👍🏽", None, None), Size::new(2.0, 1.0));
}

#[test]
fn terminal_layout_engine_hit_test_caret_and_selection_follow_grapheme_widths() {
    let engine = TerminalTextLayoutEngine::new();
    let spec = ParagraphSpec::plain("A买👨‍👩‍👧‍👦B", 1.0);
    let para = engine.layout_paragraph(&spec);
    assert_eq!(para.size(), Size::new(6.0, 1.0));
    assert_eq!(para.hit_test_point(Point::new(0.2, 0.5)).byte_offset, 0);
    assert_eq!(para.hit_test_point(Point::new(1.2, 0.5)).byte_offset, 1);
    let cjk_end = "A买".len();
    assert_eq!(
        para.hit_test_point(Point::new(3.2, 0.5)).byte_offset,
        cjk_end
    );
    let emoji_end = "A买👨‍👩‍👧‍👦".len();
    assert_eq!(
        para.caret_rect(emoji_end, ironside_core::text::Affinity::Downstream)
            .rect
            .x,
        5.0
    );
    let rects = para.selection_rects(1..emoji_end);
    assert_eq!(rects.len(), 1);
    assert_eq!(rects[0].rect.x, 1.0);
    assert_eq!(rects[0].rect.width, 4.0);
}

#[test]
fn integrates_with_layout_tree_compute_for_cjk_wrapping() {
    let mut tree = LayoutTree::new();
    let measurer = TerminalTextMeasurer;
    let (root, cjk_text, ascii_text) = (WidgetId::new(1), WidgetId::new(2), WidgetId::new(3));
    tree.upsert_leaf(cjk_text, None, Some("买牛奶".to_string()));
    tree.upsert_leaf(ascii_text, None, Some("Todo".to_string()));
    tree.upsert_container(
        root,
        Some(ironside_core::style::Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Start,
                gap: 0.0,
            })),
            width: Some(5.0),
            ..ironside_core::style::Style::default()
        }),
        &[cjk_text, ascii_text],
    );
    tree.set_root(Some(root));
    tree.compute(Constraints::bounded(5.0, 20.0), &measurer);
    assert_eq!(
        tree.geometry(root).unwrap().rect,
        Rect::new(0.0, 0.0, 5.0, 3.0)
    );
    assert_eq!(
        tree.geometry(cjk_text).unwrap().rect,
        Rect::new(0.0, 0.0, 4.0, 2.0)
    );
    assert_eq!(
        tree.geometry(ascii_text).unwrap().rect,
        Rect::new(0.0, 2.0, 4.0, 1.0)
    );
}
