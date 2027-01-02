mod helpers;
mod scrollbars;
mod visit;

use ironside_core::geometry::{Rect, Transform};
use ironside_core::scene::RenderScene;
use ironside_core::style::WidgetInteractionState;
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetTree;

use crate::runtime::{OverlayEntry, Runtime};

use super::sticky::StickyContext;
use super::text::{MonospaceTextMeasurer, TextMeasurer};
use super::tree::LayoutTree;
use visit::BuildCtx;

/// Translates a `WidgetTree` and computed `LayoutTree` into a backend-agnostic `RenderScene`.
pub struct SceneBuilder;

impl SceneBuilder {
    pub fn build(tree: &WidgetTree, layout: &LayoutTree) -> RenderScene {
        Self::build_with_state(tree, layout, |_| WidgetInteractionState::default())
    }

    /// Builds a `RenderScene` using `measurer` for inline text span advances, ellipsis truncation,
    /// and coordinate-aware scrollbars (cell grid vs. logical pixels).
    pub fn build_with_measurer(
        tree: &WidgetTree,
        layout: &LayoutTree,
        measurer: &dyn TextMeasurer,
    ) -> RenderScene {
        let overlay_ids: Vec<WidgetId> = layout.overlay_roots.iter().map(|o| o.widget_id).collect();
        Self::build_internal(
            tree,
            layout,
            |_| WidgetInteractionState::default(),
            |_| (0.0, 0.0),
            None,
            (0.0, 0.0),
            &overlay_ids,
            measurer,
        )
    }

    /// Builds a `RenderScene` resolving each widget's `StateStyle` against `state_for(widget_id)`.
    pub fn build_with_state(
        tree: &WidgetTree,
        layout: &LayoutTree,
        state_for: impl Fn(WidgetId) -> WidgetInteractionState,
    ) -> RenderScene {
        Self::build_with_state_and_scroll(tree, layout, state_for, |_| (0.0, 0.0))
    }

    /// Builds a `RenderScene` resolving both `StateStyle` and scroll container offsets, plus any
    /// overlays discovered in `layout`.
    pub fn build_with_state_and_scroll(
        tree: &WidgetTree,
        layout: &LayoutTree,
        state_for: impl Fn(WidgetId) -> WidgetInteractionState,
        scroll_for: impl Fn(WidgetId) -> (f32, f32),
    ) -> RenderScene {
        let overlay_ids: Vec<WidgetId> = layout.overlay_roots.iter().map(|o| o.widget_id).collect();
        let measurer = MonospaceTextMeasurer::default();
        Self::build_internal(
            tree,
            layout,
            state_for,
            scroll_for,
            None,
            (0.0, 0.0),
            &overlay_ids,
            &measurer,
        )
    }

    /// Builds a `RenderScene` outputting the main tree followed by overlays in stack order.
    pub fn build_with_state_scroll_and_overlays(
        tree: &WidgetTree,
        layout: &LayoutTree,
        state_for: impl Fn(WidgetId) -> WidgetInteractionState,
        scroll_for: impl Fn(WidgetId) -> (f32, f32),
        overlays: &[OverlayEntry],
    ) -> RenderScene {
        let overlay_ids: Vec<WidgetId> = overlays.iter().map(|o| o.widget_id).collect();
        let measurer = MonospaceTextMeasurer::default();
        Self::build_internal(
            tree,
            layout,
            state_for,
            scroll_for,
            None,
            (0.0, 0.0),
            &overlay_ids,
            &measurer,
        )
    }

    /// Convenience helper building a `RenderScene` with interaction flags, scroll offsets,
    /// active transitions, viewport offset, and overlay stack order from `runtime`.
    pub fn build_for_runtime(runtime: &Runtime, layout: &LayoutTree) -> Option<RenderScene> {
        let measurer = MonospaceTextMeasurer::default();
        Self::build_for_runtime_with_measurer(runtime, layout, &measurer)
    }

    /// Builds a runtime `RenderScene` using `measurer` for text span layout, ellipsis truncation,
    /// and coordinate-aware scrollbar metrics.
    pub fn build_for_runtime_with_measurer(
        runtime: &Runtime,
        layout: &LayoutTree,
        measurer: &dyn TextMeasurer,
    ) -> Option<RenderScene> {
        let tree = runtime.widget_tree()?;
        let overlay_ids: Vec<WidgetId> = runtime
            .overlay_stack()
            .iter()
            .map(|o| o.widget_id)
            .collect();
        Some(Self::build_internal(
            tree,
            layout,
            |id| runtime.widget_state(id),
            |id| {
                let off = runtime.scroll_offset(id);
                (off.x, off.y)
            },
            Some(runtime),
            runtime.viewport_offset(),
            &overlay_ids,
            measurer,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn build_internal(
        tree: &WidgetTree,
        layout: &LayoutTree,
        state_for: impl Fn(WidgetId) -> WidgetInteractionState,
        scroll_for: impl Fn(WidgetId) -> (f32, f32),
        runtime: Option<&Runtime>,
        viewport_offset: (f32, f32),
        overlay_ids: &[WidgetId],
        measurer: &dyn TextMeasurer,
    ) -> RenderScene {
        #[cfg(feature = "debug")]
        let _debug_span = ironside_debug::debug_span!(
            ironside_debug::DebugLayer::Scene,
            ironside_debug::DebugEventKind::FrameTiming,
            "ui.scene.build",
            format!("overlays={}", overlay_ids.len());
            "scene.draw_calls" => 0usize,
            "scene.overlays" => overlay_ids.len(),
        );
        let cell_width = measurer.measure("M", None, None).width;
        let is_cell_grid = cell_width > 0.0 && cell_width <= 1.5;

        let mut scene = RenderScene::with_capacity(tree.len());
        let mut ctx = BuildCtx {
            tree,
            layout,
            state_for: &state_for,
            scroll_for: &scroll_for,
            runtime,
            measurer,
            is_cell_grid,
            scroll_offset: (-viewport_offset.0, -viewport_offset.1),
            sticky: StickyContext::default(),
            opacity: 1.0,
            transform: Transform::identity(),
            clip_stack: Vec::new(),
            scene: &mut scene,
        };
        ctx.visit(tree.root());

        let viewport_rect = layout
            .geometry(tree.root_id())
            .map(|g| g.rect)
            .unwrap_or_else(|| Rect::new(0.0, 0.0, 0.0, 0.0));
        for &overlay_id in overlay_ids {
            if let Some(overlay_widget) = tree.get(overlay_id) {
                ctx.visit_overlay_root(overlay_widget, viewport_rect);
            }
        }
        #[cfg(feature = "debug")]
        {
            ironside_debug::debug_span_record!(
                _debug_span;
                "scene.draw_calls" => scene.draw_calls.len(),
            );
            ironside_debug::debug_counter!(
                ironside_debug::DebugLayer::Scene,
                "scene.draw_calls",
                scene.draw_calls.len() as f64
            );
        }
        scene
    }
}
