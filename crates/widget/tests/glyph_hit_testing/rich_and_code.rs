use std::sync::Arc;

use ironside_core::component::{Key, Modifiers};
use ironside_core::geometry::Point;
use ironside_core::rich_text::TextSpan;
use ironside_core::style::Style;
use ironside_core::text::{
    TextEditor, TextLayoutAffinity, TextLayoutEngine, with_scoped_text_layout_engine,
};
use ironside_engine::layout::{Constraints, LayoutTree, TextLayoutMeasurer};
use ironside_engine::runtime::{Keymap, Runtime};
use ironside_reactivity::{Signal, signal};
use ironside_widget::{CodeEditor, CodeLanguage, MarkdownView, SelectableText, TextSelectionState};

use crate::{
    MAX_LOGICAL_PX_ERROR, ProportionalTestLayoutEngine, dispatch_click, dispatch_drag, dispatch_key,
};

#[test]
fn code_editor_click_drag_selection_and_vertical_arrow_keys_with_gutter() {
    let engine: Arc<dyn TextLayoutEngine> = Arc::new(ProportionalTestLayoutEngine);
    with_scoped_text_layout_engine(engine, || {
        let code = "WW = 1;\niiiiiiii = \"世界\";\nW = \"👨‍👩‍👧‍👦\";";
        let editor = signal(TextEditor::with_text(code));
        let widget = CodeEditor::new(editor)
            .language(CodeLanguage::Rust)
            .font_size(14.0)
            .show_line_numbers(true)
            .keymap(Keymap::for_platform(false));
        let probe = widget.clone();

        let mut rt = Runtime::new();
        let root = rt.mount(widget);
        rt.set_focus(Some(root)).unwrap();
        rt.update();

        let (origin_x, origin_y) = probe.content_origin();
        let para = probe.shaped_paragraph();
        assert_eq!(para.lines().len(), 3);

        // Every cluster on every line must hit-test within <= 1.0 logical px.
        for line in para.lines() {
            let mid_y = origin_y + 0.5 * (line.top + line.bottom);
            for run in &line.runs {
                for c in &run.clusters {
                    let probe_left = origin_x + c.x_start + c.width() * 0.25;
                    dispatch_click(&mut rt, root, (probe_left, mid_y));
                    assert_eq!(editor.get().cursor_position, c.byte_start);
                    assert!((probe.caret_rect().rect.x - c.x_start).abs() <= MAX_LOGICAL_PX_ERROR);
                }
            }
        }

        // Drag from start of line 0 ("WW") into "世界" on line 1.
        let l0 = &para.lines()[0];
        let l1 = &para.lines()[1];
        let cjk_end = code.find("世界").unwrap() + "世界".len();
        let cjk_caret = para.caret_rect(cjk_end, TextLayoutAffinity::Upstream);
        dispatch_drag(
            &mut rt,
            root,
            (origin_x + 1.0, origin_y + 0.5 * (l0.top + l0.bottom)),
            (
                origin_x + cjk_caret.rect.x - 1.0,
                origin_y + 0.5 * (l1.top + l1.bottom),
            ),
        );
        assert_eq!(
            editor.get().selected_text(),
            Some("WW = 1;\niiiiiiii = \"世界")
        );
        assert_eq!(probe.selection_rects().len(), 2);

        // ArrowDown from after "WW" (visual x = 36.0) onto line 1 ("iiiiiiii...") lands at col 8!
        dispatch_click(
            &mut rt,
            root,
            (origin_x + 36.0 - 2.0, origin_y + 0.5 * (l0.top + l0.bottom)),
        );
        assert_eq!(editor.get().cursor_position, 2);
        dispatch_key(&mut rt, root, Key::ArrowDown, Modifiers::default());
        let line1_start = "WW = 1;\n".len();
        assert_eq!(editor.get().cursor_position, line1_start + 8);
    });
}

#[test]
fn selectable_text_and_markdown_view_use_shaped_paragraph_for_rich_and_bidi_geometry() {
    let engine: Arc<dyn TextLayoutEngine> = Arc::new(ProportionalTestLayoutEngine);
    with_scoped_text_layout_engine(engine, || {
        // SelectableText with rich proportional + BiDi Arabic spans.
        let sel_state = Signal::new(TextSelectionState::default());
        let selectable = SelectableText::rich(vec![
            TextSpan::plain("iiWW "),
            TextSpan::plain("مرحبا").bold(),
            TextSpan::plain(" 123"),
        ])
        .selection_signal(sel_state)
        .style(Style {
            font_size: Some(14.0),
            ..Style::default()
        });
        let para = selectable.shaped_paragraph();
        let line = &para.lines()[0];
        let mid_y = 0.5 * (line.top + line.bottom);

        let full = "iiWW مرحبا 123";
        let ww_start = full.find("WW").unwrap();
        let mid_arabic = full.find("مرحبا").unwrap() + "مرح".len();
        let start_x = para
            .caret_rect(ww_start, TextLayoutAffinity::Downstream)
            .rect
            .x;
        let end_x = para
            .caret_rect(mid_arabic, TextLayoutAffinity::Upstream)
            .rect
            .x;

        let mut rt = Runtime::new();
        let root = rt.mount(selectable);
        let mut layout = LayoutTree::new();
        let measurer = TextLayoutMeasurer::active();
        layout.sync_widget_tree(rt.widget_tree().unwrap());
        layout.compute(Constraints::bounded(400.0, 100.0), &measurer);

        dispatch_drag(&mut rt, root, (start_x + 1.0, mid_y), (end_x, mid_y));
        assert_eq!(sel_state.get().range(), Some((ww_start, mid_arabic)));

        // Re-check multi-segment BiDi selection rects on the exact same ShapedParagraph.
        let sel_rects = para.selection_rects(ww_start..mid_arabic);
        assert!(
            sel_rects.len() >= 2,
            "BiDi LTR+RTL selection must split into >= 2 visual rects, got {sel_rects:?}"
        );

        // MarkdownView exposes ShapedParagraph hit testing and selection rects per block.
        let md =
            MarkdownView::new("# iiWW\n\nParagraph with **WWWW** and `iiii`.").max_width(120.0);
        let shaped_blocks = md.shaped_paragraphs();
        assert_eq!(shaped_blocks.len(), 2);

        let heading = md.shaped_block(0).expect("heading shaped paragraph");
        let h_line = &heading.lines()[0];
        let h_mid_y = 0.5 * (h_line.top + h_line.bottom);
        let w_pos = "ii".len();
        let w_caret = heading.caret_rect(w_pos, TextLayoutAffinity::Downstream);
        let hit = md
            .hit_test_block(0, Point::new(w_caret.rect.x + 2.0, h_mid_y))
            .expect("heading hit");
        assert_eq!(hit.byte_offset, w_pos);
        assert!((hit.visual_x - w_caret.rect.x).abs() <= MAX_LOGICAL_PX_ERROR);

        let p_sel = md.selection_rects_for_block(1, 0.."Paragraph".len());
        assert!(!p_sel.is_empty());
        assert!(p_sel[0].rect.width > 0.0);
    });
}
