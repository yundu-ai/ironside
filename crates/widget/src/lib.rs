//! Standard UI component library and `SemanticTree` surface projection for Ironside (ADR-0015).

pub mod controls;
pub mod semantic_surface;
pub mod surface_app;

pub use ironside_widget_macros;
pub use semantic_surface::{
    KernelSurface, KernelSurfaceSync, SemanticRenderMetrics, SemanticViewContext,
    ViewOverrideRegistry,
};
pub use surface_app::{
    ACTION_PRESS, ACTION_SELECT, ACTION_SET_VALUE, ACTION_SYNC_PROJECTION, WidgetActionCommand,
    WidgetSurfaceApp, WidgetSurfaceBridge, WidgetSurfaceQueue,
};
