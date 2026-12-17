use std::sync::Arc;

use ironside_core::component::{Clipboard, ClipboardText, Key, Modifiers};
use ironside_engine::runtime::{EditCommand, Keymap, MemoryClipboard, Runtime};

#[test]
fn memory_clipboard_reads_writes_and_injects_into_runtime() {
    let clip = Arc::new(MemoryClipboard::new());
    assert_eq!(clip.read_text(), ClipboardText::Ready(None));

    clip.write_text("https://ironside.rs/download.iso");
    assert_eq!(
        clip.read_text(),
        ClipboardText::Ready(Some("https://ironside.rs/download.iso".into()))
    );

    let mut rt = Runtime::new();
    rt.set_clipboard(clip.clone());
    assert_eq!(
        rt.clipboard().read_text(),
        ClipboardText::Ready(Some("https://ironside.rs/download.iso".into()))
    );

    struct DeferredClipboard;
    impl Clipboard for DeferredClipboard {
        fn read_text(&self) -> ClipboardText {
            ClipboardText::Deferred
        }
        fn write_text(&self, _text: &str) {}
    }
    rt.set_clipboard(Arc::new(DeferredClipboard));
    assert_eq!(rt.clipboard().read_text(), ClipboardText::Deferred);
}

#[test]
fn keymap_resolves_macos_and_non_macos_shortcuts_and_supports_overrides() {
    let mac = Keymap::for_platform(true);
    let linux = Keymap::for_platform(false);

    let cmd = Modifiers {
        meta: true,
        ..Modifiers::default()
    };
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    let cmd_shift = Modifiers {
        meta: true,
        shift: true,
        ..Modifiers::default()
    };
    let ctrl_shift = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::default()
    };
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };

    assert!(cmd.primary_for(true));
    assert!(!cmd.primary_for(false));
    assert!(ctrl.primary_for(false));
    assert!(!ctrl.primary_for(true));

    // macOS uses Cmd (meta) for primary editing shortcuts and Alt for word movement.
    assert_eq!(
        mac.resolve(&Key::Character("a".into()), cmd),
        Some(EditCommand::SelectAll)
    );
    assert_eq!(
        mac.resolve(&Key::Character("c".into()), cmd),
        Some(EditCommand::Copy)
    );
    assert_eq!(
        mac.resolve(&Key::Character("x".into()), cmd),
        Some(EditCommand::Cut)
    );
    assert_eq!(
        mac.resolve(&Key::Character("v".into()), cmd),
        Some(EditCommand::Paste)
    );
    assert_eq!(
        mac.resolve(&Key::Character("z".into()), cmd),
        Some(EditCommand::Undo)
    );
    assert_eq!(
        mac.resolve(&Key::Character("z".into()), cmd_shift),
        Some(EditCommand::Redo)
    );
    assert_eq!(
        mac.resolve(&Key::ArrowLeft, alt),
        Some(EditCommand::MoveWordLeft)
    );
    assert_eq!(
        mac.resolve(&Key::ArrowLeft, cmd),
        Some(EditCommand::MoveLineStart)
    );
    assert_eq!(
        mac.resolve(&Key::ArrowRight, cmd),
        Some(EditCommand::MoveLineEnd)
    );
    assert_eq!(mac.resolve(&Key::Character("c".into()), ctrl), None);

    // Linux/Windows use Ctrl for primary editing shortcuts and Ctrl for word movement.
    assert_eq!(
        linux.resolve(&Key::Character("a".into()), ctrl),
        Some(EditCommand::SelectAll)
    );
    assert_eq!(
        linux.resolve(&Key::Character("c".into()), ctrl),
        Some(EditCommand::Copy)
    );
    assert_eq!(
        linux.resolve(&Key::Character("x".into()), ctrl),
        Some(EditCommand::Cut)
    );
    assert_eq!(
        linux.resolve(&Key::Character("v".into()), ctrl),
        Some(EditCommand::Paste)
    );
    assert_eq!(
        linux.resolve(&Key::Character("z".into()), ctrl),
        Some(EditCommand::Undo)
    );
    assert_eq!(
        linux.resolve(&Key::Character("y".into()), ctrl),
        Some(EditCommand::Redo)
    );
    assert_eq!(
        linux.resolve(&Key::Character("z".into()), ctrl_shift),
        Some(EditCommand::Redo)
    );
    assert_eq!(
        linux.resolve(&Key::ArrowLeft, ctrl),
        Some(EditCommand::MoveWordLeft)
    );
    assert_eq!(
        linux.resolve(&Key::Home, Modifiers::default()),
        Some(EditCommand::MoveLineStart)
    );
    assert_eq!(
        linux.resolve(&Key::End, Modifiers::default()),
        Some(EditCommand::MoveLineEnd)
    );
    assert_eq!(linux.resolve(&Key::Character("c".into()), cmd), None);

    // Application override
    let mut custom = Keymap::for_platform(false);
    custom.bind(Key::F(2), Modifiers::default(), EditCommand::SelectAll);
    assert_eq!(
        custom.resolve(&Key::F(2), Modifiers::default()),
        Some(EditCommand::SelectAll)
    );
    custom.unbind(&Key::F(2), Modifiers::default());
    assert_eq!(custom.resolve(&Key::F(2), Modifiers::default()), None);
}
