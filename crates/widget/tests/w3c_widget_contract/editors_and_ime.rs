use ironside_core::component::{
    BuildContext, Component, Event, ImeEvent, ImeEventKind, Key, Modifiers, PointerButton,
    PointerEvent, PointerEventKind, WidgetNode,
};
use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::style::{FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_core::text::TextEditor;
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetKind;
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::{Signal, signal};
use ironside_widget::test_seam::UiTestHarness;
use ironside_widget::{CodeEditor, CodeLanguage, Slider, TextInput};

use crate::{find_caret_id, walk_ids};

struct CodeHost {
    editor: Signal<TextEditor>,
}

impl Component for CodeHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(
            CodeEditor::new(self.editor)
                .language(CodeLanguage::Rust)
                .width(420.0)
                .height(160.0),
        )
    }
}

#[test]
fn code_editor_caret_movement_never_splits_or_shifts_text_layout() {
    let editor = signal(TextEditor::with_text(
        "let value = 42;\nprintln!(\"{value}\");",
    ));
    let mut h = UiTestHarness::mount(CodeHost { editor }, Size::new(480.0, 220.0));
    h.press_key(Key::Tab, Modifiers::default()).unwrap();

    let capture = |h: &UiTestHarness| -> (usize, Rect<f32>, f32) {
        let caret_id = find_caret_id(h);
        let tree = h.runtime().widget_tree().expect("tree");
        let row = tree
            .get(caret_id)
            .and_then(|w| w.parent())
            .expect("code cell");
        let mut rich_count = 0usize;
        let mut rich_rect = None;
        for &cid in tree.get(row).expect("row").children() {
            if matches!(
                tree.get(cid).map(|w| w.kind()),
                Some(WidgetKind::RichText(_))
            ) {
                rich_count += 1;
                rich_rect = h.layout().geometry(cid).map(|g| g.rect);
            }
        }
        let caret_x = h.layout().geometry(caret_id).expect("caret geom").rect.x;
        (rich_count, rich_rect.expect("rich rect"), caret_x)
    };

    editor.update(|ed| ed.set_cursor_at_byte(0, false));
    h.update();
    let (count_0, rect_0, x_0) = capture(&h);
    assert_eq!(
        count_0, 1,
        "focused code line must remain a single unsplit node"
    );

    editor.update(|ed| ed.set_cursor_at_byte(9, false));
    h.update();
    let (count_mid, rect_mid, x_mid) = capture(&h);
    assert_eq!(
        count_mid, 1,
        "caret at mid-line must not split syntax-highlighted run"
    );
    assert_eq!(
        rect_mid, rect_0,
        "moving CodeEditor caret must cause zero text layout shift"
    );
    assert!(x_mid > x_0, "caret overlay must advance horizontally");

    editor.update(|ed| ed.set_cursor_at_byte(15, false));
    h.update();
    let (count_end, rect_end, x_end) = capture(&h);
    assert_eq!(count_end, 1);
    assert_eq!(rect_end, rect_0);
    assert!(x_end > x_mid);
}

struct CaptureHost {
    editor: Signal<TextEditor>,
    code: Signal<TextEditor>,
    slider: Signal<f32>,
}

impl Component for CaptureHost {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(TextInput::new(self.editor).width(220.0)),
            WidgetNode::component(CodeEditor::new(self.code).width(220.0).height(60.0)),
            WidgetNode::component(Slider::new(self.slider, 0.0, 100.0).width(200.0)),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 12.0,
                ..FlexLayout::default()
            })),
            ..Style::default()
        })
    }
}

