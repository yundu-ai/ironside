mod markdown_and_editor;
mod table;

use ironside_core::component::{PointerButton, PointerEvent, PointerEventKind};
use ironside_core::geometry::Size;
use ironside_core::semantic::SemanticRole;
use ironside_core::style::CursorShape;
use ironside_core::types::WidgetId;
use ironside_core::viewport::{InputModality, ViewportClass, ViewportEnvironment};
use ironside_core::widget::WidgetTree;
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::signal;
use ironside_widget::{
    AdaptiveDestination, AdaptiveNavForm, AdaptiveScaffold, AdaptiveSheet, AdaptiveSheetMode,
    DockLayoutState, DockNode, DockPanelSpec, DockSplitAxis, DockWorkspace, text,
};

pub(crate) fn all_widget_ids(tree: &WidgetTree) -> Vec<WidgetId> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        out.push(id);
        if let Some(w) = tree.get(id) {
            stack.extend(w.children().iter().copied());
        }
    }
    out
}

#[test]
fn adaptive_scaffold_and_sheet_switch_across_all_four_viewports_and_enforce_44lp_touch_targets() {
    let dests = vec![
        AdaptiveDestination::new("inbox", "Inbox", "I"),
        AdaptiveDestination::new("tasks", "Tasks", "T"),
        AdaptiveDestination::new("settings", "Settings", "S"),
    ];

    for (w, modality, expected_form, expected_sheet, expected_key) in [
        (
            390.0,
            InputModality::Touch,
            AdaptiveNavForm::BottomBar,
            AdaptiveSheetMode::BottomSheet,
            "adaptive/bottom_bar",
        ),
        (
            720.0,
            InputModality::Touch,
            AdaptiveNavForm::NavigationRail,
            AdaptiveSheetMode::BottomSheet,
            "adaptive/nav_rail",
        ),
        (
            1024.0,
            InputModality::Pointer,
            AdaptiveNavForm::Sidebar,
            AdaptiveSheetMode::ModalDialog,
            "adaptive/sidebar",
        ),
        (
            1440.0,
            InputModality::Keyboard,
            AdaptiveNavForm::Sidebar,
            AdaptiveSheetMode::ModalDialog,
            "adaptive/sidebar",
        ),
    ] {
        let env = ViewportEnvironment::from_size(Size::new(w, 800.0), modality);
        assert_eq!(
            AdaptiveNavForm::for_viewport(env.viewport_class),
            expected_form
        );
        assert_eq!(AdaptiveSheetMode::for_environment(env), expected_sheet);

        let active = signal("inbox".to_string());
        let mut rt = Runtime::new();
        rt.mount(
            AdaptiveScaffold::new(dests.clone(), active, |id, _| text(format!("Page: {id}")))
                .environment(env)
                .auxiliary_pane(|id, _| text(format!("Detail: {id}"))),
        );
        let mut layout = LayoutTree::new();
        layout.sync_widget_tree(rt.widget_tree().unwrap());
        layout.compute(
            Constraints::tight(Size::new(w, 800.0)),
            &MonospaceTextMeasurer::default(),
        );

        let tree = rt.widget_tree().unwrap();
        let mut found_nav = false;
        let mut min_tab_dim = f32::INFINITY;
        for id in all_widget_ids(tree) {
            if let Some(sem) = tree.get(id).and_then(|w| w.semantics()) {
                if sem.key.as_str() == expected_key {
                    found_nav = true;
                }
                if sem.role == SemanticRole::Tab
                    && let Some(g) = layout.geometry(id)
                {
                    min_tab_dim = min_tab_dim.min(g.rect.width.min(g.rect.height));
                }
            }
        }
        assert!(found_nav, "expected `{expected_key}` at width {w}");
        if modality == InputModality::Touch {
            assert!(
                min_tab_dim >= 44.0,
                "Touch modality nav target {min_tab_dim}lp must be >= 44lp"
            );
        }

        // AdaptiveSheet switches between BottomSheet and ModalDialog cleanly.
        let open = signal(true);
        let mut s_rt = Runtime::new();
        s_rt.mount(AdaptiveSheet::new("Inspect", open, |_| text("Sheet content")).environment(env));
        let sheet_dbg = format!("{:?}", s_rt.widget_tree().unwrap());
        match expected_sheet {
            AdaptiveSheetMode::BottomSheet => assert!(sheet_dbg.contains("adaptive/bottom_sheet")),
            AdaptiveSheetMode::ModalDialog => assert!(sheet_dbg.contains("adaptive/modal_dialog")),
        }
    }
    assert_eq!(ViewportClass::from_width(1440.0), ViewportClass::Large);
}

