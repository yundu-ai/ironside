use std::time::Duration;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::semantic::SemanticKey;
use ironside_core::types::WidgetId;
use ironside_engine::runtime::{Key, Modifiers as KeyModifiers, PointerButton};
use ironside_widget::ergonomics::comp;
use ironside_widget::{Button, StyledNode, col, text};

use super::{
    HIGHLIGHT_BORDER_COLOR, HIGHLIGHT_FILL_COLOR, InspectorToolbarAction, WIREFRAME_BORDER_COLOR,
    panel_rect, toolbar_button_rect,
};
use crate::DesktopApp;

struct SampleInspectorApp;

impl Component for SampleInspectorApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        col([
            text("Inspector Target Header").title_md(),
            comp(
                Button::new("Primary Action")
                    .semantic_key(SemanticKey::new("demo/primary_action").unwrap()),
            ),
            comp(
                Button::new("Secondary Action")
                    .semantic_key(SemanticKey::new("demo/secondary_action").unwrap()),
            ),
        ])
        .p(16.0)
        .gap(12.0)
    }
}

fn find_widget_by_semantic_key(app: &DesktopApp, target_key: &str) -> Option<WidgetId> {
    let tree = app.runtime().widget_tree()?;
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        if let Some(widget) = tree.get(id) {
            if widget
                .semantics()
                .is_some_and(|sem| sem.key.as_str() == target_key)
            {
                return Some(id);
            }
            stack.extend(widget.children().iter().copied());
        }
    }
    None
}

#[test]
fn inspector_overlay_emits_highlight_and_panel_draw_calls_and_leaves_zero_residue_when_closed() {
    let mut app = DesktopApp::new(SampleInspectorApp, Size::new(960.0, 640.0), 1.0);
    assert!(!app.inspector_overlay_enabled());

    let baseline_scene = app.build_scene().expect("baseline scene");
    let baseline_calls = baseline_scene.draw_calls.clone();
    assert!(!baseline_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Text { text, .. } if text.contains("IRONSIDE VISUAL INSPECTOR")
    )));

    // Enable inspector and record two frames for real-time frame timing stats.
    assert!(app.toggle_inspector_overlay());
    assert!(app.inspector_overlay_enabled());
    app.advance_time(Duration::from_millis(16));
    app.advance_time(Duration::from_millis(32));

    let primary_id = find_widget_by_semantic_key(&app, "demo/primary_action")
        .expect("demo/primary_action widget mounted");
    app.inspector_overlay_mut().select_widget(Some(primary_id));

    let inspected_scene = app.build_scene().expect("inspected scene");
    assert!(
        inspected_scene.draw_calls.len() > baseline_calls.len() + 6,
        "inspector must append highlight box, badge, and side panel draw calls"
    );

    // Verify semi-transparent blue content highlight + blue border stroke on the selected node.
    let expected_rect = app
        .layout()
        .geometry(primary_id)
        .expect("primary button geometry")
        .rect;
    assert!(
        inspected_scene.draw_calls.iter().any(|dc| matches!(
            dc,
            DrawCall::Rectangle {
                rect,
                color,
                border: Some(border),
                ..
            } if *rect == expected_rect
                && *color == HIGHLIGHT_FILL_COLOR
                && border.color == HIGHLIGHT_BORDER_COLOR
        )),
        "expected semi-transparent blue highlight box for selected widget"
    );

    // Verify HUD stats, semantic key, box-model geometry, and FPS text projection.
    let texts: Vec<&str> = inspected_scene
        .draw_calls
        .iter()
        .filter_map(|dc| match dc {
            DrawCall::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        texts
            .iter()
            .any(|t| t.contains("IRONSIDE VISUAL INSPECTOR"))
    );
    assert!(texts.iter().any(|t| t.contains("FPS: 62.5")));
    assert!(
        texts
            .iter()
            .any(|t| t.contains(&format!("DrawCalls: {}", baseline_calls.len())))
    );
    assert!(texts.iter().any(|t| t.contains("demo/primary_action")));
    assert!(texts.iter().any(|t| t.contains("Box: x=")));

    // Closing the inspector must leave zero residual DrawCalls.
    assert!(!app.toggle_inspector_overlay());
    assert!(!app.inspector_overlay_enabled());
    let closed_scene = app.build_scene().expect("closed scene");
    assert_eq!(
        closed_scene.draw_calls, baseline_calls,
        "disabling inspector must leave zero residual draw calls"
    );
}

