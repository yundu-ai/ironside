use ironside_core::component::{Event, Key, KeyboardEvent, Modifiers, WidgetNode};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_engine::runtime::{Runtime, project_widget_tree_to_semantic_tree};
use ironside_reactivity::Signal;
use ironside_widget::{CheckState, TabItem, Tabs, TreeNode, TreeState, TreeView};

#[test]
fn tabs_switch_with_keyboard_and_project_tab_semantics() {
    let active = Signal::new("general".to_string());
    let tabs = Tabs::new(
        vec![
            TabItem::new("general", "General", |_| WidgetNode::text("General body")),
            TabItem::new("network", "Network", |_| WidgetNode::text("Network body")),
            TabItem::new("proxy", "Proxy", |_| WidgetNode::text("Proxy body")),
        ],
        active.clone(),
    )
    .semantic_key(SemanticKey::new("settings/tabs").unwrap());

    let mut rt = Runtime::new();
    let root = rt.mount(tabs);

    let sem = project_widget_tree_to_semantic_tree(
        rt.widget_tree().unwrap(),
        SemanticKey::new("root").unwrap(),
        "root",
    )
    .unwrap();
    assert_eq!(
        sem.get_by_key(&SemanticKey::new("settings/tabs").unwrap())
            .unwrap()
            .role,
        SemanticRole::TabList
    );

    // ArrowRight switches General -> Network -> Proxy.
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::ArrowRight,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(active.get(), "network");

    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::End,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(active.get(), "proxy");

    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::ArrowLeft,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(active.get(), "network");
}

#[test]
fn tree_view_supports_expand_collapse_tri_state_check_and_keyboard_navigation() {
    let roots = vec![TreeNode::branch(
        "media",
        "Media Files",
        vec![
            TreeNode::leaf("video-1", "intro.mp4"),
            TreeNode::leaf("video-2", "chapter1.mp4"),
        ],
    )];

    let initial = TreeState {
        focused: Some("media".to_string()),
        ..TreeState::default()
    };
    let state = Signal::new(initial);

    let mut rt = Runtime::new();
    let tree_root = rt.mount(
        TreeView::new(roots.clone(), state.clone(), 24.0, 120.0)
            .width(300.0)
            .semantic_key(SemanticKey::new("grabber/tree").unwrap()),
    );

    // Collapsed initially -> only 1 visible row.
    assert_eq!(state.get().flatten_visible(&roots).len(), 1);

    // ArrowRight expands "media", ArrowDown focuses "video-1", Space checks only "video-1"
    // -> parent "media" becomes Indeterminate!
    for key in [
        Key::ArrowRight,
        Key::ArrowDown,
        Key::Character(" ".to_string()),
    ] {
        rt.dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: tree_root,
            key,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
        rt.update();
    }

    let snap = state.get();
    assert_eq!(snap.flatten_visible(&roots).len(), 3);
    assert_eq!(snap.focused.as_deref(), Some("video-1"));
    assert_eq!(snap.check_state(&roots, "video-1"), CheckState::Checked);
    assert_eq!(snap.check_state(&roots, "video-2"), CheckState::Unchecked);
    assert_eq!(snap.check_state(&roots, "media"), CheckState::Indeterminate);

    // ArrowDown -> "video-2", Space -> checks "video-2" -> parent "media" becomes Checked!
    for key in [Key::ArrowDown, Key::Character(" ".to_string())] {
        rt.dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: tree_root,
            key,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
        rt.update();
    }
    assert_eq!(
        state.get().check_state(&roots, "media"),
        CheckState::Checked
    );

    // ArrowLeft from leaf moves focus to parent "media"; Space unchecks all descendants.
    for key in [Key::ArrowLeft, Key::Character(" ".to_string())] {
        rt.dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: tree_root,
            key,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
        rt.update();
    }
    let final_snap = state.get();
    assert_eq!(final_snap.focused.as_deref(), Some("media"));
    assert_eq!(
        final_snap.check_state(&roots, "media"),
        CheckState::Unchecked
    );
    assert_eq!(
        final_snap.check_state(&roots, "video-1"),
        CheckState::Unchecked
    );
    assert_eq!(
        final_snap.check_state(&roots, "video-2"),
        CheckState::Unchecked
    );

    // ArrowLeft on expanded branch collapses it back to 1 row.
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: tree_root,
        key: Key::ArrowLeft,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(state.get().flatten_visible(&roots).len(), 1);
}
