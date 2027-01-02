//! Pure-native vector rendering and hit-testing for the visual layout Inspector overlay.

use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::{Border, BorderStyle, Color, TextModifiers};
use ironside_core::types::WidgetId;

use super::toolbar::{InspectorViewOptions, PanelPalette, draw_toolbar};
use super::{InspectedNode, InspectorSnapshot};

/// Semi-transparent blue fill used for the selected node content box highlight.
pub const HIGHLIGHT_FILL_COLOR: Color = Color::rgba(59, 130, 246, 56);
/// Crisp blue outline used for the selected node border stroke.
pub const HIGHLIGHT_BORDER_COLOR: Color = Color::rgba(37, 99, 235, 245);
/// Subtle cyan fill for hovered (non-selected) node outlines.
pub const HOVER_FILL_COLOR: Color = Color::rgba(56, 189, 248, 24);
/// Subtle cyan outline for hovered (non-selected) node outlines.
pub const HOVER_BORDER_COLOR: Color = Color::rgba(56, 189, 248, 200);
/// High-contrast amber outline used across all visible widgets in full-tree wireframe mode.
pub const WIREFRAME_BORDER_COLOR: Color = Color::rgba(249, 115, 22, 185);

const PANEL_MARGIN: f32 = 10.0;
const PANEL_TOP_CLEARANCE: f32 = 64.0;
pub(crate) const PANEL_PADDING: f32 = 10.0;
const TREE_ROW_HEIGHT: f32 = 18.0;
const HEADER_AND_DETAILS_HEIGHT: f32 = 228.0;

/// Computes the right-docked Inspector side panel rectangle inside `viewport`.
///
/// Leaves clearance for top application toolbars on standard viewports so toolbar toggles
/// (such as the gallery `"Inspector"` button) remain unobstructed.
pub fn panel_rect(viewport: Size<f32>) -> Rect<f32> {
    let width = (viewport.width * 0.32).clamp(240.0, 320.0);
    let max_width = (viewport.width - PANEL_MARGIN * 2.0).max(160.0);
    let final_w = width.min(max_width);
    let top = if viewport.height >= 420.0 {
        PANEL_TOP_CLEARANCE
    } else {
        PANEL_MARGIN
    };
    let height = (viewport.height - top - PANEL_MARGIN).max(180.0);
    let x = (viewport.width - final_w - PANEL_MARGIN).max(PANEL_MARGIN);
    Rect::new(x, top, final_w, height)
}

/// Returns the tree node [`WidgetId`] under `point` if the click landed on a visible tree row.
pub fn tree_row_hit_test(
    snapshot: &InspectorSnapshot,
    viewport: Size<f32>,
    point: Point<f32>,
) -> Option<WidgetId> {
    let panel = panel_rect(viewport);
    if !panel.contains(point) {
        return None;
    }
    let tree_top = panel.y + HEADER_AND_DETAILS_HEIGHT;
    let tree_bottom = panel.y + panel.height - PANEL_PADDING;
    if point.y < tree_top || point.y >= tree_bottom {
        return None;
    }
    let row_index = ((point.y - tree_top) / TREE_ROW_HEIGHT).floor() as usize;
    snapshot.nodes.get(row_index).map(|node| node.widget_id)
}

