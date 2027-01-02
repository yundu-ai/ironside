//! Diagnostic toolbar (`[Bounds]`, `[Theme]`, `[Snapshot]`), theme palette, and JSON snapshot
//! export helpers for the pure-native visual Inspector overlay.

use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::{Border, BorderStyle, Color, TextModifiers};
use serde_json::json;

use super::panel::{PANEL_PADDING, panel_rect};
use super::{InspectedNode, InspectorSnapshot};

/// Quick-action diagnostic buttons rendered in the Inspector header toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorToolbarAction {
    /// Toggles full-tree wireframe bounds overlay across all visible widgets.
    ToggleBounds,
    /// Toggles light/dark preview marker and Inspector panel palette.
    ToggleTheme,
    /// Exports the current [`InspectorSnapshot`] as JSON and updates the status bar.
    ExportSnapshot,
}

/// Visual state passed into the Inspector toolbar and panel renderer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InspectorViewOptions<'a> {
    pub wireframe_mode: bool,
    pub light_theme_preview: bool,
    pub status_message: Option<&'a str>,
}

/// Color palette adapting the Inspector HUD between dark and light preview modes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PanelPalette {
    pub panel_bg: Color,
    pub panel_border: Color,
    pub title: Color,
    pub accent: Color,
    pub text_primary: Color,
    pub text_muted: Color,
    pub text_semantic: Color,
    pub status_text: Color,
    pub divider: Color,
    pub diagram_bg: Color,
    pub diagram_border: Color,
    pub btn_bg: Color,
    pub btn_active_bg: Color,
    pub btn_border: Color,
    pub btn_active_border: Color,
    pub btn_text: Color,
    pub btn_active_text: Color,
}

impl PanelPalette {
    pub(crate) fn for_theme(light: bool) -> Self {
        if light {
            Self {
                panel_bg: Color::rgba(248, 250, 252, 242),
                panel_border: Color::rgba(37, 99, 235, 200),
                title: Color::rgb(29, 78, 216),
                accent: Color::rgb(3, 105, 161),
                text_primary: Color::rgb(15, 23, 42),
                text_muted: Color::rgb(71, 85, 105),
                text_semantic: Color::rgb(2, 132, 199),
                status_text: Color::rgb(21, 128, 61),
                divider: Color::rgba(203, 213, 225, 230),
                diagram_bg: Color::rgba(226, 232, 240, 220),
                diagram_border: Color::rgba(148, 163, 184, 230),
                btn_bg: Color::rgba(226, 232, 240, 235),
                btn_active_bg: Color::rgba(37, 99, 235, 230),
                btn_border: Color::rgba(148, 163, 184, 220),
                btn_active_border: Color::rgba(29, 78, 216, 245),
                btn_text: Color::rgb(30, 41, 59),
                btn_active_text: Color::rgb(248, 250, 252),
            }
        } else {
            Self {
                panel_bg: Color::rgba(15, 23, 42, 238),
                panel_border: Color::rgba(59, 130, 246, 190),
                title: Color::rgb(147, 197, 253),
                accent: Color::rgb(125, 211, 252),
                text_primary: Color::rgb(226, 232, 240),
                text_muted: Color::rgb(148, 163, 184),
                text_semantic: Color::rgb(186, 230, 253),
                status_text: Color::rgb(134, 239, 172),
                divider: Color::rgba(51, 65, 85, 220),
                diagram_bg: Color::rgba(30, 41, 59, 210),
                diagram_border: Color::rgba(71, 85, 105, 220),
                btn_bg: Color::rgba(30, 41, 59, 230),
                btn_active_bg: Color::rgba(37, 99, 235, 225),
                btn_border: Color::rgba(71, 85, 105, 220),
                btn_active_border: Color::rgba(147, 197, 253, 240),
                btn_text: Color::rgb(226, 232, 240),
                btn_active_text: Color::rgb(248, 250, 252),
            }
        }
    }
}

const TOOLBAR_TOP_OFFSET: f32 = 26.0;
const TOOLBAR_BUTTON_HEIGHT: f32 = 20.0;
const TOOLBAR_BUTTON_GAP: f32 = 6.0;

/// Computes the deterministic bounding rectangle for a quick-action button in the panel toolbar.
pub fn toolbar_button_rect(viewport: Size<f32>, action: InspectorToolbarAction) -> Rect<f32> {
    let panel = panel_rect(viewport);
    let inner_x = panel.x + PANEL_PADDING;
    let inner_w = (panel.width - PANEL_PADDING * 2.0).max(120.0);
    let btn_w = ((inner_w - TOOLBAR_BUTTON_GAP * 2.0) / 3.0).max(36.0);
    let y = panel.y + TOOLBAR_TOP_OFFSET;
    let idx = match action {
        InspectorToolbarAction::ToggleBounds => 0.0,
        InspectorToolbarAction::ToggleTheme => 1.0,
        InspectorToolbarAction::ExportSnapshot => 2.0,
    };
    let x = inner_x + idx * (btn_w + TOOLBAR_BUTTON_GAP);
    Rect::new(x, y, btn_w, TOOLBAR_BUTTON_HEIGHT)
}

