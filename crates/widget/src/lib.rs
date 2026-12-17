//! Standard UI component library and `SemanticTree` surface projection for Ironside (ADR-0015).

pub mod controls;
pub mod semantic_surface;

pub use ironside_widget_macros;
pub use semantic_surface::{
    KernelSurface, KernelSurfaceSync, SemanticRenderMetrics, SemanticViewContext,
    ViewOverrideRegistry,
};
