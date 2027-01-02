//! Headless UI testing seam (`UiTestHarness`) for mounting components, injecting events, and
//! asserting against `SemanticTree` or `RenderScene` without a GPU or OS window (issue 37).

use ironside_core::component::{
    Component, Event, ImeEvent, ImeEventKind, Key, Modifiers, PointerButton, PointerEvent,
    PointerEventKind,
};
use ironside_core::geometry::{Point, Size};
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::semantic::{SemanticKey, SemanticTree};
use ironside_core::types::{Error, WidgetId};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::{Runtime, project_widget_tree_to_semantic_tree};

/// Offline, deterministic test harness replacing SSR snapshot tests.
///
/// Mounts any [`Component`], runs layout under a fixed logical viewport, injects pointer/keyboard/IME
/// events, and exposes both projected [`SemanticTree`] and [`RenderScene`] assertions.
pub struct UiTestHarness {
    runtime: Runtime,
    layout: LayoutTree,
    measurer: MonospaceTextMeasurer,
    viewport: Size<f32>,
    root_id: WidgetId,
}

impl UiTestHarness {
    pub fn mount<C: Component>(root: C, viewport: Size<f32>) -> Self {
        let mut runtime = Runtime::new();
        let root_id = runtime.mount(root);
        let mut harness = Self {
            runtime,
            layout: LayoutTree::new(),
            measurer: MonospaceTextMeasurer::default(),
            viewport,
            root_id,
        };
        harness.relayout();
        harness
    }

    pub fn root_id(&self) -> WidgetId {
        self.root_id
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    pub fn runtime_mut(&mut self) -> &mut Runtime {
        &mut self.runtime
    }

    pub fn layout(&self) -> &LayoutTree {
        &self.layout
    }

    /// Recomputes layout after reactive signal updates.
    pub fn update(&mut self) {
        self.runtime.update();
        self.relayout();
    }

    fn relayout(&mut self) {
        if let Some(tree) = self.runtime.widget_tree() {
            self.layout.sync_widget_tree(tree);
            self.layout
                .compute(Constraints::tight(self.viewport), &self.measurer);
        }
    }

    /// Builds the current frame's [`RenderScene`] including overlays and scroll offsets.
    pub fn scene(&self) -> RenderScene {
        SceneBuilder::build_for_runtime(&self.runtime, &self.layout).unwrap_or_default()
    }

    /// Collects all visible text draw calls in painter's order (expanding `RichText` spans).
    pub fn rendered_texts(&self) -> Vec<String> {
        let mut out = Vec::new();
        for dc in self.scene().draw_calls {
            match dc {
                DrawCall::Text { text, .. } => out.push(text),
                DrawCall::RichText { spans, .. } => {
                    for span in spans {
                        out.push(span.text);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Collects all visible image draw calls (`image_id`, `alt_text`) in painter's order.
    pub fn rendered_images(&self) -> Vec<(ironside_core::scene::ImageId, Option<String>)> {
        self.scene()
            .draw_calls
            .into_iter()
            .filter_map(|dc| match dc {
                DrawCall::Image {
                    image_id, alt_text, ..
                } => Some((image_id, alt_text)),
                _ => None,
            })
            .collect()
    }

    /// Projects the mounted `WidgetTree` into a [`SemanticTree`] for role/state assertions.
    pub fn semantic_tree(&self) -> Option<SemanticTree> {
        let tree = self.runtime.widget_tree()?;
        let root_key = SemanticKey::new("test/root").ok()?;
        project_widget_tree_to_semantic_tree(tree, root_key, "Test Root").ok()
    }

    /// Dispatches a left pointer click at `point` using overlay-aware hit testing.
    pub fn click_at(&mut self, point: Point<f32>) -> Result<Option<WidgetId>, Error> {
        let _ = self
            .runtime
            .handle_overlay_pointer_down(&self.layout, point)?;
        let hit = self.runtime.hit_test_with_overlays(&self.layout, point);
        if let Some(target) = hit {
            let _ = self
                .runtime
                .set_focus(self.runtime.nearest_focusable(target));
            self.runtime.dispatch_pointer_with_layout(
                &self.layout,
                Some(target),
                PointerEvent::down(target, (point.x, point.y), PointerButton::Left),
            )?;
            let mut up = PointerEvent::down(target, (point.x, point.y), PointerButton::Left);
            up.kind = PointerEventKind::Up;
            self.runtime
                .dispatch_pointer_with_layout(&self.layout, Some(target), up)?;
        }
        self.update();
        Ok(hit)
    }

    /// Dispatches an untargeted keyboard event (`Escape` dismisses overlays, `Tab` cycles focus).
    pub fn press_key(&mut self, key: Key, modifiers: Modifiers) -> Result<bool, Error> {
        let handled = self.runtime.dispatch_keyboard(key, modifiers)?;
        self.update();
        Ok(handled)
    }

    /// Commits IME text to the currently focused widget.
    pub fn commit_ime(&mut self, text: impl Into<String>) -> Result<bool, Error> {
        let Some(focused) = self.runtime.focused_widget() else {
            return Ok(false);
        };
        self.runtime.dispatch_event(Event::Ime(ImeEvent {
            widget_id: focused,
            kind: ImeEventKind::Commit(text.into()),
        }))?;
        self.update();
        Ok(true)
    }
}
