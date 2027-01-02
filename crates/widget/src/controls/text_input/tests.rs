use ironside_core::component::{BuildContext, Component, Key, Modifiers, WidgetNode};
use ironside_core::geometry::{Point, Size};
use std::time::Duration;

use ironside_core::style::Style;
use ironside_core::text::TextEditor;
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetTree;
use ironside_engine::runtime::CARET_BLINK_INTERVAL;
use ironside_reactivity::Signal;

use super::{CARET_WIDTH, TextInput};
use crate::UiTestHarness;
use crate::theme::current_theme_tokens;

/// Parent that rebuilds (and so recreates its `TextInput`) whenever `tick` changes.
struct Host {
    editor: Signal<TextEditor>,
    tick: Signal<u32>,
}

impl Component for Host {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let label = format!("tick {}", self.tick.get());
        WidgetNode::container(vec![
            WidgetNode::text(label),
            WidgetNode::component(
                TextInput::new(self.editor)
                    .placeholder("https://example.com")
                    .width(200.0),
            ),
        ])
    }
}

fn styles(tree: &WidgetTree) -> Vec<(WidgetId, Style)> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let w = tree.get(id).expect("widget");
        if let Some(style) = w.style() {
            out.push((id, style.clone()));
        }
        stack.extend(w.children().iter().copied());
    }
    out
}

fn caret(h: &UiTestHarness) -> Option<(WidgetId, Style)> {
    styles(h.runtime().widget_tree().expect("tree"))
        .into_iter()
        .find(|(_, s)| s.width == Some(CARET_WIDTH) && s.min_height.is_some())
}

/// A caret exists and is in its visible blink phase.
fn has_caret(h: &UiTestHarness) -> bool {
    caret(h).is_some_and(|(_, s)| s.background_color == Some(current_theme_tokens().text_primary))
}

fn mount_focused(editor: &Signal<TextEditor>) -> UiTestHarness {
    let mut h = UiTestHarness::mount(
        Host {
            editor: *editor,
            tick: Signal::new(0),
        },
        Size::new(400.0, 200.0),
    );
    h.click_at(Point::new(100.0, 40.0)).expect("click");
    h
}

fn advance(h: &mut UiTestHarness, to: Duration) {
    h.runtime_mut().advance_time(to);
    h.update();
}

fn focused_border_is_blue(h: &UiTestHarness) -> bool {
    let tree = h.runtime().widget_tree().expect("tree");
    let Some(focused) = h.runtime().focused_widget() else {
        return false;
    };
    // The focusable component wrapper or its first child carries the input's border.
    let mut cur = Some(focused);
    while let Some(id) = cur {
        let w = tree.get(id).expect("widget");
        if let Some(border) = w.style().and_then(|s| s.border) {
            return border.color == current_theme_tokens().border_focus;
        }
        cur = w.children().first().copied();
    }
    false
}

#[test]
fn focused_input_shows_caret_and_keeps_focus_style_across_parent_rebuild() {
    let editor = Signal::new(TextEditor::new());
    let tick = Signal::new(0);
    let mut h = UiTestHarness::mount(Host { editor, tick }, Size::new(400.0, 200.0));
    assert!(!has_caret(&h), "unfocused input must not draw a caret");

    // The input sits below the one-line label; click its middle.
    h.click_at(Point::new(100.0, 40.0)).expect("click");
    assert!(
        h.runtime().focused_widget().is_some(),
        "click did not focus the input"
    );
    assert!(has_caret(&h), "focused empty input must draw a caret");
    assert_eq!(
        caret(&h).unwrap().1.background_color,
        Some(current_theme_tokens().text_primary)
    );
    assert!(focused_border_is_blue(&h));

    h.press_key(Key::Character("x".into()), Modifiers::default())
        .expect("type");
    assert_eq!(editor.get().text, "x");
    assert!(has_caret(&h));

    tick.set(1);
    h.update();
    assert!(
        has_caret(&h),
        "caret disappeared after the parent rebuilt the input"
    );
    assert!(
        focused_border_is_blue(&h),
        "focus border reset after the parent rebuilt the input"
    );
}

#[test]
fn caret_splits_the_cursor_line_only() {
    let mut ed = TextEditor::with_text("ab\ncd\nef");
    ed.cursor_position = 4; // between 'c' and 'd'
    let nodes = super::caret_lines_for_test(&ed);
    assert_eq!(nodes, 3, "before-lines, caret row, after-lines");
}