/// Hit-tests `point` against the three Inspector header diagnostic toolbar buttons.
pub fn toolbar_hit_test(viewport: Size<f32>, point: Point<f32>) -> Option<InspectorToolbarAction> {
    [
        InspectorToolbarAction::ToggleBounds,
        InspectorToolbarAction::ToggleTheme,
        InspectorToolbarAction::ExportSnapshot,
    ]
    .into_iter()
    .find(|&action| toolbar_button_rect(viewport, action).contains(point))
}

/// Renders the `[Bounds]`, `[Theme]`, and `[Snapshot]` diagnostic buttons into `scene`.
pub(crate) fn draw_toolbar(
    viewport: Size<f32>,
    options: InspectorViewOptions<'_>,
    palette: &PanelPalette,
    scene: &mut RenderScene,
) {
    let buttons = [
        (
            InspectorToolbarAction::ToggleBounds,
            if options.wireframe_mode {
                "[Bounds:ON]"
            } else {
                "[Bounds]"
            },
            options.wireframe_mode,
        ),
        (
            InspectorToolbarAction::ToggleTheme,
            if options.light_theme_preview {
                "[Theme:L]"
            } else {
                "[Theme:D]"
            },
            options.light_theme_preview,
        ),
        (InspectorToolbarAction::ExportSnapshot, "[Snapshot]", false),
    ];

    for (action, label, active) in buttons {
        let rect = toolbar_button_rect(viewport, action);
        scene.add_draw_call(DrawCall::Rectangle {
            rect,
            color: if active {
                palette.btn_active_bg
            } else {
                palette.btn_bg
            },
            corner_radius: 4.0,
            border: Some(Border {
                width: 1.0,
                color: if active {
                    palette.btn_active_border
                } else {
                    palette.btn_border
                },
                style: BorderStyle::Solid,
            }),
        });
        scene.add_styled_text(
            Point::new(rect.x + 5.0, rect.y + 4.0),
            label,
            if active {
                palette.btn_active_text
            } else {
                palette.btn_text
            },
            10.0,
            if active {
                TextModifiers::BOLD
            } else {
                TextModifiers::NONE
            },
        );
    }
}

/// Computes the root-to-selected ancestor path label (e.g. `#1:Container > #3:demo/primary`).
pub fn selected_node_path(snapshot: &InspectorSnapshot) -> String {
    let Some(selected) = snapshot.selected.as_ref() else {
        return "<none>".to_string();
    };
    let Some(selected_idx) = snapshot
        .nodes
        .iter()
        .position(|n| n.widget_id == selected.widget_id)
    else {
        return format_node_segment(selected);
    };

    let mut segments = vec![format_node_segment(&snapshot.nodes[selected_idx])];
    let mut target_depth = snapshot.nodes[selected_idx].depth;
    for node in snapshot.nodes[..selected_idx].iter().rev() {
        if target_depth == 0 {
            break;
        }
        if node.depth == target_depth - 1 {
            segments.push(format_node_segment(node));
            target_depth = node.depth;
        }
    }
    segments.reverse();
    segments.join(" > ")
}

fn format_node_segment(node: &InspectedNode) -> String {
    if let Some(key) = node.semantic_key.as_deref() {
        format!("#{}:{}", node.widget_id.as_u64(), key)
    } else {
        format!("#{}:{}", node.widget_id.as_u64(), node.kind)
    }
}

/// Serializes an [`InspectorSnapshot`] together with active view modes into a JSON string.
pub fn serialize_snapshot_json(
    snapshot: &InspectorSnapshot,
    wireframe_mode: bool,
    light_theme_preview: bool,
) -> String {
    let selected_path = selected_node_path(snapshot);
    let nodes: Vec<serde_json::Value> = snapshot.nodes.iter().map(node_to_json).collect();
    let selected = snapshot.selected.as_ref().map(node_to_json);
    json!({
        "draw_call_count": snapshot.draw_call_count,
        "widget_count": snapshot.widget_count,
        "semantic_node_count": snapshot.semantic_node_count,
        "overlay_count": snapshot.overlay_count,
        "wireframe_mode": wireframe_mode,
        "theme_preview": if light_theme_preview { "light" } else { "dark" },
        "frame_stats": {
            "last_frame_ms": snapshot.frame_stats.last_frame_ms,
            "avg_frame_ms": snapshot.frame_stats.avg_frame_ms,
            "fps": snapshot.frame_stats.fps,
            "sample_count": snapshot.frame_stats.sample_count,
        },
        "selected_path": selected_path,
        "selected": selected,
        "nodes": nodes,
    })
    .to_string()
}

/// Formats the concise status-bar summary shown after exporting a snapshot.
pub fn format_snapshot_status(snapshot: &InspectorSnapshot) -> String {
    let path = selected_node_path(snapshot);
    format!("Snapshot: {} nodes | {path}", snapshot.widget_count)
}

fn node_to_json(node: &InspectedNode) -> serde_json::Value {
    json!({
        "widget_id": node.widget_id.as_u64(),
        "depth": node.depth,
        "kind": node.kind,
        "semantic_key": node.semantic_key,
        "role": node.role,
        "label": node.label,
        "state_summary": node.state_summary,
        "rect": {
            "x": node.rect.x,
            "y": node.rect.y,
            "width": node.rect.width,
            "height": node.rect.height,
        },
        "is_selected": node.is_selected,
        "is_hovered": node.is_hovered,
        "is_focused": node.is_focused,
    })
}
