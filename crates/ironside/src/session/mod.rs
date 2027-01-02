//! Programmable desktop UI session driving `Runtime`, `LayoutTree`, text measurement,
//! `SceneBuilder`, pointer/keyboard/IME dispatch, and default AccessKit projection.

mod a11y;
mod input;
mod projection;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::Component;
use ironside_core::geometry::Size;
use ironside_core::scene::RenderScene;
use ironside_core::style::CursorShape;
use ironside_core::types::{Error, WidgetId};
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::{
    ChangeSubscription, Runtime, RuntimeDirtyFlags, UiProxy, UiTaskQueue, WidgetChanges, ui_channel,
};
use ironside_widget::semantic_surface::KernelSurfaceSync;

use a11y::SessionA11yBridge;

#[cfg(feature = "desktop")]
type SessionMeasurer = ironside_render_gpu::CosmicTextMeasurer;
#[cfg(not(feature = "desktop"))]
type SessionMeasurer = ironside_engine::layout::MonospaceTextMeasurer;

fn new_session_measurer() -> SessionMeasurer {
    #[cfg(feature = "desktop")]
    {
        ironside_render_gpu::CosmicTextMeasurer::new()
    }
    #[cfg(not(feature = "desktop"))]
    {
        ironside_engine::layout::MonospaceTextMeasurer::default()
    }
}

pub(crate) fn sanitize_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// Summary returned by [`DesktopSession::verify_first_frame`] and [`crate::AppBuilder::run_headless`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadlessRunReport {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub draw_calls: usize,
    pub accesskit_nodes: usize,
}

/// Programmable desktop UI session backed by real `Runtime`, `LayoutTree`, `CosmicTextMeasurer`
/// (under the default `desktop` feature), `SceneBuilder`, and default AccessKit tree projection.
///
/// Used both by the native `winit` desktop window loop and by out-of-repo/in-repo tests to verify
/// real pointer clicks, keyboard/IME input, and AccessKit actions without blocking on a GUI window.
pub struct DesktopSession {
    pub(super) runtime: Runtime,
    pub(super) layout: LayoutTree,
    measurer: SessionMeasurer,
    ui_proxy: UiProxy,
    ui_queue: UiTaskQueue,
    pending_changes: Rc<RefCell<WidgetChanges>>,
    _change_sub: ChangeSubscription,
    logical_size: Size<f32>,
    pub(super) scale_factor: f32,
    pub(super) needs_redraw: bool,
    pub(super) external_drop_hovered: Option<WidgetId>,
    pub(super) a11y: SessionA11yBridge,
}

impl DesktopSession {
    /// Mounts `root` at `(width, height)` logical pixels with `scale_factor = 1.0`.
    pub fn new<C: Component>(root: C, width: u32, height: u32) -> Self {
        Self::with_scale(
            root,
            Size::new(width.max(1) as f32, height.max(1) as f32),
            1.0,
        )
    }