/// Draws optional full-tree wireframe outlines, hovered/selected widget box-model highlight
/// overlays, and dimension pill badges.
pub fn draw_highlight_overlay(
    snapshot: &InspectorSnapshot,
    viewport: Size<f32>,
    wireframe_mode: bool,
    scene: &mut RenderScene,
) {
    if wireframe_mode {
        for node in &snapshot.nodes {
            if node.rect.width > 0.0 && node.rect.height > 0.0 {
                scene.add_draw_call(DrawCall::Rectangle {
                    rect: node.rect,
                    color: Color::rgba(249, 115, 22, 12),
                    corner_radius: 0.0,
                    border: Some(Border {
                        width: 1.0,
                        color: WIREFRAME_BORDER_COLOR,
                        style: BorderStyle::Solid,
                    }),
                });
            }
        }
    }
    if let Some(hovered) = snapshot
        .nodes
        .iter()
        .find(|n| n.is_hovered && !n.is_selected && n.rect.width > 0.0 && n.rect.height > 0.0)
    {
        scene.add_draw_call(DrawCall::Rectangle {
            rect: hovered.rect,
            color: HOVER_FILL_COLOR,
            corner_radius: 1.0,
            border: Some(Border {
                width: 1.0,
                color: HOVER_BORDER_COLOR,
                style: BorderStyle::Dashed,
            }),
        });
    }

    let Some(selected) = snapshot.selected.as_ref() else {
        return;
    };
    let rect = selected.rect;
    if rect.width <= 0.0 && rect.height <= 0.0 {
        return;
    }

    // Selected node semi-transparent blue content box + solid blue border stroke.
    scene.add_draw_call(DrawCall::Rectangle {
        rect,
        color: HIGHLIGHT_FILL_COLOR,
        corner_radius: 2.0,
        border: Some(Border {
            width: 2.0,
            color: HIGHLIGHT_BORDER_COLOR,
            style: BorderStyle::Solid,
        }),
    });

    // Dimension & semantic badge pill positioned above (or below if near top edge) the highlight.
    let tag = if let Some(key) = selected.semantic_key.as_deref() {
        format!(
            "{key}  {:.0}x{:.0} ({:.0},{:.0})",
            rect.width, rect.height, rect.x, rect.y
        )
    } else {
        format!(
            "#{}  {:.0}x{:.0} ({:.0},{:.0})",
            selected.widget_id.as_u64(),
            rect.width,
            rect.height,
            rect.x,
            rect.y
        )
    };
    let pill_w = ((tag.chars().count() as f32) * 6.4 + 14.0).clamp(96.0, 300.0);
    let pill_h = 20.0;
    let pill_x = rect.x.clamp(4.0, (viewport.width - pill_w - 4.0).max(4.0));
    let pill_y = if rect.y >= pill_h + 4.0 {
        rect.y - pill_h - 3.0
    } else {
        (rect.y + rect.height + 3.0).min((viewport.height - pill_h - 4.0).max(4.0))
    };

    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(pill_x, pill_y, pill_w, pill_h),
        color: Color::rgba(30, 64, 175, 242),
        corner_radius: 4.0,
        border: Some(Border {
            width: 1.0,
            color: Color::rgba(147, 197, 253, 220),
            style: BorderStyle::Solid,
        }),
    });
    scene.add_styled_text(
        Point::new(pill_x + 6.0, pill_y + 4.0),
        truncate_label(&tag, 44),
        Color::rgb(248, 250, 252),
        11.0,
        TextModifiers::BOLD,
    );
}