#[test]
fn clicking_canvas_and_panel_tree_rows_updates_selected_node() {
    let mut app = DesktopApp::new(SampleInspectorApp, Size::new(960.0, 640.0), 1.0);
    app.set_inspector_overlay_enabled(true);

    let secondary_id = find_widget_by_semantic_key(&app, "demo/secondary_action")
        .expect("demo/secondary_action widget mounted");
    let secondary_rect = app
        .layout()
        .geometry(secondary_id)
        .expect("secondary geometry")
        .rect;

    // Clicking on the canvas widget updates the inspected selection.
    let cx = (secondary_rect.x + secondary_rect.width * 0.5) as f64;
    let cy = (secondary_rect.y + secondary_rect.height * 0.5) as f64;
    assert!(app.handle_physical_click(cx, cy, PointerButton::Left));
    let selected = app
        .inspector_snapshot()
        .selected
        .expect("selected node after canvas click");
    assert_eq!(selected.rect, secondary_rect);

    // Clicking row 0 in the right-hand Inspector tree panel selects the root node directly.
    let snap = app.inspector_snapshot();
    let root_id = snap.nodes[0].widget_id;
    let panel = panel_rect(app.logical_size());
    let row0_x = (panel.x + 24.0) as f64;
    let row0_y = (panel.y + 234.0) as f64;
    assert!(app.handle_physical_click(row0_x, row0_y, PointerButton::Left));
    assert_eq!(app.inspector_overlay().selected_widget(), Some(root_id));
}

#[cfg(feature = "gallery")]
#[test]
fn gallery_toolbar_inspector_button_toggles_visual_overlay_end_to_end() {
    use crate::gallery::GalleryApp;

    let gallery = GalleryApp::new();
    let mut app = DesktopApp::new(gallery.clone(), Size::new(1120.0, 760.0), 1.0);
    assert!(!app.inspector_overlay_enabled());

    let toggle_id = find_widget_by_semantic_key(&app, "gallery/toggle_inspector")
        .expect("gallery/toggle_inspector button mounted");
    let btn_rect = app
        .layout()
        .geometry(toggle_id)
        .expect("inspector toggle button geometry")
        .rect;
    let click_x = (btn_rect.x + btn_rect.width * 0.5) as f64;
    let click_y = (btn_rect.y + btn_rect.height * 0.5) as f64;

    // Click "Inspector" button -> visual overlay turns on automatically.
    assert!(app.handle_physical_click(click_x, click_y, PointerButton::Left));
    assert!(gallery.state.inspector_enabled.get());
    assert!(app.inspector_overlay_enabled());

    let active_scene = app.build_scene().expect("gallery scene with inspector");
    assert!(
        active_scene.draw_calls.iter().any(|dc| matches!(
            dc,
            DrawCall::Rectangle {
                color,
                border: Some(border),
                ..
            } if *color == HIGHLIGHT_FILL_COLOR && border.color == HIGHLIGHT_BORDER_COLOR
        )),
        "gallery with Inspector enabled must render blue highlight box"
    );
    assert!(active_scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Text { text, .. } if text.contains("IRONSIDE VISUAL INSPECTOR")
    )));

    // Click "Inspector: On" button again -> visual overlay turns off with zero HUD residue.
    let toggle_id_after = find_widget_by_semantic_key(&app, "gallery/toggle_inspector")
        .expect("gallery/toggle_inspector button still mounted");
    let btn_rect_after = app
        .layout()
        .geometry(toggle_id_after)
        .expect("inspector toggle button geometry after enable")
        .rect;
    let click_x2 = (btn_rect_after.x + btn_rect_after.width * 0.5) as f64;
    let click_y2 = (btn_rect_after.y + btn_rect_after.height * 0.5) as f64;
    assert!(app.handle_physical_click(click_x2, click_y2, PointerButton::Left));
    assert!(!gallery.state.inspector_enabled.get());
    assert!(!app.inspector_overlay_enabled());

    let off_scene = app.build_scene().expect("gallery scene with inspector off");
    assert!(!off_scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Text { text, .. } if text.contains("IRONSIDE VISUAL INSPECTOR")
    )));
    assert!(!off_scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Rectangle { color, .. } if *color == HIGHLIGHT_FILL_COLOR
    )));
}

