//! Standalone desktop & Live Preview entry point for the flagship **Daypulse** app
//! (ADR-0034 / ADR-0042).
//!
//! Run on desktop: `cargo run -p ironside-ui --example daypulse --locked`
//! Run with Live Preview: `is dev --qr --package ironside-ui --example daypulse`

use ironside_ui::flagship::DaypulseApp;
use ironside_ui::{
    Actor, KernelSurface, SemanticRenderMetrics, ViewOverrideRegistry, WindowConfig, WinitHost,
};

fn main() -> Result<(), ironside_ui::Error> {
    let app = DaypulseApp::new();
    let (_surface, sync) = KernelSurface::attach(
        app.kernel_handle(),
        Actor::human("local-user").with_session("desktop"),
        SemanticRenderMetrics::desktop(),
        ViewOverrideRegistry::new(),
    );
    WinitHost::run_with_kernel_sync(
        WindowConfig::new("Daypulse — Ironside Flagship", 420, 860),
        app,
        sync,
    )
}