/// Draws the right-docked visual Inspector HUD panel (toolbar, status bar, frame stats,
/// selected box model, layout tree).
pub fn draw_inspector_panel(
    snapshot: &InspectorSnapshot,
    viewport: Size<f32>,
    options: InspectorViewOptions<'_>,
    scene: &mut RenderScene,
) {
    let panel = panel_rect(viewport);
    let palette = PanelPalette::for_theme(options.light_theme_preview);
    scene.add_draw_call(DrawCall::Rectangle {
        rect: panel,
        color: palette.panel_bg,
        corner_radius: 8.0,
        border: Some(Border {
            width: 1.0,
            color: palette.panel_border,
            style: BorderStyle::Solid,
        }),
    });

    let inner_x = panel.x + PANEL_PADDING;
    let inner_w = (panel.width - PANEL_PADDING * 2.0).max(120.0);
    let mut y = panel.y + PANEL_PADDING;

    // Header
    let theme_tag = if options.light_theme_preview {
        "LIGHT"
    } else {
        "DARK"
    };
    scene.add_styled_text(
        Point::new(inner_x, y),
        format!("IRONSIDE VISUAL INSPECTOR [{theme_tag}]"),
        palette.title,
        11.5,
        TextModifiers::BOLD,
    );

    // Quick diagnostic toolbar: [Bounds] [Theme] [Snapshot]
    draw_toolbar(viewport, options, &palette, scene);
    y += 40.0;

    // Status bar line (shows toolbar feedback or snapshot summary)
    let status_text = options
        .status_message
        .unwrap_or("F12 toggle | Click widget or toolbar");
    scene.add_styled_text(
        Point::new(inner_x, y),
        truncate_label(status_text, 44),
        palette.status_text,
        10.0,
        TextModifiers::NONE,
    );
    y += 14.0;

    // Frame & scene metrics bar
    let stats_line1 = format!(
        "FPS: {:.1} | Frame: {:.2}ms (avg {:.2}ms)",
        snapshot.frame_stats.fps,
        snapshot.frame_stats.last_frame_ms,
        snapshot.frame_stats.avg_frame_ms
    );
    let stats_line2 = format!(
        "DrawCalls: {} | Widgets: {} | Semantics: {}",
        snapshot.draw_call_count, snapshot.widget_count, snapshot.semantic_node_count
    );
    scene.add_styled_text(
        Point::new(inner_x, y),
        stats_line1,
        palette.accent,
        10.5,
        TextModifiers::NONE,
    );
    y += 14.0;
    scene.add_styled_text(
        Point::new(inner_x, y),
        stats_line2,
        palette.text_primary,
        10.5,
        TextModifiers::NONE,
    );
    y += 14.0;

    // Divider
    draw_divider(scene, inner_x, y, inner_w, palette.divider);
    y += 5.0;

    // Selected node details + box model mini diagram
    y = draw_selected_details(
        snapshot.selected.as_ref(),
        inner_x,
        y,
        inner_w,
        &palette,
        scene,
    );

    // Tree section header
    draw_divider(scene, inner_x, y, inner_w, palette.divider);
    y += 5.0;
    scene.add_styled_text(
        Point::new(inner_x, y),
        format!("Layout & Semantic Tree ({} nodes)", snapshot.nodes.len()),
        palette.text_muted,
        10.5,
        TextModifiers::BOLD,
    );

    // Tree rows anchored at deterministic `panel.y + HEADER_AND_DETAILS_HEIGHT` for click hit-test.
    let tree_top = panel.y + HEADER_AND_DETAILS_HEIGHT;
    let available_h = (panel.y + panel.height - PANEL_PADDING - tree_top).max(0.0);
    let max_rows = (available_h / TREE_ROW_HEIGHT).floor() as usize;
    let visible_count = snapshot.nodes.len().min(max_rows);

    for (idx, node) in snapshot.nodes.iter().take(visible_count).enumerate() {
        let row_y = tree_top + (idx as f32) * TREE_ROW_HEIGHT;
        if node.is_selected {
            scene.add_draw_call(DrawCall::Rectangle {
                rect: Rect::new(inner_x - 4.0, row_y, inner_w + 8.0, TREE_ROW_HEIGHT - 1.0),
                color: Color::rgba(37, 99, 235, 110),
                corner_radius: 3.0,
                border: None,
            });
        } else if node.is_hovered {
            scene.add_draw_call(DrawCall::Rectangle {
                rect: Rect::new(inner_x - 4.0, row_y, inner_w + 8.0, TREE_ROW_HEIGHT - 1.0),
                color: Color::rgba(56, 189, 248, 38),
                corner_radius: 3.0,
                border: None,
            });
        }

        let indent = "  ".repeat(node.depth.min(6));
        let descriptor = if let Some(key) = node.semantic_key.as_deref() {
            format!("{indent}#{}: {key}", node.widget_id.as_u64())
        } else {
            format!("{indent}#{}: {}", node.widget_id.as_u64(), node.kind)
        };
        let row_text = format!(
            "{} [{:.0}x{:.0}]",
            truncate_label(&descriptor, 26),
            node.rect.width,
            node.rect.height
        );
        let text_color = if node.is_selected {
            Color::rgb(248, 250, 252)
        } else if node.semantic_key.is_some() {
            palette.text_semantic
        } else {
            palette.text_muted
        };
        scene.add_styled_text(
            Point::new(inner_x, row_y + 2.0),
            row_text,
            text_color,
            10.5,
            if node.is_selected {
                TextModifiers::BOLD
            } else {
                TextModifiers::NONE
            },
        );
    }

    if snapshot.nodes.len() > visible_count && max_rows > 0 {
        let more_y = (tree_top + (visible_count as f32) * TREE_ROW_HEIGHT)
            .min(panel.y + panel.height - 14.0);
        scene.add_styled_text(
            Point::new(inner_x, more_y),
            format!("... +{} more nodes", snapshot.nodes.len() - visible_count),
            Color::rgb(100, 116, 139),
            10.0,
            TextModifiers::NONE,
        );
    }
}

