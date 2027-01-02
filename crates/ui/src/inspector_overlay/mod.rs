//! Pure-native graphical layout Inspector overlay (box-model highlight, semantic tree, frame stats).
//!
//! Projects live `RenderScene` draw-call metrics, `LayoutTree` node hierarchy, selected
//! `WidgetId` / `SemanticKey`, box-model geometry `(x, y, w, h)`, and frame timing directly onto
//! the native `RenderScene` without requiring any external DevTools window or WebView.

mod panel;
#[cfg(test)]
mod tests;
mod toolbar;
mod tree;

use std::cell::Cell;
use std::collections::VecDeque;
use std::time::Duration;

use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::RenderScene;
use ironside_core::types::WidgetId;
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;

use tree::{collect_nodes, nearest_semantic_widget};

pub use panel::{
    HIGHLIGHT_BORDER_COLOR, HIGHLIGHT_FILL_COLOR, HOVER_BORDER_COLOR, HOVER_FILL_COLOR,
    WIREFRAME_BORDER_COLOR, panel_rect,
};
pub use toolbar::{
    InspectorToolbarAction, InspectorViewOptions, selected_node_path, serialize_snapshot_json,
    toolbar_button_rect, toolbar_hit_test,
};

const MAX_FRAME_SAMPLES: usize = 60;

thread_local! {
    static PENDING_INSPECTOR_TOGGLE: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Requests that the hosting [`crate::DesktopApp`] on the current UI thread enable or disable
/// its visual Inspector overlay on the next state flush.
pub fn request_inspector_overlay(enabled: bool) {
    PENDING_INSPECTOR_TOGGLE.with(|slot| slot.set(Some(enabled)));
}

/// Consumes any pending visual Inspector toggle request posted on the current UI thread.
pub(crate) fn take_inspector_overlay_request() -> Option<bool> {
    PENDING_INSPECTOR_TOGGLE.with(Cell::take)
}

/// Rolling real-time frame timing statistics displayed by the visual Inspector HUD.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameStats {
    pub last_frame_ms: f32,
    pub avg_frame_ms: f32,
    pub fps: f32,
    pub sample_count: usize,
}

/// Flattened snapshot of a single inspected widget in pre-order traversal.
#[derive(Debug, Clone, PartialEq)]
pub struct InspectedNode {
    pub widget_id: WidgetId,
    pub depth: usize,
    pub kind: &'static str,
    pub semantic_key: Option<String>,
    pub role: Option<String>,
    pub label: Option<String>,
    pub state_summary: String,
    pub rect: Rect<f32>,
    pub is_selected: bool,
    pub is_hovered: bool,
    pub is_focused: bool,
}

/// Complete live snapshot projected into the graphical Inspector HUD and highlight overlay.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InspectorSnapshot {
    pub draw_call_count: usize,
    pub widget_count: usize,
    pub semantic_node_count: usize,
    pub overlay_count: usize,
    pub frame_stats: FrameStats,
    pub nodes: Vec<InspectedNode>,
    pub selected: Option<InspectedNode>,
}

/// Stateful pure-native visual layout Inspector overlay controller.
#[derive(Debug, Default)]
pub struct InspectorOverlay {
    enabled: bool,
    wireframe_mode: bool,
    light_theme_preview: bool,
    selected_widget: Option<WidgetId>,
    hovered_widget: Option<WidgetId>,
    last_frame_time: Option<Duration>,
    frame_ms_samples: VecDeque<f32>,
    last_snapshot_json: Option<String>,
    status_message: Option<String>,
}

