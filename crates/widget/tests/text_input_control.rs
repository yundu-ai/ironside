use std::sync::Arc;

use ironside_core::component::{
    Clipboard, ClipboardText, Event, ImeEvent, ImeEventKind, Key, KeyboardEvent, Modifiers,
};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::text::TextEditor;
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::{Keymap, MemoryClipboard, Runtime};
use ironside_reactivity::signal;
use ironside_widget::{TextInput, TextInputMode};

fn send_key(rt: &mut Runtime, id: ironside_core::types::WidgetId, key: Key, modifiers: Modifiers) {
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: id,
        key,
        modifiers,
    }))
    .unwrap();
    rt.update();
}

#[test]
fn text_input_supports_navigation_selection_clipboard_undo_redo_and_ime() {
    let editor = signal(TextEditor::with_text("hello world"));
    let clip = Arc::new(MemoryClipboard::new());

    let mut rt = Runtime::new();
    let root_id = rt.mount(
        TextInput::new(editor)
            .keymap(Keymap::for_platform(false))
            .clipboard(clip.clone())
            .semantic_key(SemanticKey::new("form/url").unwrap())
            .label("URL"),
    );
    rt.set_focus(Some(root_id)).unwrap();
    rt.update();

    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    let ctrl_shift = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::default()
    };

    // Select word left ("world"), copy, cut, undo, redo, paste.
    send_key(&mut rt, root_id, Key::ArrowLeft, ctrl_shift);
    assert_eq!(editor.get().selected_text(), Some("world"));

    send_key(&mut rt, root_id, Key::Character("c".into()), ctrl);
    assert_eq!(clip.read_text(), ClipboardText::Ready(Some("world".into())));

    send_key(&mut rt, root_id, Key::Character("x".into()), ctrl);
    assert_eq!(editor.get().text, "hello ");

    send_key(&mut rt, root_id, Key::Character("z".into()), ctrl);
    assert_eq!(editor.get().text, "hello world");

    send_key(&mut rt, root_id, Key::Character("y".into()), ctrl);
    assert_eq!(editor.get().text, "hello ");

    send_key(&mut rt, root_id, Key::Character("v".into()), ctrl);
    assert_eq!(editor.get().text, "hello world");

    // IME Preedit renders underline rectangle; Commit inserts text and clears preedit.
    rt.dispatch_event(Event::Ime(ImeEvent {
        widget_id: root_id,
        kind: ImeEventKind::Preedit {
            text: "ni".into(),
            cursor: Some((0, 2)),
        },
    }))
    .unwrap();
    rt.update();

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(300.0, 100.0), &MonospaceTextMeasurer::default());
    let scene = SceneBuilder::build_for_runtime(&rt, &layout).unwrap();
    assert!(
        scene
            .draw_calls
            .iter()
            .enumerate()
            .any(|(idx, dc)| match dc {
                DrawCall::Text { text, .. } =>
                    text == "ni" && scene.text_modifiers_for(idx).underline,
                DrawCall::RichText { spans, .. } =>
                    spans.iter().any(|s| s.text == "ni" && s.style.underline),
                _ => false,
            })
    );

    rt.dispatch_event(Event::Ime(ImeEvent {
        widget_id: root_id,
        kind: ImeEventKind::Commit("你好".into()),
    }))
    .unwrap();
    rt.update();
    assert_eq!(editor.get().text, "hello world你好");
    assert_eq!(editor.get().preedit, None);
}

#[test]
fn password_mode_masks_display_and_blocks_copy_while_multiline_supports_newlines() {
    let pw_editor = signal(TextEditor::with_text("secret"));
    let clip = Arc::new(MemoryClipboard::new());
    let mut rt = Runtime::new();
    let pw_id = rt.mount(
        TextInput::new(pw_editor)
            .mode(TextInputMode::Password)
            .keymap(Keymap::for_platform(false))
            .clipboard(clip.clone())
            .semantic_key(SemanticKey::new("form/pass").unwrap()),
    );
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    send_key(&mut rt, pw_id, Key::Character("a".into()), ctrl);
    send_key(&mut rt, pw_id, Key::Character("c".into()), ctrl);
    assert_eq!(clip.read_text(), ClipboardText::Ready(None));
    assert_eq!(pw_editor.get().display_text(true), "••••••");

    // Multi-line mode: Shift+Enter inserts newline, ArrowUp moves to previous line, role is TextArea.
    let ml_editor = signal(TextEditor::with_text("line1"));
    let mut rt2 = Runtime::new();
    let ml_id = rt2.mount(
        TextInput::new(ml_editor)
            .mode(TextInputMode::MultiLine)
            .keymap(Keymap::for_platform(false))
            .semantic_key(SemanticKey::new("form/notes").unwrap()),
    );
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    send_key(&mut rt2, ml_id, Key::Enter, shift);
    send_key(
        &mut rt2,
        ml_id,
        Key::Character("ab".into()),
        Modifiers::default(),
    );
    assert_eq!(ml_editor.get().text, "line1\nab");

    send_key(&mut rt2, ml_id, Key::ArrowUp, Modifiers::default());
    assert_eq!(ml_editor.get().cursor_position, 2);

    let sem_tree = rt2
        .project_semantic_tree(SemanticKey::new("form").unwrap(), "Form")
        .unwrap()
        .unwrap();
    assert_eq!(
        sem_tree
            .get_by_key(&SemanticKey::new("form/notes").unwrap())
            .unwrap()
            .role,
        SemanticRole::TextArea
    );
}