fn draw_selected_details(
    selected: Option<&InspectedNode>,
    x: f32,
    mut y: f32,
    width: f32,
    palette: &PanelPalette,
    scene: &mut RenderScene,
) -> f32 {
    let Some(node) = selected else {
        scene.add_styled_text(
            Point::new(x, y),
            "Selected: none (click any widget to inspect)",
            palette.text_muted,
            10.5,
            TextModifiers::NONE,
        );
        return y + 96.0;
    };

    let key_str = node.semantic_key.as_deref().unwrap_or("<unnamed>");
    let role_str = node.role.as_deref().unwrap_or(node.kind);
    let label_str = node.label.as_deref().unwrap_or("-");

    scene.add_styled_text(
        Point::new(x, y),
        truncate_label(
            &format!("Widget #{}  key: {key_str}", node.widget_id.as_u64()),
            42,
        ),
        palette.title,
        10.5,
        TextModifiers::BOLD,
    );
    y += 14.0;

    scene.add_styled_text(
        Point::new(x, y),
        truncate_label(&format!("Role: {role_str} | Label: {label_str}"), 42),
        palette.text_primary,
        10.0,
        TextModifiers::NONE,
    );
    y += 13.0;

    scene.add_styled_text(
        Point::new(x, y),
        truncate_label(&format!("State: {}", node.state_summary), 42),
        palette.status_text,
        10.0,
        TextModifiers::NONE,
    );
    y += 13.0;

    scene.add_styled_text(
        Point::new(x, y),
        format!(
            "Box: x={:.1} y={:.1} w={:.1} h={:.1}",
            node.rect.x, node.rect.y, node.rect.width, node.rect.height
        ),
        palette.accent,
        10.0,
        TextModifiers::NONE,
    );
    y += 14.0;

    // Mini box-model visualization diagram
    let diagram_rect = Rect::new(x, y, width, 38.0);
    scene.add_draw_call(DrawCall::Rectangle {
        rect: diagram_rect,
        color: palette.diagram_bg,
        corner_radius: 4.0,
        border: Some(Border {
            width: 1.0,
            color: palette.diagram_border,
            style: BorderStyle::Dashed,
        }),
    });
    let content_box = Rect::new(x + 20.0, y + 7.0, (width - 40.0).max(60.0), 24.0);
    scene.add_draw_call(DrawCall::Rectangle {
        rect: content_box,
        color: HIGHLIGHT_FILL_COLOR,
        corner_radius: 3.0,
        border: Some(Border {
            width: 1.5,
            color: HIGHLIGHT_BORDER_COLOR,
            style: BorderStyle::Solid,
        }),
    });
    scene.add_styled_text(
        Point::new(content_box.x + 8.0, content_box.y + 6.0),
        format!("{:.1} x {:.1}", node.rect.width, node.rect.height),
        palette.text_primary,
        10.0,
        TextModifiers::BOLD,
    );

    y + 44.0
}

fn draw_divider(scene: &mut RenderScene, x: f32, y: f32, width: f32, color: Color) {
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(x, y, width, 1.0),
        color,
        corner_radius: 0.0,
        border: None,
    });
}

fn truncate_label(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}