#[test]
fn f12_toggles_inspector_and_toolbar_bounds_theme_snapshot_work_end_to_end() {
    let mut app = DesktopApp::new(SampleInspectorApp, Size::new(960.0, 640.0), 1.0);
    let baseline_calls = app.build_scene().expect("baseline scene").draw_calls;

    // 1. Global F12 shortcut opens the visual Inspector on any DesktopApp.
    assert!(app.handle_keyboard(Key::F(12), KeyModifiers::default()));
    assert!(app.inspector_overlay_enabled());

    let primary_id = find_widget_by_semantic_key(&app, "demo/primary_action")
        .expect("demo/primary_action widget mounted");
    app.inspector_overlay_mut().select_widget(Some(primary_id));

    // 2. Clicking [Bounds] enables full-tree wireframe mode and emits multiple node outlines.
    let bounds_btn = toolbar_button_rect(app.logical_size(), InspectorToolbarAction::ToggleBounds);
    assert!(app.handle_physical_click(
        (bounds_btn.x + bounds_btn.width * 0.5) as f64,
        (bounds_btn.y + bounds_btn.height * 0.5) as f64,
        PointerButton::Left,
    ));
    assert!(app.inspector_overlay().wireframe_mode());

    let wireframe_scene = app.build_scene().expect("wireframe scene");
    let wireframe_box_count = wireframe_scene
        .draw_calls
        .iter()
        .filter(|dc| {
            matches!(
                dc,
                DrawCall::Rectangle {
                    border: Some(border),
                    ..
                } if border.color == WIREFRAME_BORDER_COLOR
            )
        })
        .count();
    let expected_visible_nodes = app
        .inspector_snapshot()
        .nodes
        .iter()
        .filter(|n| n.rect.width > 0.0 && n.rect.height > 0.0)
        .count();
    assert!(
        expected_visible_nodes >= 3 && wireframe_box_count == expected_visible_nodes,
        "expected wireframe outline for every visible node (got {wireframe_box_count}, expected {expected_visible_nodes})"
    );

    // 3. Clicking [Theme] toggles the light/dark preview marker on the Inspector HUD.
    let theme_btn = toolbar_button_rect(app.logical_size(), InspectorToolbarAction::ToggleTheme);
    assert!(!app.inspector_overlay().light_theme_preview());
    assert!(app.handle_physical_click(
        (theme_btn.x + theme_btn.width * 0.5) as f64,
        (theme_btn.y + theme_btn.height * 0.5) as f64,
        PointerButton::Left,
    ));
    assert!(app.inspector_overlay().light_theme_preview());
    let light_scene = app.build_scene().expect("light preview scene");
    assert!(light_scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Text { text, .. } if text.contains("[LIGHT]")
    )));

    // 4. Clicking [Snapshot] exports complete JSON and projects node count & selected path.
    let snap_btn = toolbar_button_rect(app.logical_size(), InspectorToolbarAction::ExportSnapshot);
    assert!(app.handle_physical_click(
        (snap_btn.x + snap_btn.width * 0.5) as f64,
        (snap_btn.y + snap_btn.height * 0.5) as f64,
        PointerButton::Left,
    ));
    let raw_json = app
        .inspector_overlay()
        .last_snapshot_json()
        .expect("exported snapshot json");
    let parsed: serde_json::Value = serde_json::from_str(raw_json).expect("valid snapshot json");
    assert_eq!(parsed["wireframe_mode"], true);
    assert_eq!(parsed["theme_preview"], "light");
    let node_count = parsed["widget_count"].as_u64().expect("widget_count") as usize;
    assert_eq!(parsed["nodes"].as_array().unwrap().len(), node_count);
    assert!(
        parsed["selected_path"]
            .as_str()
            .unwrap()
            .contains("demo/primary_action"),
        "selected_path should include semantic key: {parsed}"
    );
    let status = app
        .inspector_overlay()
        .status_message()
        .expect("status bar message after snapshot");
    assert!(status.contains(&format!("Snapshot: {node_count} nodes")));
    assert!(status.contains("demo/primary_action"));

    // 5. Pressing F12 again closes the Inspector with strict zero DrawCall residue even when wireframe was ON.
    assert!(app.handle_keyboard(Key::F(12), KeyModifiers::default()));
    assert!(!app.inspector_overlay_enabled());
    let closed_scene = app.build_scene().expect("closed scene");
    assert_eq!(
        closed_scene.draw_calls, baseline_calls,
        "closing Inspector via F12 must leave zero residual draw calls"
    );
}
