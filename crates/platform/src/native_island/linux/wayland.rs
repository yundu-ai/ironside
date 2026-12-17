//! Explicit Wayland fallback host declaring unsupported foreign child-window embedding (ADR-0011).

use ironside_core::geometry::Rect;
use ironside_core::types::WidgetId;

use super::super::{NativeIslandCapability, NativeIslandUnsupportedReason, NativeViewHost};

/// Explicit Wayland fallback host declaring [`NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed`].
///
/// All host calls are safe idempotent no-ops and focus is never claimed, ensuring keyboard input
/// stays routed to GPU fallback controls (`ADR-0011`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WaylandFallbackHost;

impl WaylandFallbackHost {
    pub const fn new() -> Self {
        Self
    }
}

impl NativeViewHost for WaylandFallbackHost {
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
        NativeIslandCapability::unsupported(
            NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed,
        )
    }
}
