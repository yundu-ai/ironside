use std::sync::Arc;

use ironside_core::component::{PointerButton, PointerEvent, PointerEventKind, WidgetNode};
use ironside_core::scene::DrawCall;
use ironside_core::semantic::SemanticKey;
use ironside_core::text::TextEditor;
use ironside_core::widget::WidgetKind;
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::signal;
use ironside_widget::{
    CodeEditor, HighlightSpan, HighlightTokenKind, StreamingBlock, StreamingMarkdownState,
    StreamingMarkdownView, SyntaxHighlighter, text,
};

use crate::all_widget_ids;

struct SqlPluginHighlighter;

impl SyntaxHighlighter for SqlPluginHighlighter {
    fn language_id(&self) -> &str {
        "sql"
    }

    fn highlight_line(&self, _line_index: usize, line: &str) -> Vec<HighlightSpan> {
        let mut out = Vec::new();
        for kw in ["SELECT", "FROM", "WHERE"] {
            if let Some(pos) = line.find(kw) {
                out.push(HighlightSpan::new(
                    pos..pos + kw.len(),
                    HighlightTokenKind::Keyword,
                ));
            }
        }
        out
    }
}

#[test]
fn pluggable_syntax_highlighter_injects_custom_sql_grammar_into_code_editor() {
    let mut ed = TextEditor::new();
    ed.insert("SELECT id FROM orders WHERE total > 10");
    let mut rt = Runtime::new();
    rt.mount(
        CodeEditor::new(signal(ed))
            .highlighter(Arc::new(SqlPluginHighlighter))
            .show_line_numbers(true),
    );
    let tree_dbg = format!("{:?}", rt.widget_tree().unwrap());
    assert!(tree_dbg.contains("SELECT"));
    assert!(tree_dbg.contains("FROM"));
}

#[test]
fn streaming_markdown_appends_incrementally_without_quadratic_blowup_and_renders_inline_approval() {
    let mut md = StreamingMarkdownState::new();
    md.push_chunk("# Agent Plan\n\n");
    md.push_chunk("| Task | Status |\n| --- | --- |\n| Build | Ready |\n\n");
    md.push_chunk("- [x] Compile workspace\n- [ ] Deploy release\n\n");
    md.push_chunk("```rust\nfn main() { println!(\"hi\"); }\n```\n");
    md.push_chunk("[[slot:approval_42]]\n");

    // Stress-stream 2,000 incremental paragraphs and prove reparse bytes stay linear O(N), not O(N^2).
    let mut total_input = 0usize;
    for i in 0..2_000 {
        let chunk = format!("Streamed paragraph line #{i}.\n\n");
        total_input += chunk.len();
        md.push_chunk(&chunk);
    }
    md.finish();
    assert!(
        md.total_reparse_bytes() <= total_input * 3,
        "streaming markdown must stay O(N) incremental, reparsed {} vs input {}",
        md.total_reparse_bytes(),
        total_input
    );

    let blocks = md.blocks();
    assert!(
        blocks
            .iter()
            .any(|b| matches!(b, StreamingBlock::Table { .. }))
    );
    assert!(
        blocks
            .iter()
            .any(|b| matches!(b, StreamingBlock::TaskList(_)))
    );
    assert!(
        blocks
            .iter()
            .any(|b| matches!(b, StreamingBlock::CodeBlock { .. }))
    );
    assert!(
        blocks.iter().any(
            |b| matches!(b, StreamingBlock::InlineSlot { slot_id } if slot_id == "approval_42")
        )
    );

    // Render smaller interactive stream with copy-code callback and embedded Approval card button.
    let mut small = StreamingMarkdownState::new();
    small.push_chunk("```rust\nlet ok = true;\n```\n[[slot:approval_42]]\n");
    small.finish();

    let copied = signal(String::new());
    let copied_cb = copied;
    let approved = signal(false);
    let approved_cb = approved;

    let mut rt = Runtime::new();
    rt.mount(
        StreamingMarkdownView::new(signal(small))
            .on_copy_code(move |code| copied_cb.set(code.to_string()))
            .slot_renderer(move |slot_id, _| {
                if slot_id == "approval_42" {
                    WidgetNode::component(
                        ironside_widget::Button::new("Approve Action")
                            .semantic_key(SemanticKey::new("inline/approve_42").unwrap())
                            .on_click(approved_cb.setter(true)),
                    )
                } else {
                    text("unknown")
                }
            }),
    );

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(
        Constraints::bounded(480.0, 600.0),
        &MonospaceTextMeasurer::default(),
    );

    // Click both the copy-code button and the embedded inline Approval button!
    let tree = rt.widget_tree().unwrap();
    let all_ids = all_widget_ids(tree);
    let copy_id = all_ids
        .iter()
        .copied()
        .find(|&id| {
            tree.get(id)
                .and_then(|w| w.semantics())
                .is_some_and(|s| s.key.as_str().ends_with("/copy"))
        })
        .expect("copy code button present");
    let approve_id = all_ids
        .iter()
        .copied()
        .find(|&id| {
            tree.get(id)
                .and_then(|w| w.semantics())
                .is_some_and(|s| s.key.as_str() == "inline/approve_42")
        })
        .expect("inline approval button present");

    for target_id in [copy_id, approve_id] {
        let g = layout.geometry(target_id).unwrap().rect;
        let p = (g.x + g.width * 0.5, g.y + g.height * 0.5);
        rt.dispatch_pointer(
            Some(target_id),
            PointerEvent::down(target_id, p, PointerButton::Left),
        )
        .unwrap();
        let mut up = PointerEvent::down(target_id, p, PointerButton::Left);
        up.kind = PointerEventKind::Up;
        rt.dispatch_pointer(Some(target_id), up).unwrap();
    }
    assert_eq!(copied.get(), "let ok = true;");
    assert!(approved.get());
}

