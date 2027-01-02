use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use ironside_core::component::{Key, Modifiers, OverlaySpec, WidgetNode};
use ironside_core::geometry::{Point, Size};
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::ImageId;
use ironside_core::semantic::{SemanticKey, SemanticRole, VectorGraphicData};
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{
    Accordion, AccordionSection, Badge, Card, ComboBox, Dialog, Divider, DropdownMenu, MenuItem,
    NavigationStack, Popover, RouteEntry, RouterView, SelectOption, Spinner, SplitDirection,
    SplitPane, ToastHost, ToastItem, ToastQueue, Tone, Tooltip, UiTestHarness, ui,
};

#[test]
fn dialog_tooltip_popover_and_dropdown_menu_manage_overlays_and_dismiss() {
    let dialog_open = Signal::new(true);
    let closed_count = Rc::new(RefCell::new(0usize));
    let closed_cb = Rc::clone(&closed_count);

    let mut h = UiTestHarness::mount(
        Dialog::new(dialog_open, "Confirm Delete", |_| {
            WidgetNode::text("Proceed?")
        })
        .semantic_key(SemanticKey::new("dlg/confirm").unwrap())
        .on_close(move || *closed_cb.borrow_mut() += 1),
        Size::new(500.0, 300.0),
    );
    assert_eq!(h.runtime().overlay_stack().len(), 1);
    let sem = h.semantic_tree().unwrap();
    assert_eq!(
        sem.get_by_key(&SemanticKey::new("dlg/confirm").unwrap())
            .unwrap()
            .role,
        SemanticRole::Dialog
    );
    h.press_key(Key::Escape, Modifiers::default()).unwrap();
    assert!(!dialog_open.get());
    assert_eq!(*closed_count.borrow(), 1);
    assert!(h.runtime().overlay_stack().is_empty());

    // Tooltip
    let tip_vis = Signal::new(true);
    let h_tip = UiTestHarness::mount(
        Tooltip::new("Helpful hint", |_| WidgetNode::text("Hover me"))
            .visible_signal(tip_vis)
            .semantic_key(SemanticKey::new("tip/hint").unwrap()),
        Size::new(300.0, 100.0),
    );
    assert!(
        h_tip
            .rendered_texts()
            .iter()
            .any(|t| t.contains("Helpful hint"))
    );

    // Popover
    let pop_open = Signal::new(true);
    let mut h_pop = UiTestHarness::mount(
        Popover::new(
            pop_open,
            |_| WidgetNode::text("Trigger"),
            |_| WidgetNode::text("Popover body"),
        )
        .semantic_key(SemanticKey::new("pop/info").unwrap()),
        Size::new(300.0, 200.0),
    );
    assert_eq!(h_pop.runtime().overlay_stack().len(), 1);
    h_pop.press_key(Key::Escape, Modifiers::default()).unwrap();
    assert!(!pop_open.get());

    // DropdownMenu keyboard navigation & Enter select
    let menu_open = Signal::new(true);
    let picked = Rc::new(RefCell::new(String::new()));
    let picked_cb = Rc::clone(&picked);
    let mut h_menu = UiTestHarness::mount(
        DropdownMenu::new(
            menu_open,
            vec![
                MenuItem::new("copy", "Copy"),
                MenuItem::new("paste", "Paste"),
            ],
        )
        .anchor_point(Point::new(20.0, 20.0))
        .on_select(move |id| *picked_cb.borrow_mut() = id)
        .semantic_key(SemanticKey::new("menu/edit").unwrap()),
        Size::new(300.0, 200.0),
    );
    h_menu.press_key(Key::Tab, Modifiers::default()).unwrap();
    h_menu
        .press_key(Key::ArrowDown, Modifiers::default())
        .unwrap();
    h_menu.press_key(Key::Enter, Modifiers::default()).unwrap();
    assert_eq!(picked.borrow().as_str(), "paste");
    assert!(!menu_open.get());
}

