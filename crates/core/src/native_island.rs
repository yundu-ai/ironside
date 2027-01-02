//! Mobile & HarmonyOS dual-mode `Native View Island` hybrid composition protocol (ADR-0011 / ADR-0035 §3).
//!
//! Pure data contracts shared across iOS, Android, and HarmonyOS hosts with zero OS SDK
//! dependencies and an explicit production zero-WebView core boundary check.

use serde::{Deserialize, Serialize};

use crate::geometry::{Insets, Rect};
use crate::types::WidgetId;

/// Hybrid composition strategy for a mobile / HarmonyOS [`Native View Island`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum IslandCompositionMode {
    /// Mounted in a managed native container layer above the GPU surface with lowest latency.
    /// Automatically yields to modal/popover occlusion notifications.
    #[default]
    OverlayHost,
    /// Rasterized into an external GPU hardware texture (`IOSurface` / `AHardwareBuffer` /
    /// `OH_NativeBuffer`, ADR-0031) so GPU overlays, frosted blur, and rounded clipping compose above it.
    TextureBacked,
}

/// Desired state of a single mobile / HarmonyOS native view island for one frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MobileIslandSpec {
    pub id: WidgetId,
    /// Registered native factory identifier (e.g. `"map"`, `"camera_preview"`, `"native_payment"`).
    pub factory_kind: String,
    pub frame: Rect<f32>,
    pub corner_radius: f32,
    pub scale_factor: f32,
    pub safe_area: Insets<f32>,
    pub composition_mode: IslandCompositionMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_texture_id: Option<u64>,
    pub visible: bool,
}

impl MobileIslandSpec {
    pub fn overlay(id: WidgetId, factory_kind: impl Into<String>, frame: Rect<f32>) -> Self {
        Self {
            id,
            factory_kind: factory_kind.into(),
            frame,
            corner_radius: 0.0,
            scale_factor: 1.0,
            safe_area: Insets::all(0.0),
            composition_mode: IslandCompositionMode::OverlayHost,
            external_texture_id: None,
            visible: true,
        }
    }

    pub fn texture_backed(
        id: WidgetId,
        factory_kind: impl Into<String>,
        frame: Rect<f32>,
        external_texture_id: u64,
    ) -> Self {
        Self {
            id,
            factory_kind: factory_kind.into(),
            frame,
            corner_radius: 0.0,
            scale_factor: 1.0,
            safe_area: Insets::all(0.0),
            composition_mode: IslandCompositionMode::TextureBacked,
            external_texture_id: Some(external_texture_id),
            visible: true,
        }
    }
}

/// Overlay / modal / approval occlusion rectangle intersecting a native island.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct IslandOcclusionRect {
    pub rect: Rect<f32>,
    pub is_modal: bool,
    pub reason: String,
}

/// Outbound lifecycle & geometry commands emitted from Rust to iOS / Android / HarmonyOS shells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum MobileIslandCommand {
    Mount {
        id: WidgetId,
        factory_kind: String,
        mode: IslandCompositionMode,
        frame: Rect<f32>,
        corner_radius: f32,
        scale_factor: f32,
        safe_area: Insets<f32>,
    },
    UpdateGeometry {
        id: WidgetId,
        frame: Rect<f32>,
        corner_radius: f32,
        scale_factor: f32,
        safe_area: Insets<f32>,
    },
    AttachExternalTexture {
        id: WidgetId,
        texture_handle_id: u64,
    },
    SetOcclusion {
        id: WidgetId,
        occluded: bool,
        occluders: Vec<IslandOcclusionRect>,
    },
    SetVisible {
        id: WidgetId,
        visible: bool,
    },
    Focus {
        id: WidgetId,
    },
    Blur {
        id: WidgetId,
    },
    SuspendBackground {
        id: WidgetId,
    },
    Unmount {
        id: WidgetId,
    },
}

/// Inbound events reported by mobile / HarmonyOS native island hosts back to Rust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum MobileIslandEvent {
    Focused {
        id: WidgetId,
    },
    Blurred {
        id: WidgetId,
    },
    TouchEntered {
        id: WidgetId,
    },
    TouchExited {
        id: WidgetId,
    },
    ExternalTextureReady {
        id: WidgetId,
        texture_handle_id: u64,
    },
    HostError {
        id: WidgetId,
        message: String,
    },
}

/// Explicit engine-side focus / soft-keyboard / `EditLease` handoff directive produced by the
/// mobile island coordinator when focus transitions between GPU UI and a native view island.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandFocusDirective {
    /// Native island gained focus or touch: release GPU text focus, dismiss GPU soft keyboard,
    /// and release any active `EditLease` held by the GPU surface.
    ReleaseGpuFocusAndEditLease { island_id: WidgetId },
    /// Touch moved outside native islands back to GPU UI: resign native first responder / focus.
    BlurNativeIsland { island_id: WidgetId },
    /// No cross-boundary handoff required.
    None,
}

/// Rejects WebView-family factory names inside Ironside's zero-WebView core boundary (ADR-0024/0035).
pub fn is_forbidden_webview_factory_kind(kind: &str) -> bool {
    let lower = kind.trim().to_ascii_lowercase();
    lower.is_empty()
        || lower.contains("webview")
        || lower.contains("wkwebview")
        || lower.contains("uiwebview")
        || lower.contains("web_view")
        || lower.contains("browser_dom")
}
