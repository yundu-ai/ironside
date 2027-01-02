//! Desktop GPU host (`WinitHost`) and windowless on-demand redraw coordinator (`DesktopApp`).
//!
//! Per ADR-0010, the host owns the `winit` window and surface while `GpuRenderer` only consumes
//! `RenderScene`.

mod a11y;
mod debug_overlay;
mod input;
mod native_controls;
#[cfg(not(any(
    target_arch = "wasm32",
    target_os = "ios",
    target_os = "android",
    target_env = "ohos"
)))]
mod os_host;
#[cfg(all(feature = "debug", not(target_arch = "wasm32")))]
pub mod preview_ipc;
mod textures;
mod viewport;
use viewport::sanitize_scale;
#[cfg(all(feature = "desktop-winit", not(target_arch = "wasm32")))]
mod extensions;
#[cfg(feature = "desktop-winit")]
mod key_map;
#[cfg(all(
    feature = "wasm-debug-host",
    target_arch = "wasm32",
    target_os = "unknown"
))]
mod web_host;
pub mod window_registry;
#[cfg(all(feature = "desktop-winit", not(target_arch = "wasm32")))]
mod winit_host;

use std::{cell::RefCell, rc::Rc};

use ironside_core::component::Component;
use ironside_core::geometry::{Rect, Size};
use ironside_core::scene::RenderScene;
use ironside_core::types::WidgetId;
use ironside_engine::bitmap::{BitmapSyncState, BitmapTextureRegistry};
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::{
    ArenaOutcome, ArenaRecognizerKind, ChangeSubscription, Runtime, RuntimeDirtyFlags, UiProxy,
    UiTaskQueue, WidgetChanges, ui_channel,
};
use ironside_reactivity::{ReadSignal, Signal, split_signal};
use ironside_render_gpu::CosmicTextMeasurer;

#[cfg(all(feature = "desktop-winit", not(target_arch = "wasm32")))]
pub use extensions::{DesktopEventProxy, DesktopWakeEvent, HostExtensionHooks, WindowHostCommand};
#[cfg(feature = "wasm-debug-host")]
pub use ironside_platform::WebWindowController;
pub use ironside_platform::WindowHandle;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub use ironside_platform::{
    TaskbarProgressState, WindowControlError, WindowController, WinitWindowController,
};
#[cfg(feature = "desktop-winit")]
pub use key_map::map_winit_key_event;
#[cfg(all(feature = "debug", not(target_arch = "wasm32")))]
pub use preview_ipc::{PreviewIpcBridge, PreviewPumpResult};
#[cfg(all(
    feature = "wasm-debug-host",
    target_arch = "wasm32",
    target_os = "unknown"
))]
pub use web_host::{WebHost, WebWakeEvent};
pub use window_registry::{
    CloseAction, DetachedPanelEntry, TearOffTransport, WindowEntry, WindowRegistry,
    WindowRegistryError, WindowRole,
};
#[cfg(all(feature = "desktop-winit", not(target_arch = "wasm32")))]
pub use winit_host::{MultiWindowContext, WinitHost};

use crate::inspector_overlay::{
    InspectorOverlay, InspectorSnapshot, take_inspector_overlay_request,
};
use a11y::DesktopA11yBridge;
pub use debug_overlay::DebugOverlayState;