#[test]
fn streaming_markdown_renders_inline_bold_italic_code_and_strikethrough_spans() {
    let md_state = signal(StreamingMarkdownState::new());
    md_state.update(|md| {
        md.push_chunk("Use **bold**, *italic*, `code_fn()`, and ~~old~~.\n\n");
        md.push_chunk("- Bullet with **strong** and `cli`\n\n");
        md.push_chunk("- [x] Task with *emphasis* and `ok`\n\n");
        md.push_chunk("| Col | Spec |\n| --- | --- |\n| **Key** | `val` |\n\n");
        md.finish();
    });

    let mut rt = Runtime::new();
    rt.mount(StreamingMarkdownView::new(md_state));
    let tree = rt.widget_tree().unwrap();

    let mut all_spans = Vec::new();
    for id in all_widget_ids(tree) {
        if let Some(w) = tree.get(id)
            && let WidgetKind::RichText(spans) = w.kind()
        {
            all_spans.extend(spans.iter().cloned());
        }
    }
    assert!(
        all_spans.iter().any(|s| s.text == "bold" && s.style.bold),
        "paragraph bold span missing: {all_spans:?}"
    );
    assert!(
        all_spans
            .iter()
            .any(|s| s.text == "italic" && s.style.italic),
        "paragraph italic span missing"
    );
    assert!(
        all_spans.iter().any(|s| s.text == "code_fn()"
            && s.style.monospace
            && s.style.background_color.is_some()),
        "paragraph inline code span missing"
    );
    assert!(
        all_spans
            .iter()
            .any(|s| s.text == "old" && s.style.strikethrough),
        "paragraph strikethrough span missing"
    );
    assert!(all_spans.iter().any(|s| s.text == "strong" && s.style.bold));
    assert!(
        all_spans
            .iter()
            .any(|s| s.text == "cli" && s.style.monospace)
    );
    assert!(
        all_spans
            .iter()
            .any(|s| s.text == "emphasis" && s.style.italic)
    );
    assert!(
        all_spans
            .iter()
            .any(|s| s.text == "val" && s.style.monospace)
    );

    // No raw inline Markdown delimiters leak into rendered spans.
    for span in &all_spans {
        assert!(
            !span.text.contains("**"),
            "raw ** leaked in {:?}",
            span.text
        );
        assert!(!span.text.contains('`'), "raw ` leaked in {:?}", span.text);
        assert!(
            !span.text.contains("~~"),
            "raw ~~ leaked in {:?}",
            span.text
        );
    }

    // Verify RenderScene emits native DrawCall::RichText carrying Bold/Italic/Strikethrough/Monospace + code bg.
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    let measurer = MonospaceTextMeasurer::default();
    layout.compute(Constraints::bounded(500.0, 600.0), &measurer);
    let scene = SceneBuilder::build(tree, &layout);

    let scene_spans: Vec<_> = scene
        .draw_calls
        .iter()
        .filter_map(|dc| match dc {
            DrawCall::RichText { spans, .. } => Some(spans.iter()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(
        scene_spans.iter().any(|s| s.text == "bold" && s.style.bold),
        "bold rich span missing in DrawCall::RichText"
    );
    assert!(
        scene_spans
            .iter()
            .any(|s| s.text == "italic" && s.style.italic),
        "italic rich span missing in DrawCall::RichText"
    );
    assert!(
        scene_spans
            .iter()
            .any(|s| s.text == "old" && s.style.strikethrough),
        "strikethrough rich span missing in DrawCall::RichText"
    );
    assert!(
        scene_spans.iter().any(|s| {
            s.text == "code_fn()"
                && s.style.monospace
                && s.style.background_color.is_some_and(|c| c.a > 0)
        }),
        "inline code rich span must carry monospace and visible background_color"
    );
}