    /// Mounts `root` at explicit `logical_size` and display `scale_factor`.
    pub fn with_scale<C: Component>(root: C, logical_size: Size<f32>, scale_factor: f32) -> Self {
        let mut runtime = Runtime::new();
        #[cfg(all(
            feature = "desktop",
            not(any(
                target_arch = "wasm32",
                target_os = "ios",
                target_os = "android",
                target_env = "ohos"
            ))
        ))]
        if let Some(sys_clip) = ironside_platform::desktop_services::SystemClipboard::try_new() {
            runtime.set_clipboard(std::sync::Arc::new(sys_clip));
        }

        let pending_changes = Rc::new(RefCell::new(WidgetChanges::default()));
        let sink = Rc::clone(&pending_changes);
        let _change_sub = runtime.subscribe_changes(move |changes| {
            sink.borrow_mut().merge(
                changes.added.iter().copied(),
                changes.removed.iter().copied(),
                changes.rebuilt.iter().copied(),
            );
        });

        runtime.mount(root);
        runtime.sync_declarative_transitions();

        let scale = sanitize_scale(scale_factor);
        let measurer = new_session_measurer();
        let mut layout = LayoutTree::new();
        if let Some(tree) = runtime.widget_tree() {
            layout.sync_widget_tree(tree);
            layout.compute(logical_size, &measurer);
        }
        let _ = runtime.take_motion_dirty_state();
        let _ = runtime.take_dirty_flags();
        let (ui_proxy, ui_queue) = ui_channel();

        Self {
            runtime,
            layout,
            measurer,
            ui_proxy,
            ui_queue,
            pending_changes,
            _change_sub,
            logical_size,
            scale_factor: scale,
            needs_redraw: true,
            external_drop_hovered: None,
            a11y: SessionA11yBridge::standalone(),
        }
    }

    /// Mounts `root` coupled with an `AgentKernel` [`KernelSurfaceSync`] for live semantic A11y.
    pub fn with_kernel_sync<C: Component>(
        root: C,
        sync: KernelSurfaceSync,
        logical_size: Size<f32>,
        scale_factor: f32,
    ) -> Self {
        let mut session = Self::with_scale(root, logical_size, scale_factor);
        session.a11y = SessionA11yBridge::kernel(sync);
        session
    }

    /// Returns a thread-safe proxy for posting UI-thread closures onto this session.
    pub fn ui_proxy(&self) -> UiProxy {
        self.ui_proxy.clone()
    }

    /// Drains all queued UI tasks inside a reactive batch and flushes layout/scene state.
    pub fn drain_ui_tasks(&mut self) -> bool {
        let ran = self.ui_queue.drain_into(&mut self.runtime);
        let flushed = self.flush();
        if ran > 0 && !flushed {
            self.needs_redraw = true;
        }
        ran > 0 || flushed
    }

    pub fn logical_size(&self) -> Size<f32> {
        self.logical_size
    }

    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    pub fn needs_redraw(&self) -> bool {
        self.needs_redraw
    }

    pub fn cursor_shape(&self) -> CursorShape {
        self.runtime.hovered_cursor()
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

    pub fn focus_next(&mut self) -> Option<WidgetId> {
        let next = self.runtime.focus_next_with_layout(&self.layout);
        self.flush();
        next
    }

    /// Updates viewport dimensions and recomputes layout.
    pub fn resize(&mut self, physical_width: u32, physical_height: u32, scale_factor: f32) -> bool {
        let scale = sanitize_scale(scale_factor);
        self.scale_factor = scale;
        self.logical_size = Size::new(
            (physical_width as f32 / scale).max(1.0),
            (physical_height as f32 / scale).max(1.0),
        );
        self.runtime.update();
        let changes = std::mem::take(&mut *self.pending_changes.borrow_mut());
        let _ = self.runtime.take_motion_dirty_state();
        let _ = self.runtime.take_dirty_flags();
        if let Some(tree) = self.runtime.widget_tree() {
            if !changes.is_empty() {
                self.layout.sync_changes(tree, &changes);
            }
            self.layout.compute(self.logical_size, &self.measurer);
            if self.runtime.clamp_scroll_offsets(&self.layout) {
                let _ = self.runtime.take_dirty_flags();
            }
        }
        self.needs_redraw = true;
        true
    }

    /// Rebuilds dirty reactive components, runs incremental Taffy layout, and updates redraw state.
    pub fn flush(&mut self) -> bool {
        self.runtime.update();
        let changes = std::mem::take(&mut *self.pending_changes.borrow_mut());
        let transition_trigger = RuntimeDirtyFlags::WIDGET_TREE
            | RuntimeDirtyFlags::INTERACTION_STATE
            | RuntimeDirtyFlags::FOCUS;
        if self.runtime.dirty_flags().intersects(transition_trigger) {
            self.runtime.sync_declarative_transitions();
        }
        let motion_dirty = self.runtime.take_motion_dirty_state();
        let dirty = self.runtime.take_dirty_flags();
        let has_changes = !changes.is_empty();
        let needs_layout = has_changes || dirty.needs_layout() || motion_dirty.layout_dirty;
        if needs_layout && let Some(tree) = self.runtime.widget_tree() {
            if has_changes {
                self.layout.sync_changes(tree, &changes);
            } else {
                self.layout.sync_widget_tree(tree);
            }
            self.layout.compute(self.logical_size, &self.measurer);
            if self.runtime.clamp_scroll_offsets(&self.layout) {
                let _ = self.runtime.take_dirty_flags();
            }
        }
        let redraw = needs_layout || !dirty.is_empty() || motion_dirty.any();
        if redraw {
            self.needs_redraw = true;
        }
        redraw
    }

    /// Builds the current [`RenderScene`] without clearing the dirty redraw flag.
    pub fn build_scene(&self) -> Option<RenderScene> {
        SceneBuilder::build_for_runtime_with_measurer(&self.runtime, &self.layout, &self.measurer)
    }

    /// Builds and returns the next [`RenderScene`] if dirty, clearing the redraw flag.
    pub fn take_scene_if_needed(&mut self) -> Option<RenderScene> {
        if !self.needs_redraw {
            return None;
        }
        self.needs_redraw = false;
        self.build_scene()
    }

    /// Performs first-frame scene generation and accessibility export verification.
    pub fn verify_first_frame(&mut self, title: &str) -> Result<HeadlessRunReport, Error> {
        self.flush();
        let scene = self
            .build_scene()
            .ok_or_else(|| Error::RenderError("failed to build initial RenderScene".into()))?;
        #[cfg(feature = "desktop")]
        let accesskit_nodes = self
            .export_accesskit_update(true)
            .map_or(0, |update| update.nodes.len());
        #[cfg(not(feature = "desktop"))]
        let accesskit_nodes = self
            .take_a11y_update(true)
            .map_or(0, |update| update.updated_nodes.len());

        Ok(HeadlessRunReport {
            title: title.to_string(),
            width: self.logical_size.width.round() as u32,
            height: self.logical_size.height.round() as u32,
            draw_calls: scene.draw_calls.len(),
            accesskit_nodes,
        })
    }

    pub fn advance_time(&mut self, elapsed: Duration) -> bool {
        let _ = self.runtime.advance_time(elapsed);
        self.flush()
    }

    pub fn next_deadline(&self) -> Option<Duration> {
        self.runtime.next_deadline()
    }
}

#[cfg(all(feature = "desktop", not(target_arch = "wasm32")))]
pub(crate) struct BoxedComponent(pub(crate) Box<dyn Component>);

#[cfg(all(feature = "desktop", not(target_arch = "wasm32")))]
impl Component for BoxedComponent {
    fn build(
        &self,
        ctx: &mut ironside_core::component::BuildContext,
    ) -> ironside_core::component::WidgetNode {
        self.0.build(ctx)
    }

    fn on_mount(&mut self) {
        self.0.on_mount();
    }

    fn on_unmount(&mut self) {
        self.0.on_unmount();
    }
}