impl InspectorOverlay {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.selected_widget = None;
            self.hovered_widget = None;
            self.last_frame_time = None;
            self.frame_ms_samples.clear();
        }
    }

    pub fn toggle(&mut self) -> bool {
        let next = !self.enabled;
        self.set_enabled(next);
        next
    }

    pub fn wireframe_mode(&self) -> bool {
        self.wireframe_mode
    }

    pub fn set_wireframe_mode(&mut self, enabled: bool) {
        self.wireframe_mode = enabled;
    }

    pub fn toggle_wireframe_mode(&mut self) -> bool {
        self.wireframe_mode = !self.wireframe_mode;
        self.wireframe_mode
    }

    pub fn light_theme_preview(&self) -> bool {
        self.light_theme_preview
    }

    pub fn toggle_theme_preview(&mut self) -> bool {
        self.light_theme_preview = !self.light_theme_preview;
        self.light_theme_preview
    }

    pub fn last_snapshot_json(&self) -> Option<&str> {
        self.last_snapshot_json.as_deref()
    }

    pub fn status_message(&self) -> Option<&str> {
        self.status_message.as_deref()
    }

    /// Exports the current [`InspectorSnapshot`] as JSON, caches it, and updates the status bar.
    pub fn export_snapshot_json(
        &mut self,
        runtime: &Runtime,
        layout: &LayoutTree,
        base_draw_calls: usize,
    ) -> String {
        let snap = self.snapshot(runtime, layout, base_draw_calls);
        let json =
            toolbar::serialize_snapshot_json(&snap, self.wireframe_mode, self.light_theme_preview);
        self.status_message = Some(toolbar::format_snapshot_status(&snap));
        self.last_snapshot_json = Some(json.clone());
        json
    }

    pub fn selected_widget(&self) -> Option<WidgetId> {
        self.selected_widget
    }

    pub fn select_widget(&mut self, widget_id: Option<WidgetId>) {
        self.selected_widget = widget_id;
    }

    pub fn hovered_widget(&self) -> Option<WidgetId> {
        self.hovered_widget
    }

    pub fn set_hovered_widget(&mut self, widget_id: Option<WidgetId>) {
        self.hovered_widget = widget_id;
    }

    /// Records a monotonic frame timestamp and updates rolling frame time / FPS metrics.
    pub fn record_frame_timestamp(&mut self, now: Duration) {
        if !self.enabled {
            return;
        }
        if let Some(prev) = self.last_frame_time {
            let dt_ms = now.saturating_sub(prev).as_secs_f32() * 1000.0;
            if dt_ms > 0.0 && dt_ms < 5000.0 {
                if self.frame_ms_samples.len() >= MAX_FRAME_SAMPLES {
                    self.frame_ms_samples.pop_front();
                }
                self.frame_ms_samples.push_back(dt_ms);
            }
        }
        self.last_frame_time = Some(now);
    }

    pub fn frame_stats(&self) -> FrameStats {
        let sample_count = self.frame_ms_samples.len();
        if sample_count == 0 {
            return FrameStats::default();
        }
        let last_frame_ms = self.frame_ms_samples.back().copied().unwrap_or(0.0);
        let avg_frame_ms = self.frame_ms_samples.iter().sum::<f32>() / (sample_count as f32);
        let fps = if avg_frame_ms > 0.0 {
            1000.0 / avg_frame_ms
        } else {
            0.0
        };
        FrameStats {
            last_frame_ms,
            avg_frame_ms,
            fps,
            sample_count,
        }
    }

    /// Captures a structured snapshot of the current layout tree, semantic nodes, and frame metrics.
    pub fn snapshot(
        &self,
        runtime: &Runtime,
        layout: &LayoutTree,
        base_draw_calls: usize,
    ) -> InspectorSnapshot {
        let focused_id = runtime.focused_widget();
        let hovered_id = self
            .hovered_widget
            .or_else(|| runtime.hovered_widgets().last().copied());
        let active_selected = self
            .selected_widget
            .filter(|id| runtime.get_widget(*id).is_some())
            .or(focused_id)
            .or(hovered_id);

        let mut nodes = Vec::new();
        let mut semantic_node_count = 0usize;
        if let Some(tree) = runtime.widget_tree() {
            collect_nodes(
                tree,
                tree.root_id(),
                0,
                layout,
                active_selected,
                hovered_id,
                focused_id,
                &mut nodes,
                &mut semantic_node_count,
            );
        }

        let selected = active_selected
            .and_then(|id| nodes.iter().find(|n| n.widget_id == id).cloned())
            .or_else(|| {
                nodes
                    .iter()
                    .find(|n| n.semantic_key.is_some())
                    .or_else(|| nodes.first())
                    .cloned()
            });

        // Mark fallback-selected node consistently so highlight & panel row stay aligned.
        if let Some(sel_id) = selected.as_ref().map(|n| n.widget_id) {
            for node in &mut nodes {
                node.is_selected = node.widget_id == sel_id;
            }
        }

        InspectorSnapshot {
            draw_call_count: base_draw_calls,
            widget_count: nodes.len(),
            semantic_node_count,
            overlay_count: runtime.overlay_stack().len(),
            frame_stats: self.frame_stats(),
            nodes,
            selected,
        }
    }

    /// Handles pointer down when the Inspector is active.
    ///
    /// Returns `true` if the click landed inside the Inspector side panel and was consumed
    /// (selecting a tree row), or `false` if the click fell on the application canvas (updating
    /// `selected_widget` while allowing the underlying UI to remain interactive).
    pub fn handle_pointer_down(
        &mut self,
        runtime: &Runtime,
        layout: &LayoutTree,
        viewport: Size<f32>,
        logical: Point<f32>,
    ) -> bool {
        if !self.enabled {
            return false;
        }
        let snap = self.snapshot(runtime, layout, 0);
        if panel::panel_rect(viewport).contains(logical) {
            if let Some(action) = toolbar::toolbar_hit_test(viewport, logical) {
                match action {
                    InspectorToolbarAction::ToggleBounds => {
                        let next = self.toggle_wireframe_mode();
                        let visible = snap
                            .nodes
                            .iter()
                            .filter(|n| n.rect.width > 0.0 && n.rect.height > 0.0)
                            .count();
                        self.status_message = Some(if next {
                            format!("Bounds: ON ({visible} boxes)")
                        } else {
                            "Bounds: OFF".to_string()
                        });
                    }
                    InspectorToolbarAction::ToggleTheme => {
                        let light = self.toggle_theme_preview();
                        self.status_message = Some(if light {
                            "Theme preview: LIGHT".to_string()
                        } else {
                            "Theme preview: DARK".to_string()
                        });
                    }
                    InspectorToolbarAction::ExportSnapshot => {
                        let json = toolbar::serialize_snapshot_json(
                            &snap,
                            self.wireframe_mode,
                            self.light_theme_preview,
                        );
                        self.status_message = Some(toolbar::format_snapshot_status(&snap));
                        self.last_snapshot_json = Some(json);
                    }
                }
                return true;
            }
            if let Some(row_widget) = panel::tree_row_hit_test(&snap, viewport, logical) {
                self.selected_widget = Some(row_widget);
            }
            return true;
        }
        if let Some(hit) = runtime.hit_test_with_overlays(layout, logical) {
            self.selected_widget = Some(nearest_semantic_widget(runtime, hit));
        }
        false
    }

    /// Updates hovered widget tracking during pointer movement; returns `true` when hover changed.
    pub fn handle_pointer_move(
        &mut self,
        runtime: &Runtime,
        layout: &LayoutTree,
        viewport: Size<f32>,
        logical: Point<f32>,
    ) -> bool {
        if !self.enabled {
            return false;
        }
        let next_hover = if panel::panel_rect(viewport).contains(logical) {
            None
        } else {
            runtime.hit_test_with_overlays(layout, logical)
        };
        if next_hover != self.hovered_widget {
            self.hovered_widget = next_hover;
            true
        } else {
            false
        }
    }

    /// Appends box-model highlight overlays and the visual Inspector side panel onto `scene`.
    ///
    /// When disabled, this is a strict no-op leaving zero residual `DrawCall`s.
    pub fn append_to_scene(
        &self,
        runtime: &Runtime,
        layout: &LayoutTree,
        viewport: Size<f32>,
        scene: &mut RenderScene,
    ) {
        if !self.enabled {
            return;
        }
        let base_draw_calls = scene.draw_calls.len();
        let snap = self.snapshot(runtime, layout, base_draw_calls);
        let options = InspectorViewOptions {
            wireframe_mode: self.wireframe_mode,
            light_theme_preview: self.light_theme_preview,
            status_message: self.status_message.as_deref(),
        };
        panel::draw_highlight_overlay(&snap, viewport, self.wireframe_mode, scene);
        panel::draw_inspector_panel(&snap, viewport, options, scene);
    }
}
