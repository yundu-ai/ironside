//! Native View Island protocol, event channel, capability negotiation, and lifecycle coordination (ADR-0011).

use std::collections::{HashMap, HashSet};

use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;

pub mod control_binding;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub mod desktop;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub mod linux;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub mod macos;
pub mod mobile;
pub mod types;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub mod windows;

pub use control_binding::NativeControlState;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub use desktop::DesktopNativeViewHost;
#[cfg(any(
    not(any(target_os = "ios", target_os = "android", target_env = "ohos")),
    test
))]
pub use linux::LinuxDisplayServer;
pub use mobile::MobileNativeIslandCoordinator;
pub use types::{
    FallbackNativeViewHost, MockNativeViewHost, NativeCustomViewState, NativeHostCall,
    NativeIslandCapability, NativeIslandError, NativeIslandEvent, NativeIslandUnsupportedReason,
    NativeTextInputState, NativeViewHost, NativeViewKind,
};

#[cfg(test)]
mod control_binding_tests;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq)]
struct LiveIsland {
    frame: Rect<f32>,
    value: String,
    visible: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct LiveCustomView {
    kind: NativeViewKind,
    frame: Rect<f32>,
    visible: bool,
}

/// Platform-independent coordinator for native view island lifecycles, loop-free text sync,
/// general custom native subviews, and focus exclusivity.
pub struct NativeIslandManager<H: NativeViewHost> {
    host: H,
    live: HashMap<WidgetId, LiveIsland>,
    live_custom: HashMap<WidgetId, LiveCustomView>,
    live_controls: HashMap<WidgetId, control_binding::LiveNativeControl>,
    next_control_mount_id: u64,
    native_focused: Option<WidgetId>,
}

impl<H: NativeViewHost> NativeIslandManager<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            live: HashMap::new(),
            live_custom: HashMap::new(),
            live_controls: HashMap::new(),
            next_control_mount_id: 0,
            native_focused: None,
        }
    }

    pub fn host(&self) -> &H {
        &self.host
    }

    pub fn host_mut(&mut self) -> &mut H {
        &mut self.host
    }

    pub fn capability(&self) -> NativeIslandCapability {
        self.host.capability()
    }

    pub fn native_focused(&self) -> Option<WidgetId> {
        self.native_focused
    }

    /// Returns `false` while a native island is focused so the native control owns keyboard and IME input exclusively.
    pub fn should_route_keyboard_to_runtime(&self) -> bool {
        self.native_focused.is_none()
    }

    /// Forwards viewport size and scale factor changes to the underlying native host.
    pub fn update_viewport(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.host.update_viewport(logical_size, scale_factor);
    }

    /// Reconciles live native subviews against `desired`, issuing creates, deduplicated frame/text updates, and destroys.
    pub fn sync(&mut self, desired: &[NativeTextInputState]) {
        let desired_ids: HashSet<WidgetId> = desired.iter().map(|s| s.id).collect();

        let mut removed: Vec<WidgetId> = self
            .live
            .keys()
            .copied()
            .filter(|id| !desired_ids.contains(id))
            .collect();
        removed.sort_by_key(|id| id.as_u64());
        for id in removed {
            self.live.remove(&id);
            if self.native_focused == Some(id) {
                self.native_focused = None;
            }
            self.host.destroy(id);
        }

        for spec in desired {
            match self.live.get_mut(&spec.id) {
                None => {
                    self.host.create_text_input(
                        spec.id,
                        spec.frame,
                        &spec.value,
                        &spec.placeholder,
                    );
                    if !spec.visible {
                        self.host.set_visible(spec.id, false);
                    }
                    self.live.insert(
                        spec.id,
                        LiveIsland {
                            frame: spec.frame,
                            value: spec.value.clone(),
                            visible: spec.visible,
                        },
                    );
                }
                Some(entry) => {
                    if entry.frame != spec.frame {
                        entry.frame = spec.frame;
                        self.host.update_frame(spec.id, spec.frame);
                    }
                    if entry.value != spec.value {
                        entry.value = spec.value.clone();
                        self.host.update_text(spec.id, &spec.value);
                    }
                    if entry.visible != spec.visible {
                        entry.visible = spec.visible;
                        if !spec.visible && self.native_focused == Some(spec.id) {
                            self.native_focused = None;
                            self.host.blur(spec.id);
                        }
                        self.host.set_visible(spec.id, spec.visible);
                    }
                }
            }
        }
    }

    /// Reconciles live native subviews while automatically hiding islands occluded by any active
    /// modal overlay or intersecting non-modal overlay (ADR-0017 §9).
    ///
    /// Hidden islands are blurred first (returning focus to the Rust runtime) and hidden without
    /// destroying them, preserving their text state across overlay open/close cycles.
    pub fn sync_with_overlays(
        &mut self,
        desired: &[NativeTextInputState],
        has_modal_overlay: bool,
        non_modal_overlay_rects: &[Rect<f32>],
    ) {
        let adjusted: Vec<NativeTextInputState> = desired
            .iter()
            .map(|spec| {
                let occluded = is_occluded(spec.frame, has_modal_overlay, non_modal_overlay_rects);
                let mut next = spec.clone();
                next.visible = spec.visible && !occluded;
                next
            })
            .collect();
        self.sync(&adjusted);
    }

    /// Reconciles general custom native views (WebView, video surface, map, plugin views) while
    /// automatically hiding views occluded by any modal or intersecting non-modal overlay.
    pub fn sync_custom_views(
        &mut self,
        desired: &[NativeCustomViewState],
        has_modal_overlay: bool,
        non_modal_overlay_rects: &[Rect<f32>],
    ) -> Result<(), NativeIslandError> {
        let desired_ids: HashSet<WidgetId> = desired.iter().map(|s| s.id).collect();
        let mut removed: Vec<WidgetId> = self
            .live_custom
            .keys()
            .copied()
            .filter(|id| !desired_ids.contains(id))
            .collect();
        removed.sort_by_key(|id| id.as_u64());
        for id in removed {
            self.live_custom.remove(&id);
            if self.native_focused == Some(id) {
                self.native_focused = None;
            }
            self.host.destroy_custom_view(id);
        }

        let mut first_err: Option<NativeIslandError> = None;
        for spec in desired {
            let occluded = is_occluded(spec.frame, has_modal_overlay, non_modal_overlay_rects);
            let effective_visible = spec.visible && !occluded;

            if self
                .live_custom
                .get(&spec.id)
                .is_some_and(|entry| entry.kind != spec.kind)
            {
                self.live_custom.remove(&spec.id);
                if self.native_focused == Some(spec.id) {
                    self.native_focused = None;
                }
                self.host.destroy_custom_view(spec.id);
            }

            match self.live_custom.get_mut(&spec.id) {
                None => {
                    let effective_state = NativeCustomViewState {
                        id: spec.id,
                        kind: spec.kind.clone(),
                        frame: spec.frame,
                        visible: effective_visible,
                    };
                    match self.host.create_custom_view(&effective_state) {
                        Ok(()) => {
                            self.live_custom.insert(
                                spec.id,
                                LiveCustomView {
                                    kind: spec.kind.clone(),
                                    frame: spec.frame,
                                    visible: effective_visible,
                                },
                            );
                        }
                        Err(err) => {
                            if first_err.is_none() {
                                first_err = Some(err);
                            }
                        }
                    }
                }
                Some(entry) => {
                    if entry.frame != spec.frame || entry.visible != effective_visible {
                        let becoming_hidden = entry.visible && !effective_visible;
                        entry.frame = spec.frame;
                        entry.visible = effective_visible;
                        if becoming_hidden && self.native_focused == Some(spec.id) {
                            self.native_focused = None;
                            self.host.blur(spec.id);
                        }
                        self.host
                            .update_custom_view(spec.id, spec.frame, effective_visible);
                    }
                }
            }
        }

        match first_err {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// Records focus on a native island (text input or custom view), ignoring stale IDs that are no longer live.
    pub fn on_native_focus(&mut self, id: WidgetId) {
        if self.live.contains_key(&id) || self.live_custom.contains_key(&id) {
            self.native_focused = Some(id);
        }
    }

    pub fn on_native_blur(&mut self, id: WidgetId) {
        if self.native_focused == Some(id) {
            self.native_focused = None;
        }
    }

    /// Records a native text edit, updating the cached mirror to suppress echo on the next `sync` and returning the new text if changed.
    pub fn on_native_text_changed(&mut self, id: WidgetId, new_text: String) -> Option<String> {
        let entry = self.live.get_mut(&id)?;
        if entry.value == new_text {
            return None;
        }
        entry.value = new_text.clone();
        Some(new_text)
    }

    /// Drains host events, updates focus/mirror state, and returns deduplicated native text updates.
    pub fn process_host_events(&mut self) -> Vec<(WidgetId, String)> {
        let events = self.host.drain_events();
        let mut updates = Vec::new();
        for event in events {
            match event {
                NativeIslandEvent::Focused { id } => self.on_native_focus(id),
                NativeIslandEvent::Blurred { id } => self.on_native_blur(id),
                NativeIslandEvent::TextChanged { id, value } => {
                    if let Some(updated) = self.on_native_text_changed(id, value) {
                        updates.push((id, updated));
                    }
                }
            }
        }
        updates
    }

    /// Blurs the currently focused native island when a GPU-layer pointer down targets a different widget or empty space.
    pub fn on_gpu_pointer_down(&mut self, hit_widget: Option<WidgetId>) {
        if let Some(focused_id) = self.native_focused {
            if hit_widget != Some(focused_id) {
                self.native_focused = None;
                self.host.blur(focused_id);
            }
        }
    }

    /// Deterministically destroys all live native subviews (text inputs and custom views) and clears native focus state.
    pub fn destroy_all(&mut self) {
        let mut ids: Vec<WidgetId> = self.live.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());
        self.live.clear();
        self.native_focused = None;
        for id in ids {
            self.host.destroy(id);
        }

        let mut custom_ids: Vec<WidgetId> = self.live_custom.keys().copied().collect();
        custom_ids.sort_by_key(|id| id.as_u64());
        self.live_custom.clear();
        for id in custom_ids {
            self.host.destroy_custom_view(id);
        }

        let mut control_ids: Vec<WidgetId> = self.live_controls.keys().copied().collect();
        control_ids.sort_by_key(|id| id.as_u64());
        self.live_controls.clear();
        for id in control_ids {
            self.host.destroy_native_control(id);
        }
    }

    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    pub fn live_custom_count(&self) -> usize {
        self.live_custom.len()
    }
}

impl<H: NativeViewHost> Drop for NativeIslandManager<H> {
    fn drop(&mut self) {
        self.destroy_all();
    }
}

pub(super) fn is_occluded(
    frame: Rect<f32>,
    has_modal_overlay: bool,
    non_modal_overlay_rects: &[Rect<f32>],
) -> bool {
    has_modal_overlay
        || non_modal_overlay_rects
            .iter()
            .any(|ov| rects_intersect(frame, *ov))
}

fn rects_intersect(a: Rect<f32>, b: Rect<f32>) -> bool {
    a.width > 0.0
        && a.height > 0.0
        && b.width > 0.0
        && b.height > 0.0
        && a.x < b.x + b.width
        && a.x + a.width > b.x
        && a.y < b.y + b.height
        && a.y + a.height > b.y
}
