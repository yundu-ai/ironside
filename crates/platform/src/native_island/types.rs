//! Core Native View Island protocol types, capability negotiation, host trait, and mock/fallback hosts.

use std::fmt;

use ironside_core::geometry::{Rect, Size};
use ironside_core::native_control::NativeControlEvent;
use ironside_core::types::WidgetId;

use super::control_binding::NativeControlState;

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
    pub custom_views: bool,
    pub unsupported_reason: Option<NativeIslandUnsupportedReason>,
}

impl NativeIslandCapability {
    pub const fn full_native() -> Self {
        Self {
            supported: true,
            z_order_always_on_top: true,
            native_ime: true,
            custom_views: true,
            unsupported_reason: None,
        }
    }

    pub const fn x11_child_window() -> Self {
        Self {
            supported: true,
            z_order_always_on_top: true,
            native_ime: false,
            custom_views: true,
            unsupported_reason: None,
        }
    }

    pub const fn unsupported(reason: NativeIslandUnsupportedReason) -> Self {
        Self {
            supported: false,
            z_order_always_on_top: false,
            native_ime: false,
            custom_views: false,
            unsupported_reason: Some(reason),
        }
    }
}

/// Inbound events emitted by a native host back into [`super::NativeIslandManager`].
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

/// Discriminator describing a general embedded OS native view island (ADR-0011).
#[derive(Debug, Clone, PartialEq)]
pub enum NativeViewKind {
    TextInput,
    WebView { url: String },
    VideoSurface { stream_id: String },
    MapView { lat: f64, lon: f64, zoom: f32 },
    Custom { view_type: String },
}

/// Desired state for a general embedded OS native view (WebView, video surface, map, or custom).
#[derive(Debug, Clone, PartialEq)]
pub struct NativeCustomViewState {
    pub id: WidgetId,
    pub kind: NativeViewKind,
    pub frame: Rect<f32>,
    pub visible: bool,
}

impl NativeCustomViewState {
    pub fn new(id: WidgetId, kind: NativeViewKind, frame: Rect<f32>) -> Self {
        Self {
            id,
            kind,
            frame,
            visible: true,
        }
    }

    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
}

/// Desired state for a native OS text input subview.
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

    /// Creates a general native child view (WebView, video surface, map view, or custom plugin view).
    fn create_custom_view(
        &mut self,
        _state: &NativeCustomViewState,
    ) -> Result<(), NativeIslandError> {
        Err(NativeIslandError::HostCreationFailed {
            detail: "custom native view islands are unsupported by this host".into(),
        })
    }

    /// Updates the logical frame and visibility of a live custom native child view.
    fn update_custom_view(&mut self, _id: WidgetId, _frame: Rect<f32>, _visible: bool) {}

    /// Destroys a live custom native child view.
    fn destroy_custom_view(&mut self, _id: WidgetId) {}

    /// Notifies the host about viewport logical size and HiDPI scale factor changes.
    fn update_viewport(&mut self, _logical_size: Size<f32>, _scale_factor: f32) {}

    /// Drains inbound native control events since the previous poll.
    fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
        Vec::new()
    }

    /// Creates or updates one of the 6 unified `.native()` controls (ADR-0041).
    fn upsert_native_control(
        &mut self,
        _state: &NativeControlState,
    ) -> Result<(), NativeIslandError> {
        Ok(())
    }

    /// Destroys a unified `.native()` control island by `WidgetId`.
    fn destroy_native_control(&mut self, _id: WidgetId) {}

    /// Drains inbound events from unified `.native()` controls.
    fn drain_control_events(&mut self) -> Vec<NativeControlEvent> {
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

    fn create_custom_view(
        &mut self,
        _state: &NativeCustomViewState,
    ) -> Result<(), NativeIslandError> {
        Ok(())
    }

    fn capability(&self) -> NativeIslandCapability {
        self.capability
    }
}

/// Recorded calls emitted against [`MockNativeViewHost`] in unit and integration tests.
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
    CreateCustomView {
        id: WidgetId,
        kind: NativeViewKind,
        frame: Rect<f32>,
        visible: bool,
    },
    UpdateCustomView {
        id: WidgetId,
        frame: Rect<f32>,
        visible: bool,
    },
    DestroyCustomView {
        id: WidgetId,
    },
    UpsertControl {
        state: NativeControlState,
    },
    DestroyControl {
        id: WidgetId,
    },
}

#[derive(Debug, Default)]
pub struct MockNativeViewHost {
    calls: Vec<NativeHostCall>,
    viewport_updates: Vec<(Size<f32>, f32)>,
    pending_events: Vec<NativeIslandEvent>,
    pending_control_events: Vec<NativeControlEvent>,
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

    pub fn push_control_event(&mut self, event: NativeControlEvent) {
        self.pending_control_events.push(event);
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

    fn create_custom_view(
        &mut self,
        state: &NativeCustomViewState,
    ) -> Result<(), NativeIslandError> {
        self.calls.push(NativeHostCall::CreateCustomView {
            id: state.id,
            kind: state.kind.clone(),
            frame: state.frame,
            visible: state.visible,
        });
        Ok(())
    }

    fn update_custom_view(&mut self, id: WidgetId, frame: Rect<f32>, visible: bool) {
        self.calls
            .push(NativeHostCall::UpdateCustomView { id, frame, visible });
    }

    fn destroy_custom_view(&mut self, id: WidgetId) {
        self.calls.push(NativeHostCall::DestroyCustomView { id });
    }

    fn update_viewport(&mut self, logical_size: Size<f32>, scale_factor: f32) {
        self.viewport_updates.push((logical_size, scale_factor));
    }

    fn drain_events(&mut self) -> Vec<NativeIslandEvent> {
        std::mem::take(&mut self.pending_events)
    }

    fn upsert_native_control(
        &mut self,
        state: &NativeControlState,
    ) -> Result<(), NativeIslandError> {
        self.calls.push(NativeHostCall::UpsertControl {
            state: state.clone(),
        });
        Ok(())
    }

    fn destroy_native_control(&mut self, id: WidgetId) {
        self.calls.push(NativeHostCall::DestroyControl { id });
    }

    fn drain_control_events(&mut self) -> Vec<NativeControlEvent> {
        std::mem::take(&mut self.pending_control_events)
    }
}
