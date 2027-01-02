use super::*;

#[test]
fn markdown_view_and_code_view_parse_highlight_and_project_semantics() {
    set_theme_mode(ThemeMode::Dark);
    let tokens = ThemeTokens::dark();

    let md = "\
# Title
## Subtitle
### Details

Paragraph with **bold**, *italic*, and `inline_code`.

---

> A quoted line

- First bullet
1. Ordered item

```rust
let answer = 42; // comment
```
";
    let blocks = parse_markdown_blocks(md);
    assert!(matches!(blocks[0], MarkdownBlock::Heading { level: 1, .. }));
    assert!(matches!(blocks[1], MarkdownBlock::Heading { level: 2, .. }));
    assert!(matches!(blocks[2], MarkdownBlock::Heading { level: 3, .. }));
    assert!(matches!(blocks[3], MarkdownBlock::Paragraph(_)));
    assert!(matches!(blocks[4], MarkdownBlock::HorizontalRule));
    assert!(matches!(blocks[5], MarkdownBlock::Blockquote(_)));
    assert!(matches!(
        blocks[6],
        MarkdownBlock::ListItem { ordered: false, .. }
    ));
    assert!(matches!(
        blocks[7],
        MarkdownBlock::ListItem { ordered: true, .. }
    ));
    assert!(matches!(blocks[8], MarkdownBlock::CodeBlock { .. }));

    let inline = parse_inline_spans("Use **bold**, *italic*, and `fn()`.", tokens);
    assert!(inline.iter().any(|s| s.text == "bold" && s.style.bold));
    assert!(inline.iter().any(|s| s.text == "italic" && s.style.italic));
    assert!(inline.iter().any(|s| s.text == "fn()"
        && s.style.monospace
        && s.style.color == Some(tokens.accent_primary)));

    let h_md = UiTestHarness::mount(
        MarkdownView::new(md).semantic_key(SemanticKey::new("docs/readme").unwrap()),
        Size::new(500.0, 500.0),
    );
    let md_texts = h_md.rendered_texts();
    assert!(md_texts.iter().any(|t| t == "Title"));
    assert!(md_texts.iter().any(|t| t == "A quoted line"));
    assert!(md_texts.iter().any(|t| t == "First bullet"));
    assert!(md_texts.iter().any(|t| t == "1."));
    let sem_md = h_md.semantic_tree().unwrap();
    assert_eq!(
        sem_md
            .get_by_key(&SemanticKey::new("docs/readme").unwrap())
            .unwrap()
            .role,
        SemanticRole::Article
    );
    assert_eq!(
        sem_md
            .get_by_key(&SemanticKey::new("docs/readme/block-0").unwrap())
            .unwrap()
            .state
            .heading_level,
        Some(1)
    );

    // CodeView syntax highlighting (Rust, JSON, Plain).
    let rust_spans = highlight_code_line(
        "pub fn run() { let s = \"hi\"; 42 // note",
        CodeLanguage::Rust,
        tokens,
    );
    assert!(
        rust_spans
            .iter()
            .any(|s| s.text == "pub" && s.style.color == Some(tokens.accent_primary))
    );
    assert!(
        rust_spans
            .iter()
            .any(|s| s.text == "\"hi\"" && s.style.color == Some(tokens.status_success))
    );
    assert!(
        rust_spans
            .iter()
            .any(|s| s.text == "42" && s.style.color == Some(tokens.status_warning))
    );
    assert!(
        rust_spans
            .iter()
            .any(|s| s.text == "// note" && s.style.color == Some(tokens.text_muted))
    );

    let json_spans = highlight_code_line(
        "{\"ok\": true, \"n\": -12, \"msg\": \"done\"}",
        CodeLanguage::Json,
        tokens,
    );
    assert!(
        json_spans
            .iter()
            .any(|s| s.text == "\"ok\"" && s.style.color == Some(tokens.accent_primary))
    );
    assert!(
        json_spans
            .iter()
            .any(|s| s.text == "true" && s.style.color == Some(tokens.accent_primary))
    );
    assert!(
        json_spans
            .iter()
            .any(|s| s.text == "-12" && s.style.color == Some(tokens.status_warning))
    );
    assert!(
        json_spans
            .iter()
            .any(|s| s.text == "\"done\"" && s.style.color == Some(tokens.status_success))
    );

    let plain_spans = highlight_code_line("plain text", CodeLanguage::Plain, tokens);
    assert_eq!(plain_spans.len(), 1);
    assert_eq!(plain_spans[0].text, "plain text");

    let h_code = UiTestHarness::mount(
        CodeView::new("fn main() {\n    println!(\"ok\");\n}")
            .language(CodeLanguage::Rust)
            .height(140.0)
            .semantic_key(SemanticKey::new("docs/snippet").unwrap()),
        Size::new(420.0, 180.0),
    );
    let code_texts = h_code.rendered_texts();
    assert!(code_texts.iter().any(|t| t.trim() == "1"));
    assert!(code_texts.iter().any(|t| t.trim() == "2"));
    assert!(code_texts.iter().any(|t| t.trim() == "3"));
    assert!(code_texts.iter().any(|t| t == "fn"));
    let sem_code = h_code.semantic_tree().unwrap();
    assert_eq!(
        sem_code
            .get_by_key(&SemanticKey::new("docs/snippet").unwrap())
            .unwrap()
            .role,
        SemanticRole::Code
    );
}

