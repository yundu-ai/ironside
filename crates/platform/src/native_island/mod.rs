//! Native View Island protocol, event channel, capability negotiation, and lifecycle coordination (ADR-0011).

use std::collections::{HashMap, HashSet};
use std::fmt;

use ironside_core::geometry::{Rect, Size};
use ironside_core::types::WidgetId;

pub mod desktop;
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod windows;

pub use desktop::DesktopNativeViewHost;
pub use linux::LinuxDisplayServer;

#[cfg(test)]
mod tests;

/// Structured reason explaining why a platform host cannot embed native child controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeIslandUnsupportedReason {
    WaylandNoForeignChildEmbed,
    UnsupportedWindowHandle,
    PlatformUnavailable,
}

/// Runtime capability report exposed by every [`NativeViewHost`] implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeIslandCapability {
    pub supported: bool,
    pub z_order_always_on_top: bool,
    pub native_ime: bool,
    pub unsupported_reason: Option<NativeIslandUnsupportedReason>,
}

impl NativeIslandCapability {
    pub const fn full_native() -> Self {
        Self {
            supported: true,
            z_order_always_on_top: true,
            native_ime: true,
            unsupported_reason: None,
        }
    }

    pub const fn x11_child_window() -> Self {
        Self {
            supported: true,
            z_order_always_on_top: true,
            native_ime: false,
            unsupported_reason: None,
        }
    }

    pub const fn unsupported(reason: NativeIslandUnsupportedReason) -> Self {
        Self {
            supported: false,
            z_order_always_on_top: false,
            native_ime: false,
            unsupported_reason: Some(reason),
        }
    }
}

/// Inbound events emitted by a native host back into [`NativeIslandManager`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeIslandEvent {
    TextChanged { id: WidgetId, value: String },
    Focused { id: WidgetId },
    Blurred { id: WidgetId },
}

/// Structured error returned when attaching or operating a native view host fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeIslandError {
    UnsupportedOnWayland { detail: String },
    UnsupportedWindowHandle { detail: String },
    HostCreationFailed { detail: String },
    PlatformCallFailed { op: &'static str, detail: String },
}

impl fmt::Display for NativeIslandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedOnWayland { detail } => {
                write!(
                    f,
                    "native view islands are unsupported on Wayland: {detail}"
                )
            }
            Self::UnsupportedWindowHandle { detail } => {
                write!(
                    f,
                    "unsupported window handle for native view island: {detail}"
                )
            }
            Self::HostCreationFailed { detail } => {
                write!(f, "failed to create native view island host: {detail}")
            }
            Self::PlatformCallFailed { op, detail } => {
                write!(f, "platform native island call `{op}` failed: {detail}")
            }
        }
    }
}

impl std::error::Error for NativeIslandError {}

/// Host contract for desktop native view islands (always layered above the GPU surface).
pub trait NativeViewHost {
    fn create_text_input(&mut self, id: WidgetId, frame: Rect<f32>, value: &str, placeholder: &str);

    /// Updates the subview frame in logical coordinates.
    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>);

    /// Writes Rust-side text state back to the native control (caller deduplicates to avoid feedback loops).
    fn update_text(&mut self, id: WidgetId, value: &str);

    /// Blurs the native view and returns keyboard focus to the Rust runtime.
    fn blur(&mut self, id: WidgetId);

    /// Shows or hides the native view without destroying it or discarding its text content
    /// (ADR-0017 §9).
    fn set_visible(&mut self, _id: WidgetId, _visible: bool) {}

    fn destroy(&mut self, id: WidgetId);

    /// Notifies the host about viewport logical size and HiDPI scale factor changes.
    fn update_viewport(&mut self, _logical_size: Size<f32>, _scale_factor: f32) {}

    /// Drains inbound native control events since the previous poll.
    fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
        Vec::new()
    }

    /// Declares runtime native embedding and IME capabilities of this host.
    fn capability(&self) -> NativeIslandCapability {
        NativeIslandCapability::full_native()
    }
}

/// Safe no-op host used when native child-window embedding is unavailable (e.g. Wayland).
///
/// Never claims native keyboard focus so input seamlessly stays routed to GPU fallback controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FallbackNativeViewHost {
    capability: NativeIslandCapability,
}

impl FallbackNativeViewHost {
    pub const fn new(reason: NativeIslandUnsupportedReason) -> Self {
        Self {
            capability: NativeIslandCapability::unsupported(reason),
        }
    }

    pub const fn with_capability(capability: NativeIslandCapability) -> Self {
        Self { capability }
    }
}

impl NativeViewHost for FallbackNativeViewHost {
    fn create_text_input(
        &mut self,
        _id: WidgetId,
        _frame: Rect<f32>,
        _value: &str,
        _placeholder: &str,
    ) {
    }