#[test]
fn pointer_capture_retains_drag_outside_bounds_for_text_input_code_editor_and_slider() {
    let editor = signal(TextEditor::with_text("hello pointer capture"));
    let code = signal(TextEditor::with_text("let captured = true;"));
    let slider = signal(10.0_f32);

    let mut rt = Runtime::new();
    let root = rt.mount(CaptureHost {
        editor,
        code,
        slider,
    });
    let mut layout = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::default();
    let sync_layout = |rt: &Runtime, layout: &mut LayoutTree| {
        if let Some(tree) = rt.widget_tree() {
            layout.sync_widget_tree(tree);
            layout.compute(Constraints::tight(Size::new(320.0, 260.0)), &measurer);
        }
    };
    sync_layout(&rt, &mut layout);

    let children = rt
        .widget_tree()
        .unwrap()
        .get(root)
        .unwrap()
        .children()
        .to_vec();
    let (input_id, code_id, slider_id) = (children[0], children[1], children[2]);

    // 1. TextInput drag outside bounds.
    let input_rect = layout.geometry(input_id).unwrap().rect;
    let start = Point::new(input_rect.x + 14.0, input_rect.y + 14.0);
    rt.dispatch_pointer_with_layout(
        &layout,
        Some(input_id),
        PointerEvent::down(input_id, (start.x, start.y), PointerButton::Left),
    )
    .unwrap();
    assert_eq!(rt.pointer_capture(0), Some(input_id));

    let mut move_outside = PointerEvent::down(
        root,
        (input_rect.x + 500.0, input_rect.y + 200.0),
        PointerButton::Left,
    );
    move_outside.kind = PointerEventKind::Move;
    rt.dispatch_pointer_with_layout(&layout, Some(root), move_outside)
        .unwrap();
    assert!(
        editor.get().has_selection(),
        "dragging pointer outside TextInput must extend selection via pointer capture"
    );

    let mut up = PointerEvent::down(
        root,
        (input_rect.x + 500.0, input_rect.y + 200.0),
        PointerButton::Left,
    );
    up.kind = PointerEventKind::Up;
    rt.dispatch_pointer_with_layout(&layout, Some(root), up)
        .unwrap();
    assert_eq!(rt.pointer_capture(0), None);

    // 2. CodeEditor drag outside bounds.
    let code_rect = layout.geometry(code_id).unwrap().rect;
    rt.dispatch_pointer_with_layout(
        &layout,
        Some(code_id),
        PointerEvent::down(
            code_id,
            (code_rect.x + 40.0, code_rect.y + 16.0),
            PointerButton::Left,
        ),
    )
    .unwrap();
    assert_eq!(rt.pointer_capture(0), Some(code_id));

    let mut code_move = PointerEvent::down(
        root,
        (code_rect.x + 500.0, code_rect.y + 200.0),
        PointerButton::Left,
    );
    code_move.kind = PointerEventKind::Move;
    rt.dispatch_pointer_with_layout(&layout, Some(root), code_move)
        .unwrap();
    assert!(
        code.get().has_selection(),
        "dragging pointer outside CodeEditor must extend selection via pointer capture"
    );
    let mut code_up = PointerEvent::down(
        root,
        (code_rect.x + 500.0, code_rect.y + 200.0),
        PointerButton::Left,
    );
    code_up.kind = PointerEventKind::Up;
    rt.dispatch_pointer_with_layout(&layout, Some(root), code_up)
        .unwrap();
    assert_eq!(rt.pointer_capture(0), None);

    // 3. Slider drag outside bounds.
    let slider_rect = layout.geometry(slider_id).unwrap().rect;
    rt.dispatch_pointer_with_layout(
        &layout,
        Some(slider_id),
        PointerEvent::down(
            slider_id,
            (slider_rect.x + 20.0, slider_rect.y + 6.0),
            PointerButton::Left,
        ),
    )
    .unwrap();
    assert_eq!(rt.pointer_capture(0), Some(slider_id));

    let mut slider_move = PointerEvent::down(
        root,
        (slider_rect.x + 400.0, slider_rect.y + 150.0),
        PointerButton::Left,
    );
    slider_move.kind = PointerEventKind::Move;
    rt.dispatch_pointer_with_layout(&layout, Some(root), slider_move)
        .unwrap();
    assert!(
        (slider.get() - 100.0).abs() < 1e-3,
        "dragging slider outside bounds must clamp to max via pointer capture, got {}",
        slider.get()
    );
    let mut slider_up = PointerEvent::down(
        root,
        (slider_rect.x + 400.0, slider_rect.y + 150.0),
        PointerButton::Left,
    );
    slider_up.kind = PointerEventKind::Up;
    rt.dispatch_pointer_with_layout(&layout, Some(root), slider_up)
        .unwrap();
    assert_eq!(rt.pointer_capture(0), None);
}