/// Windowless on-demand redraw coordinator bridging `Runtime`, `LayoutTree`, and `SceneBuilder`.
///
/// Handles physical-to-logical coordinate scaling, hit testing, and dirty-redraw tracking.
pub struct DesktopApp {
    runtime: Runtime,
    layout: LayoutTree,
    measurer: CosmicTextMeasurer,
    pending_changes: Rc<RefCell<WidgetChanges>>,
    _change_sub: ChangeSubscription,
    ui_proxy: UiProxy,
    ui_queue: UiTaskQueue,
    logical_size: Size<f32>,
    safe_area: ironside_core::geometry::Insets<f32>,
    viewport_size: Signal<Size<f32>>,
    scale_factor: f32,
    needs_redraw: bool,
    external_drop_hovered: Option<WidgetId>,
    scene_generation: u64,
    layout_compute_count: u64,
    compositor_only_redraw_count: u64,
    last_gesture_outcome: Option<ArenaOutcome>,
    a11y: Option<DesktopA11yBridge>,
    bitmap_registry: BitmapTextureRegistry,
    bitmap_sync: BitmapSyncState,
    debug_overlay: DebugOverlayState,
    inspector_overlay: InspectorOverlay,
    #[cfg(not(any(
        target_arch = "wasm32",
        target_os = "ios",
        target_os = "android",
        target_env = "ohos"
    )))]
    os_capabilities: std::sync::Arc<dyn ironside_core::os_capabilities::OsCapabilityHost>,
}