#[test]
fn empty_focused_input_puts_caret_on_the_placeholder_line() {
    let editor = Signal::new(TextEditor::new());
    let h = mount_focused(&editor);
    let (caret_id, _) = caret(&h).expect("caret");
    let tree = h.runtime().widget_tree().expect("tree");
    let row = tree
        .get(caret_id)
        .and_then(|w| w.parent())
        .expect("caret row");
    let siblings: Vec<String> = tree
        .get(row)
        .expect("row")
        .children()
        .iter()
        .filter_map(|&c| match tree.get(c).map(|w| w.kind()) {
            Some(ironside_core::widget::WidgetKind::Text(t)) => Some(t.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        siblings,
        ["https://example.com"],
        "placeholder must share the caret line"
    );

    let caret_rect = h.layout().geometry(caret_id).expect("caret geometry").rect;
    let row_rect = h.layout().geometry(row).expect("row geometry").rect;
    assert_eq!(
        caret_rect.y, row_rect.y,
        "caret starts at the top of the line box"
    );
    assert_eq!(
        caret_rect.height, row_rect.height,
        "caret spans the line box"
    );
}

#[test]
fn caret_blinks_and_typing_restarts_the_blink() {
    let editor = Signal::new(TextEditor::new());
    let mut h = mount_focused(&editor);
    advance(&mut h, Duration::ZERO);
    assert!(has_caret(&h));
    assert_eq!(h.runtime().next_deadline(), Some(CARET_BLINK_INTERVAL));

    advance(&mut h, CARET_BLINK_INTERVAL);
    assert!(
        caret(&h).is_some() && !has_caret(&h),
        "caret hides in the off phase"
    );
    advance(&mut h, CARET_BLINK_INTERVAL * 2);
    assert!(has_caret(&h), "caret shows again in the next phase");

    advance(&mut h, CARET_BLINK_INTERVAL * 3);
    assert!(!has_caret(&h));
    h.press_key(Key::Character("x".into()), Modifiers::default())
        .expect("type");
    assert!(has_caret(&h), "typing shows the caret immediately");
    // The restarted cycle stays visible for a full interval from the next clock reading.
    advance(&mut h, CARET_BLINK_INTERVAL * 3 + Duration::from_millis(10));
    assert!(has_caret(&h));
    advance(&mut h, CARET_BLINK_INTERVAL * 4 + Duration::from_millis(10));
    assert!(!has_caret(&h));
}

#[test]
fn blur_stops_the_blink_timer() {
    let editor = Signal::new(TextEditor::new());
    let mut h = mount_focused(&editor);
    assert!(h.runtime().next_deadline().is_some());
    h.runtime_mut().set_focus(None).expect("blur");
    h.update();
    assert!(caret(&h).is_none(), "blurred input draws no caret");
    assert_eq!(
        h.runtime().next_deadline(),
        None,
        "no wake-ups without a caret"
    );
}

#[test]
fn caret_movement_never_splits_or_shifts_text_layout() {
    let editor = Signal::new(TextEditor::with_text("/Users/cyrus/ADM"));
    let mut h = mount_focused(&editor);

    let capture = |h: &UiTestHarness| -> (Vec<String>, ironside_core::geometry::Rect<f32>, f32) {
        let (caret_id, _) = caret(h).expect("caret");
        let tree = h.runtime().widget_tree().expect("tree");
        let row = tree
            .get(caret_id)
            .and_then(|w| w.parent())
            .expect("caret row");
        let mut texts = Vec::new();
        let mut text_rect = None;
        for &cid in tree.get(row).expect("row").children() {
            if let Some(ironside_core::widget::WidgetKind::Text(t)) =
                tree.get(cid).map(|w| w.kind())
            {
                texts.push(t.clone());
                text_rect = h.layout().geometry(cid).map(|g| g.rect);
            }
        }
        let caret_x = h.layout().geometry(caret_id).expect("caret geom").rect.x;
        (texts, text_rect.expect("single text rect"), caret_x)
    };

    editor.update(|ed| ed.set_cursor_at_byte(0, false));
    h.update();
    let (texts_start, rect_start, x_start) = capture(&h);
    assert_eq!(texts_start, ["/Users/cyrus/ADM"]);

    editor.update(|ed| ed.set_cursor_at_byte(7, false));
    h.update();
    let (texts_mid, rect_mid, x_mid) = capture(&h);
    assert_eq!(texts_mid, ["/Users/cyrus/ADM"]);
    assert_eq!(
        rect_mid, rect_start,
        "moving caret must cause zero text layout shift"
    );
    assert!(x_mid > x_start, "caret overlay must advance horizontally");

    editor.update(|ed| ed.set_cursor_at_byte(16, false));
    h.update();
    let (texts_end, rect_end, x_end) = capture(&h);
    assert_eq!(texts_end, ["/Users/cyrus/ADM"]);
    assert_eq!(
        rect_end, rect_start,
        "moving caret to end must cause zero text layout shift"
    );
    assert!(x_end > x_mid, "caret overlay must reach end of line");
}