    fn update_frame(&mut self, _id: WidgetId, _frame: Rect<f32>) {}

    fn update_text(&mut self, _id: WidgetId, _value: &str) {}

    fn blur(&mut self, _id: WidgetId) {}

    fn destroy(&mut self, _id: WidgetId) {}

    fn capability(&self) -> NativeIslandCapability {
        self.capability
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NativeTextInputState {
    pub id: WidgetId,
    pub frame: Rect<f32>,
    pub value: String,
    pub placeholder: String,
    pub visible: bool,
}

impl NativeTextInputState {
    pub fn new(
        id: WidgetId,
        frame: Rect<f32>,
        value: impl Into<String>,
        placeholder: impl Into<String>,
    ) -> Self {
        Self {
            id,
            frame,
            value: value.into(),
            placeholder: placeholder.into(),
            visible: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct LiveIsland {
    frame: Rect<f32>,
    value: String,
    visible: bool,
}

/// Platform-independent coordinator for native view island lifecycles, loop-free text sync, and focus exclusivity.
pub struct NativeIslandManager<H: NativeViewHost> {
    host: H,
    live: HashMap<WidgetId, LiveIsland>,
    native_focused: Option<WidgetId>,
}

impl<H: NativeViewHost> NativeIslandManager<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            live: HashMap::new(),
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
                let occluded = has_modal_overlay
                    || non_modal_overlay_rects
                        .iter()
                        .any(|ov| rects_intersect(spec.frame, *ov));
                let mut next = spec.clone();
                next.visible = spec.visible && !occluded;
                next
            })
            .collect();
        self.sync(&adjusted);
    }

    /// Records focus on a native island, ignoring stale IDs that are no longer live.
    pub fn on_native_focus(&mut self, id: WidgetId) {
        if self.live.contains_key(&id) {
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

    /// Deterministically destroys all live native subviews and clears native focus state.
    pub fn destroy_all(&mut self) {
        let mut ids: Vec<WidgetId> = self.live.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());
        self.live.clear();
        self.native_focused = None;
        for id in ids {
            self.host.destroy(id);
        }
    }

    pub fn live_count(&self) -> usize {
        self.live.len()
    }
}

impl<H: NativeViewHost> Drop for NativeIslandManager<H> {
    fn drop(&mut self) {
        self.destroy_all();
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum NativeHostCall {
    Create {
        id: WidgetId,
        frame: Rect<f32>,
        value: String,
        placeholder: String,
    },
    UpdateFrame {
        id: WidgetId,
        frame: Rect<f32>,
    },
    UpdateText {
        id: WidgetId,
        value: String,
    },
    Blur {
        id: WidgetId,
    },
    SetVisible {
        id: WidgetId,
        visible: bool,
    },
    Destroy {
        id: WidgetId,
    },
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

#[derive(Debug, Default)]
pub struct MockNativeViewHost {
    calls: Vec<NativeHostCall>,
    viewport_updates: Vec<(Size<f32>, f32)>,
    pending_events: Vec<NativeIslandEvent>,
}

impl MockNativeViewHost {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn calls(&self) -> &[NativeHostCall] {
        &self.calls
    }

    pub fn clear_calls(&mut self) {
        self.calls.clear();
    }

    pub fn viewport_updates(&self) -> &[(Size<f32>, f32)] {
        &self.viewport_updates
    }

    pub fn push_event(&mut self, event: NativeIslandEvent) {
        self.pending_events.push(event);
    }
}

impl NativeViewHost for MockNativeViewHost {
    fn create_text_input(
        &mut self,
        id: WidgetId,
        frame: Rect<f32>,
        value: &str,
        placeholder: &str,
    ) {
        self.calls.push(NativeHostCall::Create {
            id,
            frame,
            value: value.to_string(),
            placeholder: placeholder.to_string(),
        });
    }

    fn update_frame(&mut self, id: WidgetId, frame: Rect<f32>) {
        self.calls.push(NativeHostCall::UpdateFrame { id, frame });
    }

    fn update_text(&mut self, id: WidgetId, value: &str) {
        self.calls.push(NativeHostCall::UpdateText {
            id,
            value: value.to_string(),
        });
    }

    fn blur(&mut self, id: WidgetId) {
        self.calls.push(NativeHostCall::Blur { id });
    }

    fn set_visible(&mut self, id: WidgetId, visible: bool) {
        self.calls.push(NativeHostCall::SetVisible { id, visible });
    }

    fn destroy(&mut self, id: WidgetId) {
        self.calls.push(NativeHostCall::Destroy { id });
    }

    fn update_viewport(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.viewport_updates.push((logical_size, scale_factor));
    }

    fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
        std::mem::take(&mut self.pending_events)
    }
}