#[test]
fn toast_split_pane_accordion_combobox_and_router_work_end_to_end() {
    // ToastQueue & ToastHost
    let queue = ToastQueue::new();
    queue.push(ToastItem::new("t1", "Saved!", Tone::Success));
    let mut h_toast = UiTestHarness::mount(
        ToastHost::new(queue.clone()).semantic_key(SemanticKey::new("toasts").unwrap()),
        Size::new(300.0, 120.0),
    );
    assert!(h_toast.rendered_texts().iter().any(|t| t == "Saved!"));
    queue.dismiss("t1");
    h_toast.update();
    assert!(queue.is_empty());

    // SplitPane keyboard resize
    let ratio = Signal::new(0.5_f32);
    let mut h_split = UiTestHarness::mount(
        SplitPane::new(
            SplitDirection::Horizontal,
            ratio,
            400.0,
            |_| {
                WidgetNode::component(
                    Card::new(|_| WidgetNode::component(Badge::new("Left").tone(Tone::Info)))
                        .title("Pane A"),
                )
            },
            |_| {
                WidgetNode::container(vec![
                    WidgetNode::component(Divider::horizontal()),
                    WidgetNode::component(Spinner::new(0.2)),
                ])
            },
        ),
        Size::new(400.0, 200.0),
    );
    h_split.press_key(Key::Tab, Modifiers::default()).unwrap();
    h_split
        .press_key(Key::ArrowRight, Modifiers::default())
        .unwrap();
    assert!((ratio.get() - 0.55).abs() < 1e-4);

    // Accordion toggle
    let open_ids = Signal::new(BTreeSet::new());
    let mut h_acc = UiTestHarness::mount(
        Accordion::new(
            vec![
                AccordionSection::new("s1", "General", |_| WidgetNode::text("General Body")),
                AccordionSection::new("s2", "Advanced", |_| WidgetNode::text("Advanced Body")),
            ],
            open_ids,
        )
        .allow_multiple(false),
        Size::new(300.0, 200.0),
    );
    assert!(!h_acc.rendered_texts().iter().any(|t| t == "General Body"));
    h_acc.press_key(Key::Tab, Modifiers::default()).unwrap();
    h_acc.press_key(Key::Space, Modifiers::default()).unwrap();
    assert!(open_ids.get().contains("s1"));
    assert!(h_acc.rendered_texts().iter().any(|t| t == "General Body"));

    // ComboBox filtering + selection
    let selected = Signal::new(String::new());
    let query = Signal::new(TextEditor::with_text("ru"));
    let open = Signal::new(true);
    let mut h_combo = UiTestHarness::mount(
        ComboBox::new(
            vec![
                SelectOption::new("rs", "Rust"),
                SelectOption::new("go", "Go"),
            ],
            selected,
        )
        .query_signal(query)
        .open_signal(open),
        Size::new(300.0, 200.0),
    );
    assert!(h_combo.rendered_texts().iter().any(|t| t == "Rust"));
    assert!(!h_combo.rendered_texts().iter().any(|t| t == "Go"));
    h_combo.press_key(Key::Tab, Modifiers::default()).unwrap();
    h_combo.press_key(Key::Enter, Modifiers::default()).unwrap();
    assert_eq!(selected.get(), "rs");
    assert!(!open.get());

    // NavigationStack & RouterView
    let nav = NavigationStack::new(RouteEntry::new("/", "Home"));
    let mut h_nav = UiTestHarness::mount(
        RouterView::new(nav.clone(), |route, _stack, _ctx| {
            WidgetNode::text(format!("Page: {}", route.path))
        }),
        Size::new(400.0, 200.0),
    );
    assert!(h_nav.rendered_texts().iter().any(|t| t == "Page: /"));
    nav.push(RouteEntry::new("/settings", "Settings").with_param("tab", "network"));
    h_nav.update();
    assert!(
        h_nav
            .rendered_texts()
            .iter()
            .any(|t| t == "Page: /settings")
    );
    assert!(nav.can_go_back());
    nav.pop();
    h_nav.update();
    assert!(h_nav.rendered_texts().iter().any(|t| t == "Page: /"));
}

#[test]
fn ui_macro_supports_image_rich_text_vector_overlay_if_let_and_match() {
    let maybe_title = Some("Loaded");
    let status = 2u8;
    let vg = Arc::new(VectorGraphicData {
        title: "icon".into(),
        description: None,
        view_box: [0.0, 0.0, 16.0, 16.0],
        primitives: Vec::new(),
    });

    let node = ui! {
        container {
            if let Some(t) = maybe_title {
                text(t)
            }
            match status {
                1 => text("One"),
                2 => {
                    rich_text(vec![TextSpan::plain("Two")])
                    image(ImageId::new(9), "thumb")
                    vector_graphic(vg.clone())
                }
                _ => empty
            }
            overlay(OverlaySpec::popover()) {
                text("Floating")
            }
        }
    };

    assert!(matches!(node, WidgetNode::Container { ref children, .. } if children.len() == 5));
}
