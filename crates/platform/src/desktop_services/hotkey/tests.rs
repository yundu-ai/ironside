use crate::Modifiers;

use super::{
    GlobalHotkeyManager, GlobalHotkeySpec, MACOS_CMD_KEY, MACOS_CONTROL_KEY, MACOS_OPTION_KEY,
    MACOS_SHIFT_KEY, WIN_MOD_ALT, WIN_MOD_CONTROL, WIN_MOD_NOREPEAT, WIN_MOD_SHIFT, WIN_MOD_WIN,
    X11_MOD_ALT, X11_MOD_CONTROL, X11_MOD_META, X11_MOD_SHIFT, map_macos_keycode,
    map_macos_modifiers, map_windows_modifiers, map_windows_virtual_key, map_x11_keysym,
    map_x11_modifiers,
};

#[test]
fn hotkey_modifier_mappers_encode_all_three_desktop_os_bitmasks() {
    let all = Modifiers {
        shift: true,
        ctrl: true,
        alt: true,
        meta: true,
    };
    assert_eq!(
        map_windows_modifiers(all),
        WIN_MOD_NOREPEAT | WIN_MOD_ALT | WIN_MOD_CONTROL | WIN_MOD_SHIFT | WIN_MOD_WIN
    );
    assert_eq!(
        map_macos_modifiers(all),
        MACOS_CMD_KEY | MACOS_SHIFT_KEY | MACOS_OPTION_KEY | MACOS_CONTROL_KEY
    );
    assert_eq!(
        map_x11_modifiers(all),
        X11_MOD_SHIFT | X11_MOD_CONTROL | X11_MOD_ALT | X11_MOD_META
    );

    let none = Modifiers::default();
    assert_eq!(map_windows_modifiers(none), WIN_MOD_NOREPEAT);
    assert_eq!(map_macos_modifiers(none), 0);
    assert_eq!(map_x11_modifiers(none), 0);
}

#[test]
fn hotkey_keycode_mappers_handle_letters_digits_function_and_navigation_keys() {
    assert_eq!(map_windows_virtual_key("k"), Ok(0x4B));
    assert_eq!(map_windows_virtual_key("9"), Ok(0x39));
    assert_eq!(map_windows_virtual_key("Space"), Ok(0x20));
    assert_eq!(map_windows_virtual_key("F12"), Ok(0x7B));
    assert_eq!(map_windows_virtual_key("ArrowUp"), Ok(0x26));
    assert!(map_windows_virtual_key("").is_err());
    assert!(map_windows_virtual_key("F13").is_err());

    assert_eq!(map_macos_keycode("a"), Ok(0));
    assert_eq!(map_macos_keycode("K"), Ok(40));
    assert_eq!(map_macos_keycode("Space"), Ok(49));
    assert_eq!(map_macos_keycode("Return"), Ok(36));
    assert_eq!(map_macos_keycode("F1"), Ok(122));
    assert_eq!(map_macos_keycode("F12"), Ok(111));
    assert!(map_macos_keycode("UnknownKey").is_err());

    assert_eq!(map_x11_keysym("K"), Ok(u32::from(b'k')));
    assert_eq!(map_x11_keysym("0"), Ok(u32::from(b'0')));
    assert_eq!(map_x11_keysym("Escape"), Ok(0xff1b));
    assert_eq!(map_x11_keysym("F1"), Ok(0xffbe));
    assert_eq!(map_x11_keysym("F12"), Ok(0xffc9));
    assert!(map_x11_keysym(" ").is_err());
}

#[test]
fn global_hotkey_manager_in_memory_enforces_lifecycle_and_conflict_rules() {
    let mut mgr = GlobalHotkeyManager::in_memory();
    assert!(mgr.is_empty());

    let cmd_k = GlobalHotkeySpec::new(
        20,
        Modifiers {
            meta: true,
            ..Modifiers::default()
        },
        "k",
    );
    let ctrl_shift_p = GlobalHotkeySpec::new(
        10,
        Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::default()
        },
        "p",
    );

    mgr.register(cmd_k).expect("register cmd+k");
    mgr.register(ctrl_shift_p).expect("register ctrl+shift+p");
    assert_eq!(mgr.len(), 2);

    // Deterministic ascending ID order with normalized uppercase key names.
    let listed = mgr.list();
    assert_eq!(listed[0].id, 10);
    assert_eq!(listed[0].key, "P");
    assert_eq!(listed[1].id, 20);
    assert_eq!(listed[1].key, "K");

    // Duplicate ID rejected.
    assert!(
        mgr.register(GlobalHotkeySpec::new(10, Modifiers::default(), "F5"))
            .is_err()
    );
    // Duplicate (modifiers, key) binding rejected even with different ID.
    assert!(
        mgr.register(GlobalHotkeySpec::new(
            30,
            Modifiers {
                meta: true,
                ..Modifiers::default()
            },
            "K",
        ))
        .is_err()
    );
    // Unknown key rejected cleanly.
    assert!(
        mgr.register(GlobalHotkeySpec::new(40, Modifiers::default(), "NoSuchKey"))
            .is_err()
    );

    assert_eq!(mgr.unregister(999), Ok(false));
    assert_eq!(mgr.unregister(10), Ok(true));
    assert_eq!(mgr.len(), 1);
    assert_eq!(mgr.get(20).map(|s| s.key.as_str()), Some("K"));

    mgr.clear();
    assert!(mgr.is_empty());
    assert!(mgr.list().is_empty());
}
