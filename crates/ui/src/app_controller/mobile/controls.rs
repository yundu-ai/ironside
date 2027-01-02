//! Native Control Binding snapshot export, inbound control event dispatch, and mobile OS
//! system-capability synchronization (Dynamic Type, Reduce Motion, memory warning, status bar)
//! for [`AppController`] (ADR-0041).

use ironside_core::native_control::{NativeControlEvent, NativeControlSnapshot};
use ironside_core::types::WidgetId;
use ironside_core::widget::Widget;

use crate::desktop_host::DesktopApp;

use super::super::AppController;

/// Unified JSON snapshot of a live `.native()` control exported to mobile Platform Embedders
/// and remote `Live Preview` (ADR-0041 / ADR-0042).
pub type NativeControlSnapshotDto = NativeControlSnapshot;

impl AppController {
    /// Collects all live `.native()` control widgets in logical viewport coordinates, applying
    /// ancestor scroll offsets, viewport safe-area/keyboard offsets, and active overlay occlusion.
    pub fn collect_native_controls(&self) -> Vec<NativeControlSnapshotDto> {
        self.app
            .as_ref()
            .map_or_else(Vec::new, DesktopApp::collect_native_controls)
    }

    /// Exports all active `.native()` controls as a UTF-8 JSON array.
    pub fn export_native_controls_json(&self) -> Option<String> {
        let controls = self.collect_native_controls();
        serde_json::to_string(&controls).ok()
    }

    /// Dispatches an inbound [`NativeControlEvent`] JSON payload emitted by a real OS native
    /// control (e.g. iOS UIKit `PlatformViewHost` or `IronsideGlassTabBar`) back into the owning
    /// Rust widget (or root widget when `widget_id == 0`).
    pub fn dispatch_native_control_event_json(&mut self, event_json: &str) -> bool {
        let Ok(event) = serde_json::from_str::<NativeControlEvent>(event_json) else {
            return false;
        };
        let Some(app) = self.app.as_mut() else {
            return false;
        };
        let _ = app.dispatch_native_control_event(event);
        true
    }

    /// Syncs iOS/mobile Dynamic Type text scale factor (`0.5..=3.0`).
    pub fn set_dynamic_type_scale(&mut self, scale: f32) -> bool {
        if !scale.is_finite() {
            return false;
        }
        let clamped = scale.clamp(0.5, 3.0);
        if (self.mobile.dynamic_type_scale - clamped).abs() < 1e-3 {
            return false;
        }
        self.mobile.dynamic_type_scale = clamped;
        if let Some(app) = self.app.as_mut() {
            let mut prefs = app.runtime().accessibility_preferences();
            prefs.font_scale = clamped;
            app.runtime_mut().set_accessibility_preferences(prefs);
            ironside_widget::set_accessibility_preferences(prefs);
            app.request_redraw();
        }
        true
    }

    pub fn dynamic_type_scale(&self) -> f32 {
        if self.mobile.dynamic_type_scale <= 0.0 {
            1.0
        } else {
            self.mobile.dynamic_type_scale
        }
    }

    /// Syncs OS Reduce Motion accessibility preference.
    pub fn set_reduce_motion(&mut self, enabled: bool) -> bool {
        if self.mobile.reduce_motion == enabled {
            return false;
        }
        self.mobile.reduce_motion = enabled;
        if let Some(app) = self.app.as_mut() {
            let mut prefs = app.runtime().accessibility_preferences();
            prefs.reduced_motion = enabled;
            app.runtime_mut().set_accessibility_preferences(prefs);
            ironside_widget::set_accessibility_preferences(prefs);
            app.request_redraw();
        }
        true
    }

    pub fn reduce_motion(&self) -> bool {
        self.mobile.reduce_motion
    }

    /// Handles an OS low-memory warning (`didReceiveMemoryWarning`) by requesting cache trim
    /// and a clean next-frame rebuild.
    pub fn on_memory_warning(&mut self) -> bool {
        if let Some(app) = self.app.as_mut() {
            app.request_redraw();
            true
        } else {
            false
        }
    }

    /// Returns `true` when the active widget tree pins fixed floating chrome (such as a bottom
    /// floating TabBar using `Position::Absolute`), in which case root `viewport_offset` must
    /// stay locked to safe-area insets instead of drifting on overscroll.
    pub(super) fn has_fixed_chrome(&self) -> bool {
        let Some(app) = self.app.as_ref() else {
            return false;
        };
        let Some(tree) = app.runtime().widget_tree() else {
            return false;
        };
        let mut widgets = Vec::new();
        collect_widgets(tree, tree.root_id(), &mut widgets);
        widgets.iter().any(|w| {
            w.style().and_then(|s| s.position) == Some(ironside_core::style::Position::Absolute)
        })
    }

    /// Returns the preferred iOS status-bar foreground style (`1 = DarkContent`, `2 = LightContent`)
    /// derived from the active theme surface luminance.
    pub fn preferred_status_bar_style(&self) -> i32 {
        let tokens = ironside_widget::current_theme_tokens();
        if tokens.surface_canvas.r < 128 { 2 } else { 1 }
    }
}

fn collect_widgets<'a>(
    tree: &'a ironside_core::widget::WidgetTree,
    id: WidgetId,
    out: &mut Vec<&'a Widget>,
) {
    let Some(widget) = tree.get(id) else {
        return;
    };
    out.push(widget);
    for &child_id in widget.children() {
        collect_widgets(tree, child_id, out);
    }
}