#[test]
fn text_input_ime_preedit_blocks_submit_and_clamps_non_boundary_cursor() {
    let editor = signal(TextEditor::with_text("hello"));
    let submitted = signal(0_usize);

    struct SubmitHost {
        editor: Signal<TextEditor>,
        submitted: Signal<usize>,
    }
    impl Component for SubmitHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let sub = self.submitted;
            WidgetNode::component(
                TextInput::new(self.editor)
                    .width(200.0)
                    .on_submit(move |_| sub.update(|n| *n += 1)),
            )
        }
    }

    let mut h = UiTestHarness::mount(SubmitHost { editor, submitted }, Size::new(300.0, 120.0));
    let input_id = h
        .runtime()
        .widget_tree()
        .unwrap()
        .get(h.root_id())
        .unwrap()
        .children()[0];
    let _ = h.runtime_mut().set_focus(Some(input_id));
    h.update();

    // Mid-UTF-8 byte offset (e.g. byte 1 inside 3-byte '中') must clamp cleanly.
    editor.update(|ed| ed.set_preedit("中文".into(), Some((1, 4))));
    let pre_cursor = editor.get().preedit_cursor;
    assert_eq!(pre_cursor, Some((0, 3)));

    h.runtime_mut()
        .dispatch_event(Event::Ime(ImeEvent {
            widget_id: input_id,
            kind: ImeEventKind::Preedit {
                text: "中文".into(),
                cursor: Some((6, 6)),
            },
        }))
        .unwrap();
    h.update();

    h.press_key(Key::Enter, Modifiers::default()).unwrap();
    h.update();
    assert_eq!(
        submitted.get(),
        0,
        "Enter during active IME preedit must not trigger on_submit"
    );

    h.commit_ime("中文").unwrap();
    h.update();
    h.press_key(Key::Enter, Modifiers::default()).unwrap();
    h.update();
    assert_eq!(
        submitted.get(),
        1,
        "Enter after Commit must trigger on_submit"
    );
}

#[test]
fn code_editor_ime_preedit_renders_underline_without_splitting_line() {
    let editor = signal(TextEditor::with_text("let x = 1;"));
    struct CodeImeHost {
        editor: Signal<TextEditor>,
    }
    impl Component for CodeImeHost {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::component(
                CodeEditor::new(self.editor)
                    .language(CodeLanguage::Rust)
                    .width(360.0)
                    .height(100.0),
            )
        }
    }

    let mut h = UiTestHarness::mount(CodeImeHost { editor }, Size::new(400.0, 140.0));
    let code_id = h
        .runtime()
        .widget_tree()
        .unwrap()
        .get(h.root_id())
        .unwrap()
        .children()[0];
    let _ = h.runtime_mut().set_focus(Some(code_id));
    h.update();

    h.runtime_mut()
        .dispatch_event(Event::Ime(ImeEvent {
            widget_id: code_id,
            kind: ImeEventKind::Preedit {
                text: "nihao".into(),
                cursor: Some((5, 5)),
            },
        }))
        .unwrap();
    h.update();

    let tree = h.runtime().widget_tree().expect("widget tree");
    let rich_nodes: Vec<WidgetId> = walk_ids(tree)
        .into_iter()
        .filter(|&id| {
            matches!(
                tree.get(id).map(|w| w.kind()),
                Some(WidgetKind::RichText(_))
            )
        })
        .collect();
    assert_eq!(
        rich_nodes.len(),
        1,
        "IME preedit must remain inside the single unsplit RichText line node"
    );
    let has_underlined_preedit = rich_nodes.into_iter().any(|id| {
        matches!(
            tree.get(id).map(|w| w.kind()),
            Some(WidgetKind::RichText(spans))
                if spans.iter().any(|s| s.text.contains("nihao") && s.style.underline)
        )
    });
    assert!(
        has_underlined_preedit,
        "CodeEditor must render active IME preedit spans with underline: true"
    );
}
