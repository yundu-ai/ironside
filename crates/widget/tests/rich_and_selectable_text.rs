use std::sync::Arc;

use ironside_core::component::{
    BuildContext, Clipboard, ClipboardText, Component, Event, Key, KeyboardEvent, Modifiers,
    PointerButton, PointerEvent, PointerEventKind, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::DrawCall;
use ironside_core::style::{Color, Style};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::{Keymap, MemoryClipboard, Runtime};
use ironside_reactivity::Signal;
use ironside_widget::{SelectableText, TextSelectionState};

struct RichParagraphDemo;

impl Component for RichParagraphDemo {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::rich_text(vec![
            TextSpan::plain("Status: "),
            TextSpan::plain("OK").bold().color(Color::rgb(34, 197, 94)),
            TextSpan::plain(" "),
            TextSpan::plain("SHA256=deadbeef")
                .monospace()
                .color(Color::rgb(148, 163, 184)),
        ])
        .with_style(Style {
            color: Some(Color::white()),
            ..Style::default()
        })
    }
}

#[test]
fn rich_text_paragraph_measures_and_emits_styled_spans_in_order() {
    let mut rt = Runtime::new();
    rt.mount(RichParagraphDemo);

    let mut layout = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::default();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Constraints::tight(Size::new(400.0, 40.0)), &measurer);

    let scene = SceneBuilder::build_for_runtime(&rt, &layout).unwrap();
    let rich_spans: Vec<(&str, Option<Color>, bool, bool)> = scene
        .draw_calls
        .iter()
        .find_map(|dc| match dc {
            DrawCall::RichText { spans, .. } => Some(
                spans
                    .iter()
                    .map(|s| {
                        (
                            s.text.as_str(),
                            s.style.color,
                            s.style.bold,
                            s.style.monospace,
                        )
                    })
                    .collect(),
            ),
            _ => None,
        })
        .expect("expected native DrawCall::RichText");

    assert_eq!(rich_spans.len(), 4);
    assert_eq!(rich_spans[0].0, "Status: ");
    assert_eq!(rich_spans[1].0, "OK");
    assert_eq!(rich_spans[1].1, Some(Color::rgb(34, 197, 94)));
    assert!(rich_spans[1].2);
    assert_eq!(rich_spans[3].0, "SHA256=deadbeef");
    assert_eq!(rich_spans[3].1, Some(Color::rgb(148, 163, 184)));
    assert!(rich_spans[3].3);
}

#[test]
fn selectable_text_supports_pointer_drag_select_all_and_copy_to_clipboard() {
    let clipboard = Arc::new(MemoryClipboard::new());
    let selection = Signal::new(TextSelectionState::default());
    let widget = SelectableText::new("Hello Ironside")
        .selection_signal(selection)
        .clipboard(clipboard.clone())
        .keymap(Keymap::for_platform(false))
        .char_width(10.0);

    let mut rt = Runtime::new();
    let root = rt.mount(widget);

    // Drag from char 6 ('I') to char 14 (end of "Ironside") -> "Ironside".
    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        root,
        (60.0, 5.0),
        PointerButton::Left,
    )))
    .unwrap();
    let mut move_ev = PointerEvent::down(root, (140.0, 5.0), PointerButton::Left);
    move_ev.kind = PointerEventKind::Move;
    rt.dispatch_event(Event::Pointer(move_ev)).unwrap();
    let mut up_ev = PointerEvent::down(root, (140.0, 5.0), PointerButton::Left);
    up_ev.kind = PointerEventKind::Up;
    rt.dispatch_event(Event::Pointer(up_ev)).unwrap();
    rt.update();

    assert_eq!(selection.get().range(), Some((6, 14)));

    // Ctrl+C copies "Ironside" to clipboard.
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::Character("c".to_string()),
        modifiers: ctrl,
    }))
    .unwrap();
    assert_eq!(
        clipboard.read_text(),
        ClipboardText::Ready(Some("Ironside".to_string()))
    );

    // Ctrl+A selects all, then Ctrl+C copies full text.
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::Character("a".to_string()),
        modifiers: ctrl,
    }))
    .unwrap();
    rt.update();
    assert_eq!(selection.get().range(), Some((0, 14)));

    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::Character("c".to_string()),
        modifiers: ctrl,
    }))
    .unwrap();
    assert_eq!(
        clipboard.read_text(),
        ClipboardText::Ready(Some("Hello Ironside".to_string()))
    );
}