fn find_split_ratio(node: &DockNode, target: &str) -> Option<f32> {
    match node {
        DockNode::Tabs { .. } => None,
        DockNode::Split {
            split_id,
            ratio,
            first,
            second,
            ..
        } => {
            if split_id == target {
                Some(*ratio)
            } else {
                find_split_ratio(first, target).or_else(|| find_split_ratio(second, target))
            }
        }
    }
}

#[test]
fn dock_workspace_split_handle_drag_resizes_horizontal_and_vertical_panes() {
    let measurer = MonospaceTextMeasurer::default();

    // 1. Horizontal split drag resize.
    let h_state = signal(DockLayoutState::new(DockNode::split(
        "main_h",
        DockSplitAxis::Horizontal,
        0.5,
        DockNode::tabs("left", vec![DockPanelSpec::new("files", "Files")]),
        DockNode::tabs("right", vec![DockPanelSpec::new("editor", "Editor")]),
    )));
    let last_cb = signal(Option::<(String, f32)>::None);

    let mut rt = Runtime::new();
    rt.mount(
        DockWorkspace::new(h_state, |id, _| text(format!("Panel {id}")))
            .on_split_resize(move |sid, r| last_cb.set(Some((sid.to_string(), r)))),
    );
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Constraints::tight(Size::new(800.0, 600.0)), &measurer);

    let tree = rt.widget_tree().unwrap();
    let handle_id = all_widget_ids(tree)
        .into_iter()
        .find(|&id| {
            tree.get(id)
                .and_then(|w| w.semantics())
                .is_some_and(|s| s.key.as_str() == "dock/split/main_h/handle")
        })
        .expect("horizontal split handle present");
    let handle_widget = tree.get(handle_id).unwrap();
    assert_eq!(
        handle_widget.semantics().unwrap().role,
        SemanticRole::Separator
    );
    assert_eq!(
        handle_widget.style().and_then(|s| s.cursor),
        Some(CursorShape::ColResize)
    );

    let split_container_id = handle_widget.parent().expect("split container parent");
    let split_children = tree.get(split_container_id).unwrap().children().to_vec();
    assert_eq!(split_children.len(), 3);
    let first_w_before = layout.geometry(split_children[0]).unwrap().rect.width;
    let second_w_before = layout.geometry(split_children[2]).unwrap().rect.width;
    assert!((first_w_before - second_w_before).abs() < 1.0);

    let handle_rect = layout.geometry(handle_id).unwrap().rect;
    let start_x = handle_rect.x + handle_rect.width * 0.5;
    let start_y = handle_rect.y + handle_rect.height * 0.5;
    let drag_dx = 158.8; // +0.20 of 794px usable width

    rt.dispatch_pointer_with_layout(
        &layout,
        Some(handle_id),
        PointerEvent::down(handle_id, (start_x, start_y), PointerButton::Left),
    )
    .unwrap();
    let mut move_ev =
        PointerEvent::down(handle_id, (start_x + drag_dx, start_y), PointerButton::Left);
    move_ev.kind = PointerEventKind::Move;
    rt.dispatch_pointer_with_layout(&layout, None, move_ev)
        .unwrap();
    let mut up_ev =
        PointerEvent::down(handle_id, (start_x + drag_dx, start_y), PointerButton::Left);
    up_ev.kind = PointerEventKind::Up;
    rt.dispatch_pointer_with_layout(&layout, None, up_ev)
        .unwrap();
    rt.update();

    let new_ratio = find_split_ratio(&h_state.get().root, "main_h").unwrap();
    assert!(
        (new_ratio - 0.70).abs() < 0.02,
        "expected horizontal split ratio ~0.70, got {new_ratio}"
    );
    assert!(
        last_cb
            .get()
            .is_some_and(|(sid, r)| sid == "main_h" && (r - new_ratio).abs() < 1e-4)
    );

    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Constraints::tight(Size::new(800.0, 600.0)), &measurer);
    let tree_after = rt.widget_tree().unwrap();
    let children_after = tree_after.get(split_container_id).unwrap().children();
    let first_w_after = layout.geometry(children_after[0]).unwrap().rect.width;
    let second_w_after = layout.geometry(children_after[2]).unwrap().rect.width;
    assert!(
        first_w_after > first_w_before + 140.0,
        "first pane width must grow after drag: {first_w_before} -> {first_w_after}"
    );
    assert!(
        second_w_after < second_w_before - 140.0,
        "second pane width must shrink after drag: {second_w_before} -> {second_w_after}"
    );

    // Extreme drag clamps ratio to [0.15, 0.85].
    let hr2 = layout.geometry(handle_id).unwrap().rect;
    let sx2 = hr2.x + hr2.width * 0.5;
    let sy2 = hr2.y + hr2.height * 0.5;
    rt.dispatch_pointer_with_layout(
        &layout,
        Some(handle_id),
        PointerEvent::down(handle_id, (sx2, sy2), PointerButton::Left),
    )
    .unwrap();
    let mut clamp_hi = PointerEvent::down(handle_id, (sx2 + 2000.0, sy2), PointerButton::Left);
    clamp_hi.kind = PointerEventKind::Move;
    rt.dispatch_pointer_with_layout(&layout, None, clamp_hi)
        .unwrap();
    assert!((find_split_ratio(&h_state.get().root, "main_h").unwrap() - 0.85).abs() < 1e-4);

    let mut clamp_lo = PointerEvent::down(handle_id, (sx2 - 2000.0, sy2), PointerButton::Left);
    clamp_lo.kind = PointerEventKind::Move;
    rt.dispatch_pointer_with_layout(&layout, None, clamp_lo)
        .unwrap();
    assert!((find_split_ratio(&h_state.get().root, "main_h").unwrap() - 0.15).abs() < 1e-4);

    let mut up2 = PointerEvent::down(handle_id, (sx2 - 2000.0, sy2), PointerButton::Left);
    up2.kind = PointerEventKind::Up;
    rt.dispatch_pointer_with_layout(&layout, None, up2).unwrap();

    // 2. Vertical split drag resize.
    let v_state = signal(DockLayoutState::new(DockNode::split(
        "main_v",
        DockSplitAxis::Vertical,
        0.5,
        DockNode::tabs("top", vec![DockPanelSpec::new("code", "Code")]),
        DockNode::tabs("bottom", vec![DockPanelSpec::new("term", "Terminal")]),
    )));
    let mut v_rt = Runtime::new();
    v_rt.mount(DockWorkspace::new(v_state, |id, _| {
        text(format!("Pane {id}"))
    }));
    let mut v_layout = LayoutTree::new();
    v_layout.sync_widget_tree(v_rt.widget_tree().unwrap());
    v_layout.compute(Constraints::tight(Size::new(800.0, 600.0)), &measurer);

    let v_tree = v_rt.widget_tree().unwrap();
    let v_handle_id = all_widget_ids(v_tree)
        .into_iter()
        .find(|&id| {
            v_tree
                .get(id)
                .and_then(|w| w.semantics())
                .is_some_and(|s| s.key.as_str() == "dock/split/main_v/handle")
        })
        .expect("vertical split handle present");
    assert_eq!(
        v_tree
            .get(v_handle_id)
            .unwrap()
            .style()
            .and_then(|s| s.cursor),
        Some(CursorShape::RowResize)
    );
    let v_container_id = v_tree.get(v_handle_id).unwrap().parent().unwrap();
    let v_children = v_tree.get(v_container_id).unwrap().children().to_vec();
    let top_h_before = v_layout.geometry(v_children[0]).unwrap().rect.height;
    let bot_h_before = v_layout.geometry(v_children[2]).unwrap().rect.height;

    let vhr = v_layout.geometry(v_handle_id).unwrap().rect;
    let vx = vhr.x + vhr.width * 0.5;
    let vy = vhr.y + vhr.height * 0.5;
    v_rt.dispatch_pointer_with_layout(
        &v_layout,
        Some(v_handle_id),
        PointerEvent::down(v_handle_id, (vx, vy), PointerButton::Left),
    )
    .unwrap();
    let mut v_move = PointerEvent::down(v_handle_id, (vx, vy + 118.8), PointerButton::Left);
    v_move.kind = PointerEventKind::Move;
    v_rt.dispatch_pointer_with_layout(&v_layout, None, v_move)
        .unwrap();
    let mut v_up = PointerEvent::down(v_handle_id, (vx, vy + 118.8), PointerButton::Left);
    v_up.kind = PointerEventKind::Up;
    v_rt.dispatch_pointer_with_layout(&v_layout, None, v_up)
        .unwrap();
    v_rt.update();

    let v_ratio = find_split_ratio(&v_state.get().root, "main_v").unwrap();
    assert!(
        (v_ratio - 0.70).abs() < 0.02,
        "expected vertical split ratio ~0.70, got {v_ratio}"
    );
    v_layout.sync_widget_tree(v_rt.widget_tree().unwrap());
    v_layout.compute(Constraints::tight(Size::new(800.0, 600.0)), &measurer);
    let v_children_after = v_rt
        .widget_tree()
        .unwrap()
        .get(v_container_id)
        .unwrap()
        .children();
    let top_h_after = v_layout.geometry(v_children_after[0]).unwrap().rect.height;
    let bot_h_after = v_layout.geometry(v_children_after[2]).unwrap().rect.height;
    assert!(top_h_after > top_h_before + 100.0);
    assert!(bot_h_after < bot_h_before - 100.0);
}