#[test]
fn drawer_command_palette_breadcrumb_pagination_toolbar_and_status_bar() {
    // 1. Drawer (Left sidebar + Bottom sheet) with modal Escape dismiss.
    let drawer_open = Signal::new(true);
    let closed = Rc::new(RefCell::new(0usize));
    let closed_cb = Rc::clone(&closed);
    let mut h_drawer = UiTestHarness::mount(
        Drawer::new(drawer_open, DrawerSide::Bottom, |_| {
            WidgetNode::text("Sheet content")
        })
        .title("Actions")
        .on_close(move || *closed_cb.borrow_mut() += 1)
        .semantic_key(SemanticKey::new("chrome/sheet").unwrap()),
        Size::new(480.0, 400.0),
    );
    assert_eq!(h_drawer.runtime().overlay_stack().len(), 1);
    assert!(
        h_drawer
            .rendered_texts()
            .iter()
            .any(|t| t == "Sheet content")
    );
    let sem_d = h_drawer.semantic_tree().unwrap();
    let d_node = sem_d
        .get_by_key(&SemanticKey::new("chrome/sheet").unwrap())
        .unwrap();
    assert_eq!(d_node.role, SemanticRole::Dialog);
    assert!(d_node.state.modal);
    h_drawer
        .press_key(Key::Escape, Modifiers::default())
        .unwrap();
    assert!(!drawer_open.get());
    assert_eq!(*closed.borrow(), 1);

    // Desktop Left Drawer smoke check.
    let left_open = Signal::new(true);
    let h_left = UiTestHarness::mount(
        Drawer::new(left_open, DrawerSide::Left, |_| WidgetNode::text("Sidebar"))
            .title("Navigation"),
        Size::new(600.0, 400.0),
    );
    assert!(h_left.rendered_texts().iter().any(|t| t == "Sidebar"));

    // 2. CommandPalette search filtering, ArrowDown + Enter execution, and Escape close.
    let pal_open = Signal::new(true);
    let pal_query = Signal::new(TextEditor::with_text("theme"));
    let executed = Rc::new(RefCell::new(String::new()));
    let exec_cb = Rc::clone(&executed);
    let mut h_pal = UiTestHarness::mount(
        CommandPalette::new(
            pal_open,
            vec![
                CommandItem::new("file.open", "Open File")
                    .category("File")
                    .shortcut("Cmd+O"),
                CommandItem::new("theme.dark", "Switch to Dark Theme")
                    .category("Theme")
                    .shortcut("Cmd+K D"),
                CommandItem::new("theme.light", "Switch to Light Theme")
                    .category("Theme")
                    .shortcut("Cmd+K L"),
            ],
        )
        .query_signal(pal_query)
        .on_select(move |id| *exec_cb.borrow_mut() = id)
        .semantic_key(SemanticKey::new("chrome/palette").unwrap()),
        Size::new(600.0, 400.0),
    );
    let pal_texts = h_pal.rendered_texts();
    assert!(!pal_texts.iter().any(|t| t == "Open File"));
    assert!(pal_texts.iter().any(|t| t == "Switch to Dark Theme"));
    assert!(pal_texts.iter().any(|t| t == "Switch to Light Theme"));

    h_pal.press_key(Key::Tab, Modifiers::default()).unwrap();
    h_pal
        .press_key(Key::ArrowDown, Modifiers::default())
        .unwrap();
    h_pal.press_key(Key::Enter, Modifiers::default()).unwrap();
    assert_eq!(executed.borrow().as_str(), "theme.light");
    assert!(!pal_open.get());
    assert!(pal_query.get().text.is_empty());

    // 3. Breadcrumb navigation.
    let crumb_picked = Rc::new(RefCell::new(String::new()));
    let crumb_cb = Rc::clone(&crumb_picked);
    let mut h_crumb = UiTestHarness::mount(
        Breadcrumb::new(vec![
            BreadcrumbItem::new("root", "Home"),
            BreadcrumbItem::new("docs", "Docs"),
            BreadcrumbItem::new("api", "API"),
        ])
        .on_select(move |id| *crumb_cb.borrow_mut() = id)
        .semantic_key(SemanticKey::new("chrome/breadcrumb").unwrap()),
        Size::new(400.0, 60.0),
    );
    assert!(h_crumb.rendered_texts().iter().any(|t| t == "/"));
    h_crumb.press_key(Key::Tab, Modifiers::default()).unwrap();
    h_crumb.press_key(Key::Tab, Modifiers::default()).unwrap();
    h_crumb
        .press_key(Key::Character(" ".into()), Modifiers::default())
        .unwrap();
    assert_eq!(crumb_picked.borrow().as_str(), "docs");

    // 4. Pagination boundaries & stepping.
    let page = Signal::new(1usize);
    let page_log = Rc::new(RefCell::new(Vec::new()));
    let page_cb = Rc::clone(&page_log);
    let mut h_page = UiTestHarness::mount(
        Pagination::new(page, 10)
            .on_change(move |p| page_cb.borrow_mut().push(p))
            .semantic_key(SemanticKey::new("chrome/pages").unwrap()),
        Size::new(500.0, 60.0),
    );
    let sem_p = h_page.semantic_tree().unwrap();
    assert!(
        sem_p
            .get_by_key(&SemanticKey::new("chrome/pages/prev").unwrap())
            .unwrap()
            .state
            .disabled
    );
    assert!(h_page.rendered_texts().iter().any(|t| t == "…"));
    h_page.press_key(Key::Tab, Modifiers::default()).unwrap();
    h_page
        .press_key(Key::ArrowRight, Modifiers::default())
        .unwrap();
    assert_eq!(page.get(), 2);
    assert_eq!(*page_log.borrow(), vec![2]);
    h_page.press_key(Key::End, Modifiers::default()).unwrap();
    assert_eq!(page.get(), 10);
    let sem_p_end = h_page.semantic_tree().unwrap();
    assert!(
        sem_p_end
            .get_by_key(&SemanticKey::new("chrome/pages/next").unwrap())
            .unwrap()
            .state
            .disabled
    );

    // 5. Toolbar & StatusBar.
    let h_tb = UiTestHarness::mount(
        Toolbar::new(|_| {
            vec![
                WidgetNode::component(Button::new("New")),
                WidgetNode::component(Button::new("Save")),
            ]
        })
        .title("Editor")
        .semantic_key(SemanticKey::new("chrome/toolbar").unwrap()),
        Size::new(480.0, 60.0),
    );
    assert!(h_tb.rendered_texts().iter().any(|t| t == "Editor"));
    assert!(h_tb.rendered_texts().iter().any(|t| t == "Save"));
    assert_eq!(
        h_tb.semantic_tree()
            .unwrap()
            .get_by_key(&SemanticKey::new("chrome/toolbar").unwrap())
            .unwrap()
            .role,
        SemanticRole::Header
    );

    let h_sb = UiTestHarness::mount(
        StatusBar::new()
            .message("Ready")
            .right(|_| vec![WidgetNode::text("Ln 12, Col 4")])
            .semantic_key(SemanticKey::new("chrome/status").unwrap()),
        Size::new(480.0, 40.0),
    );
    assert!(h_sb.rendered_texts().iter().any(|t| t == "Ready"));
    assert!(h_sb.rendered_texts().iter().any(|t| t == "Ln 12, Col 4"));
    let sb_sem = h_sb.semantic_tree().unwrap();
    let sb_node = sb_sem
        .get_by_key(&SemanticKey::new("chrome/status").unwrap())
        .unwrap();
    assert_eq!(sb_node.role, SemanticRole::Status);
    assert_eq!(sb_node.state.live_region, LiveRegionPoliteness::Polite);
}