impl DesktopApp {
    /// Mounts `root`, computes the initial layout, and marks the first frame for redraw.
    pub fn new<C: Component>(root: C, logical_size: Size<f32>, scale_factor: f32) -> Self {
        let mut runtime = Runtime::new();
        #[cfg(all(feature = "desktop-clipboard", not(target_arch = "wasm32")))]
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
        let measurer = CosmicTextMeasurer::new();
        let mut layout = LayoutTree::new();
        let mut initial_layout_count = 0u64;
        if let Some(tree) = runtime.widget_tree() {
            layout.sync_widget_tree(tree);
            layout.compute(logical_size, &measurer);
            initial_layout_count = 1;
        }
        let _ = runtime.take_motion_dirty_state();
        let _ = runtime.take_dirty_flags();

        let (ui_proxy, ui_queue) = ui_channel();
        Self {
            runtime,
            layout,
            measurer,
            pending_changes,
            _change_sub,
            ui_proxy,
            ui_queue,
            logical_size,
            safe_area: ironside_core::geometry::Insets::all(0.0),
            viewport_size: Signal::new(logical_size),
            scale_factor: scale,
            needs_redraw: true,
            external_drop_hovered: None,
            scene_generation: 1,
            layout_compute_count: initial_layout_count,
            compositor_only_redraw_count: 0,
            last_gesture_outcome: None,
            a11y: Some(DesktopA11yBridge::standalone()),
            bitmap_registry: BitmapTextureRegistry::new(),
            bitmap_sync: BitmapSyncState::new(),
            debug_overlay: DebugOverlayState::new(),
            inspector_overlay: InspectorOverlay::new(),
            #[cfg(not(any(
                target_arch = "wasm32",
                target_os = "ios",
                target_os = "android",
                target_env = "ohos"
            )))]
            os_capabilities: os_host::default_desktop_os_capabilities(),
        }
    }

    pub fn ui_proxy(&self) -> UiProxy {
        self.ui_proxy.clone()
    }

    /// Drains all tasks posted via [`DesktopApp::ui_proxy`] on the UI thread.
    pub fn drain_ui_tasks(&mut self) -> bool {
        let ran = self.ui_queue.drain_into(&mut self.runtime);
        let changed = self.flush_changes();
        if ran > 0 && !changed {
            if let Some(tree) = self.runtime.widget_tree() {
                self.layout.sync_widget_tree(tree);
                self.layout
                    .compute(self.effective_layout_size(), &self.measurer);
                self.layout_compute_count = self.layout_compute_count.saturating_add(1);
                if self.runtime.clamp_scroll_offsets(&self.layout) {
                    let _ = self.runtime.take_dirty_flags();
                }
            }
            self.mark_needs_redraw();
        }
        ran > 0 || changed
    }

    pub fn focus_next(&mut self) -> Option<WidgetId> {
        let next = self.runtime.focus_next_with_layout(&self.layout);
        self.flush_changes();
        next
    }

    /// Flushes runtime changes triggered outside input handlers (e.g., background `AgentKernel`).
    pub fn flush_external_updates(&mut self) -> bool {
        self.flush_changes()
    }

    pub fn has_modal_overlay(&self) -> bool {
        self.runtime.has_modal_overlay()
    }

    pub fn non_modal_overlay_rects(&self) -> Vec<Rect<f32>> {
        self.runtime.non_modal_overlay_rects(&self.layout)
    }

    /// Synchronizes native view islands while hiding islands occluded by overlays (ADR-0017 §9).
    pub fn sync_native_islands<H: ironside_platform::NativeViewHost>(
        &self,
        manager: &mut ironside_platform::NativeIslandManager<H>,
        desired: &[ironside_platform::NativeTextInputState],
    ) {
        manager.sync_with_overlays(
            desired,
            self.has_modal_overlay(),
            &self.non_modal_overlay_rects(),
        );
    }

    pub fn handle_resize(
        &mut self,
        physical_width: u32,
        physical_height: u32,
        scale_factor: f32,
    ) -> bool {
        let scale = sanitize_scale(scale_factor);
        self.scale_factor = scale;
        let prev_size = self.logical_size;
        self.logical_size = Size::new(
            (physical_width as f32) / scale,
            (physical_height as f32) / scale,
        );
        if physical_width > 0 && physical_height > 0 && self.logical_size != prev_size {
            self.viewport_size.set(self.logical_size);
        }
        self.runtime.update();
        let changes = std::mem::take(&mut *self.pending_changes.borrow_mut());
        let _ = self.runtime.take_motion_dirty_state();
        let _ = self.runtime.take_dirty_flags();
        if let Some(tree) = self.runtime.widget_tree() {
            if !changes.is_empty() {
                self.layout.sync_changes(tree, &changes);
            }
            if self.logical_size.width > 0.0 && self.logical_size.height > 0.0 {
                self.layout
                    .compute(self.effective_layout_size(), &self.measurer);
                self.layout_compute_count = self.layout_compute_count.saturating_add(1);
                if self.runtime.clamp_scroll_offsets(&self.layout) {
                    let _ = self.runtime.take_dirty_flags();
                }
            }
        }
        self.mark_needs_redraw();
        true
    }

    pub fn request_redraw(&mut self) {
        self.mark_needs_redraw();
    }

    pub(super) fn mark_needs_redraw(&mut self) {
        self.needs_redraw = true;
        self.scene_generation = self.scene_generation.wrapping_add(1);
    }

    /// Builds the current `RenderScene` without consuming the dirty redraw flag.
    pub fn build_scene(&self) -> Option<RenderScene> {
        let mut scene = SceneBuilder::build_for_runtime_with_measurer(
            &self.runtime,
            &self.layout,
            &self.measurer,
        )?;
        self.fill_safe_area_backdrop(&mut scene);
        self.debug_overlay
            .append_to_scene(&self.runtime, &self.layout, &mut scene);
        self.inspector_overlay.append_to_scene(
            &self.runtime,
            &self.layout,
            self.logical_size,
            &mut scene,
        );
        Some(scene)
    }

    pub fn toggle_inspector_overlay(&mut self) -> bool {
        let enabled = self.inspector_overlay.toggle();
        self.mark_needs_redraw();
        enabled
    }

    pub fn set_inspector_overlay_enabled(&mut self, enabled: bool) {
        if self.inspector_overlay.is_enabled() != enabled {
            self.inspector_overlay.set_enabled(enabled);
            self.mark_needs_redraw();
        }
    }

    pub fn inspector_overlay_enabled(&self) -> bool {
        self.inspector_overlay.is_enabled()
    }

    pub fn inspector_overlay(&self) -> &InspectorOverlay {
        &self.inspector_overlay
    }

    pub fn inspector_overlay_mut(&mut self) -> &mut InspectorOverlay {
        &mut self.inspector_overlay
    }

    pub fn inspector_snapshot(&self) -> InspectorSnapshot {
        let base_calls = SceneBuilder::build_for_runtime_with_measurer(
            &self.runtime,
            &self.layout,
            &self.measurer,
        )
        .map_or(0, |s| s.draw_calls.len());
        self.inspector_overlay
            .snapshot(&self.runtime, &self.layout, base_calls)
    }

    /// Builds a `RenderScene` and clears the redraw flag, or `None` when clean.
    pub fn take_scene_if_needed(&mut self) -> Option<RenderScene> {
        if !self.needs_redraw {
            return None;
        }
        self.needs_redraw = false;
        self.build_scene()
    }

    pub fn needs_redraw(&self) -> bool {
        self.needs_redraw
    }

    pub fn scene_generation(&self) -> u64 {
        self.scene_generation
    }

    /// Returns how many times Taffy full layout recomputation ran on this app.
    pub fn layout_compute_count(&self) -> u64 {
        self.layout_compute_count
    }

    /// Returns how many frames skipped Taffy relayout because only compositor-layer motion tracks
    /// (`opacity`, `transform`, `background_color`, etc.) were dirty.
    pub fn compositor_only_redraw_count(&self) -> u64 {
        self.compositor_only_redraw_count
    }

    /// Returns the most recent `GestureArena` winning recognizer `(participant_id, kind)`, if any.
    pub fn last_gesture_winner(&self) -> Option<(u64, ArenaRecognizerKind)> {
        match self.last_gesture_outcome {
            Some(ArenaOutcome::Winner { id, kind, .. }) => Some((id, kind)),
            _ => None,
        }
    }

    /// Returns the most recent resolved [`ArenaOutcome`] recorded by the host touch pipeline.
    pub fn last_gesture_outcome(&self) -> Option<&ArenaOutcome> {
        self.last_gesture_outcome.as_ref()
    }

    /// Records the latest resolved [`ArenaOutcome`] from the touch gesture arena.
    pub fn record_gesture_outcome(&mut self, outcome: ArenaOutcome) {
        self.last_gesture_outcome = Some(outcome);
    }

    pub fn logical_size(&self) -> Size<f32> {
        self.logical_size
    }

    pub fn viewport_size_signal(&self) -> ReadSignal<Size<f32>> {
        split_signal(self.viewport_size).0
    }

    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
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

    pub fn clear_focus(&mut self) -> bool {
        self.runtime.focused_widget().is_some() && {
            let _ = self.runtime.set_focus(None);
            self.flush_changes()
        }
    }

    fn flush_changes(&mut self) -> bool {
        self.runtime.update();
        let changes = std::mem::take(&mut *self.pending_changes.borrow_mut());
        let transition_trigger = RuntimeDirtyFlags::WIDGET_TREE
            | RuntimeDirtyFlags::INTERACTION_STATE
            | RuntimeDirtyFlags::FOCUS;
        if self.runtime.dirty_flags().intersects(transition_trigger) {
            self.runtime.sync_declarative_transitions();
        }
        // Take motion dirty classification BEFORE `take_dirty_flags()`, which clears motion state.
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
            self.layout
                .compute(self.effective_layout_size(), &self.measurer);
            self.layout_compute_count = self.layout_compute_count.saturating_add(1);
            if self.runtime.clamp_scroll_offsets(&self.layout) {
                let _ = self.runtime.take_dirty_flags();
            }
        } else if motion_dirty.is_compositor_only() {
            self.compositor_only_redraw_count = self.compositor_only_redraw_count.saturating_add(1);
        }
        let mut redraw = needs_layout || !dirty.is_empty() || motion_dirty.any();
        if let Some(requested) = take_inspector_overlay_request()
            && self.inspector_overlay.is_enabled() != requested
        {
            self.inspector_overlay.set_enabled(requested);
            redraw = true;
        }
        if redraw {
            self.mark_needs_redraw();
        }
        redraw
    }
}

#[cfg(test)]
mod tests;
