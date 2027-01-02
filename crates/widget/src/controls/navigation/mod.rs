//! Navigation and tabbed view controls: [`AdaptiveScaffold`], [`AdaptiveSheet`],
//! [`NavigationStack`], [`RouterView`], and [`Tabs`].

pub mod adaptive;
pub mod router;
pub mod tabs;

pub use adaptive::{
    AdaptiveDestination, AdaptiveNavForm, AdaptiveScaffold, AdaptiveSheet, AdaptiveSheetMode,
    current_viewport_environment, set_viewport_environment, set_viewport_size_and_modality,
    viewport_environment_signal,
};
pub use router::{
    LazyRoute, LazyRouteMetrics, LazyRouteMetricsHandle, LazyRouteRegistry, NavigationStack,
    RouteEntry, RouterView, UnmountPolicy,
};
pub use tabs::{TabItem, Tabs};
