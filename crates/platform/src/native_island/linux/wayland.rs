//! Explicit Wayland fallback host declaring unsupported foreign child-window embedding
//! (ADR-0011 / ADR-0041).

use ironside_core::geometry::Rect;
use ironside_core::types::WidgetId;

use super::super::{
    NativeControlState, NativeCustomViewState, NativeIslandCapability, NativeIslandError,
    NativeIslandUnsupportedReason, NativeViewHost,
};

/// Explicit Wayland fallback host declaring [`NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed`].
///
/// Never claims native keyboard focus and returns structured [`NativeIslandError::UnsupportedOnWayland`]
/// receipts on custom view and `.native()` control upserts so callers observe degradation cleanly
/// and keep GPU fallback rendering active (`ADR-0011`, `ADR-0041`).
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

    fn create_custom_view(
        &mut self,
        _state: &NativeCustomViewState,
    ) -> Result<(), NativeIslandError> {
        Err(NativeIslandError::UnsupportedOnWayland {
            detail: "Wayland does not support cross-client foreign native custom child views; keep GPU fallback controls".into(),
        })
    }

    fn upsert_native_control(
        &mut self,
        state: &NativeControlState,
    ) -> Result<(), NativeIslandError> {
        Err(NativeIslandError::UnsupportedOnWayland {
            detail: format!(
                "Wayland does not support foreign native child control `{}`; keep GPU fallback rendering",
                state.descriptor.kind.discriminant_name()
            ),
        })
    }

    fn capability(&self) -> NativeIslandCapability {
        NativeIslandCapability::unsupported(
            NativeIslandUnsupportedReason::WaylandNoForeignChildEmbed,
        )
    }
}
