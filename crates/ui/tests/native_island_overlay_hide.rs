use ironside_core::component::{BuildContext, Component, OverlaySpec, WidgetNode};
use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::style::Style;
use ironside_core::widget::WidgetKind;
use ironside_platform::{
    MockNativeViewHost, NativeHostCall, NativeIslandManager, NativeTextInputState,
};
use ironside_reactivity::Signal;
use ironside_ui::desktop_host::DesktopApp;

struct IslandOverlayPage {
    show_modal: Signal<bool>,
    show_popover: Signal<bool>,
}

impl Component for IslandOverlayPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut children = vec![
            WidgetNode::placeholder("island-top").with_style(Style {
                width: Some(160.0),
                height: Some(32.0),
                ..Style::default()
            }),
            WidgetNode::placeholder("island-bottom").with_style(Style {
                width: Some(160.0),
                height: Some(32.0),
                ..Style::default()
            }),
        ];

        if self.show_modal.get() {
            children.push(WidgetNode::overlay(
                OverlaySpec::modal(),
                WidgetNode::container(vec![WidgetNode::text("Modal")]).with_style(Style {
                    width: Some(180.0),
                    height: Some(90.0),
                    ..Style::default()
                }),
            ));
        }

        if self.show_popover.get() {
            // Intersects only the first placeholder at (0..160, 0..32).
            children.push(WidgetNode::overlay(
                OverlaySpec::menu(Point::new(10.0, 10.0)),
                WidgetNode::container(vec![WidgetNode::text("Pop")]).with_style(Style {
                    width: Some(60.0),
                    height: Some(20.0),
                    ..Style::default()
                }),
            ));
        }

        WidgetNode::container(children).with_style(Style {
            width: Some(400.0),
            height: Some(300.0),
            ..Style::default()
        })
    }
}

fn collect_islands(app: &DesktopApp, text: &str) -> Vec<NativeTextInputState> {
    let Some(tree) = app.runtime().widget_tree() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(w) = tree.get(id) else { continue };
        if let WidgetKind::Placeholder { key } = w.kind()
            && key.starts_with("island-")
            && let Some(geom) = app.layout().geometry(id)
        {
            out.push(NativeTextInputState::new(id, geom.rect, text, ""));
        }
        for &c in w.children().iter().rev() {
            stack.push(c);
        }
    }
    out
}

#[test]
fn modal_and_intersecting_non_modal_overlays_hide_and_restore_native_islands_preserving_text() {
    let show_modal = Signal::new(false);
    let show_popover = Signal::new(false);

    let mut app = DesktopApp::new(
        IslandOverlayPage {
            show_modal: show_modal.clone(),
            show_popover: show_popover.clone(),
        },
        Size::new(400.0, 300.0),
        1.0,
    );
    let mut manager = NativeIslandManager::new(MockNativeViewHost::new());

    let islands = collect_islands(&app, "saved-draft");
    assert_eq!(islands.len(), 2);
    let first_id = islands[0].id;
    let second_id = islands[1].id;

    app.sync_native_islands(&mut manager, &islands);
    manager.on_native_focus(first_id);
    assert_eq!(manager.native_focused(), Some(first_id));
    manager.host_mut().clear_calls();

    // 1. Open modal overlay: focused native island blurs first (focus returns to Rust Runtime),
    //    both islands hide without being destroyed, and text content remains preserved.
    show_modal.set(true);
    app.flush_external_updates();
    assert!(app.has_modal_overlay());
    app.sync_native_islands(&mut manager, &islands);

    assert_eq!(manager.native_focused(), None);
    assert!(manager.should_route_keyboard_to_runtime());
    assert_eq!(manager.live_count(), 2);
    let calls = manager.host().calls();
    assert!(
        !calls
            .iter()
            .any(|c| matches!(c, NativeHostCall::Destroy { .. })),
        "hiding under modal overlay must not destroy native islands"
    );
    let blur_idx = calls
        .iter()
        .position(|c| matches!(c, NativeHostCall::Blur { id } if *id == first_id))
        .expect("focused island must blur before hiding");
    let hide_idx = calls
        .iter()
        .position(
            |c| matches!(c, NativeHostCall::SetVisible { id, visible: false } if *id == first_id),
        )
        .expect("first island must hide");
    assert!(blur_idx < hide_idx);
    assert!(calls.iter().any(|c| matches!(
        c,
        NativeHostCall::SetVisible { id, visible: false } if *id == second_id
    )));

    // 2. Close modal overlay: both islands restore visibility without recreating or re-writing text.
    manager.host_mut().clear_calls();
    show_modal.set(false);
    app.flush_external_updates();
    assert!(!app.has_modal_overlay());
    app.sync_native_islands(&mut manager, &islands);

    let restore_calls = manager.host().calls();
    assert!(restore_calls.iter().any(|c| matches!(
        c,
        NativeHostCall::SetVisible { id, visible: true } if *id == first_id
    )));
    assert!(restore_calls.iter().any(|c| matches!(
        c,
        NativeHostCall::SetVisible { id, visible: true } if *id == second_id
    )));
    assert!(!restore_calls.iter().any(|c| matches!(
        c,
        NativeHostCall::Create { .. } | NativeHostCall::UpdateText { .. }
    )));

    // 3. Open non-modal popover intersecting only the first island: only intersecting island hides.
    manager.host_mut().clear_calls();
    show_popover.set(true);
    app.flush_external_updates();
    let non_modal_rects = app.non_modal_overlay_rects();
    assert_eq!(non_modal_rects.len(), 1);
    let _ = Rect::new(0.0, 0.0, 0.0, 0.0);
    app.sync_native_islands(&mut manager, &islands);

    let pop_calls = manager.host().calls();
    assert!(pop_calls.iter().any(|c| matches!(
        c,
        NativeHostCall::SetVisible { id, visible: false } if *id == first_id
    )));
    assert!(
        !pop_calls.iter().any(|c| matches!(
            c,
            NativeHostCall::SetVisible { id, visible: false } if *id == second_id
        )),
        "non-intersecting island must stay visible under non-modal popover"
    );
}
