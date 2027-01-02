//! Mobile safe-area/soft-keyboard viewport offsets, focus-driven soft-keyboard visibility,
//! dark-mode sync, and IME preedit.

mod nested_scroll;
mod touch;

use std::cell::OnceCell;
use std::sync::Arc;
use std::time::Duration;

use ironside_core::theme::SystemColorScheme;
use ironside_core::types::WidgetId;
use ironside_engine::runtime::{
    ArenaOutcome, ArenaRecognizerKind, GestureArena, GestureRecognizer, ImeEventKind,
    ScrollAxisLock,
};
use ironside_render_gpu::CosmicTextMeasurer;
use ironside_widget::{ThemeMode, set_system_color_scheme, set_theme_mode};

use super::super::{AppController, AppLifecycleState};
use super::physics::{HapticCallback, OrientationCallback, ScrollPhysicsState};

pub use ironside_core::system_ui::{
    DisplayInfo, EdgeToEdgeMode, KeyboardInsets, SafeAreaInsets, SystemBarsConfig, WindowInsets,
};

pub type SoftKeyboardCallback = Arc<dyn Fn(bool) + Send + Sync>;

#[derive(Default)]
pub(in crate::app_controller) struct MobileInputState {
    pub(in crate::app_controller) safe_area: SafeAreaInsets,
    pub(in crate::app_controller) window_insets: WindowInsets,
    pub(in crate::app_controller) system_bars: SystemBarsConfig,
    pub(in crate::app_controller) display_info: Option<DisplayInfo>,
    pub(in crate::app_controller) edge_to_edge_top: bool,
    pub(in crate::app_controller) soft_keyboard_height: f32,
    pub(in crate::app_controller) soft_keyboard_visible: bool,
    pub(in crate::app_controller) soft_keyboard_callback: Option<SoftKeyboardCallback>,
    pub(in crate::app_controller) orientation_callback: Option<OrientationCallback>,
    pub(in crate::app_controller) haptic_callback: Option<HapticCallback>,
    pub(in crate::app_controller) touch_down_pos: Option<(f32, f32)>,
    pub(in crate::app_controller) touch_down_target: Option<WidgetId>,
    pub(in crate::app_controller) inertia_target: Option<WidgetId>,
    pub(in crate::app_controller) last_touch_pos: Option<(f32, f32)>,
    pub(in crate::app_controller) last_touch_time: Option<Duration>,
    pub(in crate::app_controller) dragging: bool,
    pub(in crate::app_controller) edge_yielded: bool,
    pub(in crate::app_controller) active_axis_lock: ScrollAxisLock,
    pub(in crate::app_controller) pending_velocity: (f32, f32),
    pub(in crate::app_controller) arena: GestureArena,
    pub(in crate::app_controller) last_arena_outcome: Option<ArenaOutcome>,
    pub(super) physics: ScrollPhysicsState,
    pub(in crate::app_controller) last_clock: Duration,
    pub(in crate::app_controller) gestures: GestureRecognizer,
    pub(in crate::app_controller) text_measurer: OnceCell<CosmicTextMeasurer>,
    pub(in crate::app_controller) dynamic_type_scale: f32,
    pub(in crate::app_controller) reduce_motion: bool,
}

impl MobileInputState {
    pub(in crate::app_controller) fn reset_interaction(&mut self) {
        self.touch_down_pos = None;
        self.touch_down_target = None;
        self.inertia_target = None;
        self.last_touch_pos = None;
        self.last_touch_time = None;
        self.dragging = false;
        self.edge_yielded = false;
        self.active_axis_lock = ScrollAxisLock::Both;
        self.pending_velocity = (0.0, 0.0);
        self.arena.reset();
        self.physics.reset();
    }
}

impl AppController {
    /// Returns the most recent `GestureArena` winning recognizer `(participant_id, kind)`, if any.
    pub fn last_gesture_winner(&self) -> Option<(u64, ArenaRecognizerKind)> {
        match self.mobile.last_arena_outcome {
            Some(ArenaOutcome::Winner { id, kind, .. }) => Some((id, kind)),
            _ => None,
        }
    }

    /// Returns the most recent resolved [`ArenaOutcome`] from the touch [`GestureArena`].
    pub fn last_gesture_outcome(&self) -> Option<&ArenaOutcome> {
        self.mobile.last_arena_outcome.as_ref()
    }

    pub(in crate::app_controller) fn sync_physics_viewport(&mut self) {
        if let Some(app) = self.app.as_ref() {
            let size = app.logical_size();
            self.mobile
                .physics
                .set_viewport_dimensions(size.width, size.height);
        }
    }

    /// Opts into full edge-to-edge vertical content flow under the top status bar / notch so
    /// scroll content transparently passes beneath system status chrome while the app reserves
    /// top inset padding inside its scrollable content.
    pub fn set_edge_to_edge_top(&mut self, enabled: bool) {
        if self.mobile.edge_to_edge_top != enabled {
            self.mobile.edge_to_edge_top = enabled;
            let insets = self.mobile.safe_area;
            self.set_safe_area_insets(insets);
        }
    }

    /// Updates safe-area insets (notch, home indicator, status bar) in logical pixels and applies
    /// the resulting viewport offset to `Runtime`.
    pub fn set_safe_area_insets(&mut self, insets: SafeAreaInsets) {
        let sanitized = insets.sanitized();
        self.mobile.safe_area = sanitized;
        let prev_keyboard = self.mobile.window_insets.keyboard;
        self.mobile.window_insets = WindowInsets::from_safe_area(sanitized);
        self.mobile.window_insets.keyboard = prev_keyboard;
        self.apply_safe_area_to_runtime();
    }

    /// Updates the decomposed [`WindowInsets`] (status bar, navigation bar, home indicator,
    /// display cutout, system gestures, keyboard, desktop caption bar) and syncs derived safe area.
    pub fn set_window_insets(&mut self, insets: WindowInsets) {
        let sanitized = insets.sanitized();
        self.mobile.window_insets = sanitized;
        self.mobile.safe_area = sanitized.safe_area();
        self.mobile.soft_keyboard_height = sanitized.keyboard.height();
        self.apply_safe_area_to_runtime();
    }

    /// Returns the active decomposed [`WindowInsets`].
    pub fn window_insets(&self) -> WindowInsets {
        self.mobile.window_insets
    }

    /// Updates declarative [`SystemBarsConfig`] (`StatusBar`, `NavigationBar`, `EdgeToEdge`).
    pub fn set_system_bars_config(&mut self, config: SystemBarsConfig) {
        self.mobile.system_bars = config;
        let e2e = !matches!(config.edge_to_edge, EdgeToEdgeMode::Disabled);
        if self.mobile.edge_to_edge_top != e2e {
            self.mobile.edge_to_edge_top = e2e;
            self.apply_safe_area_to_runtime();
        }
    }

    /// Returns the active [`SystemBarsConfig`].
    pub fn system_bars_config(&self) -> SystemBarsConfig {
        self.mobile.system_bars
    }

    /// Updates the active [`DisplayInfo`] descriptor for this controller's display.
    pub fn set_display_info(&mut self, info: DisplayInfo) {
        self.mobile.display_info = Some(info);
    }

    /// Returns the most recently reported [`DisplayInfo`], if any.
    pub fn display_info(&self) -> Option<&DisplayInfo> {
        self.mobile.display_info.as_ref()
    }

    fn apply_safe_area_to_runtime(&mut self) {
        let layout_top = if self.mobile.edge_to_edge_top {
            0.0
        } else {
            self.mobile.safe_area.top
        };
        let layout_bottom = if self.has_fixed_chrome() {
            // Modern edge-to-edge apps with floating chrome bleed their scroll canvas all the
            // way down into the hardware rounded corners (no stark white bottom strip).
            0.0
        } else {
            self.mobile.safe_area.bottom
        };
        if let Some(app) = self.app.as_mut() {
            app.set_safe_area_insets(ironside_core::geometry::Insets::new(
                layout_top,
                self.mobile.safe_area.right,
                layout_bottom,
                self.mobile.safe_area.left,
            ));
        }
        self.apply_mobile_viewport_offset();
    }

    pub fn safe_area_insets(&self) -> SafeAreaInsets {
        self.mobile.safe_area
    }

    /// Updates the currently visible soft-keyboard height in logical pixels, applies viewport
    /// avoidance translation to `Runtime`, and returns the computed vertical offset.
    pub fn set_soft_keyboard_height(&mut self, logical_height: f32) -> f32 {
        let height = sanitize_non_negative(logical_height);
        self.mobile.soft_keyboard_height = height;
        self.mobile.window_insets.keyboard = KeyboardInsets::bottom(height);
        self.apply_mobile_viewport_offset()
    }

    pub fn soft_keyboard_height(&self) -> f32 {
        self.mobile.soft_keyboard_height
    }

    /// Syncs mobile OS dark/light mode into `ironside_widget` theme resolution and flushes redraw.
    pub fn set_system_color_scheme(&mut self, is_dark: bool) -> bool {
        set_theme_mode(ThemeMode::System);
        set_system_color_scheme(if is_dark {
            SystemColorScheme::Dark
        } else {
            SystemColorScheme::Light
        });
        self.app
            .as_mut()
            .is_some_and(crate::desktop_host::DesktopApp::flush_external_updates)
    }

    pub(in crate::app_controller) fn apply_mobile_viewport_offset(&mut self) -> f32 {
        let avoidance = self.keyboard_avoidance_offset();
        let (ox, oy) = self.mobile.physics.overscroll_offset();
        let top_offset = if self.mobile.edge_to_edge_top {
            0.0
        } else {
            self.mobile.safe_area.top
        };
        let offset = (self.mobile.safe_area.left + ox, top_offset - avoidance + oy);
        if let Some(app) = self.app.as_mut() {
            if app.runtime().viewport_offset() != offset {
                app.runtime_mut().set_viewport_offset(offset);
                app.request_redraw();
            }
        }
        avoidance
    }

    /// Computes how many logical pixels the viewport should shift upward so the currently focused
    /// editable widget (GPU text input or `.native()` control) is not occluded by the soft
    /// keyboard or bottom safe area.
    pub fn keyboard_avoidance_offset(&self) -> f32 {
        let Some(app) = self.app.as_ref() else {
            return 0.0;
        };
        let viewport_h = app.logical_size().height;
        let occluded_bottom = self
            .mobile
            .soft_keyboard_height
            .max(self.mobile.safe_area.bottom);
        let visible_bottom = (viewport_h - occluded_bottom).max(0.0);

        if let Some(focused_rect) = app.ime_cursor_area() {
            let focused_bottom = focused_rect.y + focused_rect.height;
            return (focused_bottom - visible_bottom).max(0.0);
        }

        if self.mobile.soft_keyboard_height <= 0.0 {
            return 0.0;
        }
        let mut max_bottom = 0.0_f32;
        for ctrl in self.collect_native_controls() {
            if !ctrl.visible {
                continue;
            }
            let kind = ctrl.descriptor.kind.discriminant_name();
            if matches!(kind, "text_input" | "number_input" | "text_area") {
                let raw_bottom = (ctrl.y - app.runtime().viewport_offset().1) + ctrl.height + 16.0;
                max_bottom = max_bottom.max(raw_bottom);
            }
        }
        if max_bottom <= 0.0 {
            0.0
        } else {
            (max_bottom + self.mobile.safe_area.top - visible_bottom).max(0.0)
        }
    }

    /// Returns whether the soft keyboard should currently be shown based on focus state.
    pub fn soft_keyboard_visible(&self) -> bool {
        self.mobile.soft_keyboard_visible
    }

    /// Registers a host callback invoked whenever soft-keyboard visibility should follow focus.
    pub fn set_soft_keyboard_visibility_callback<F>(&mut self, callback: F)
    where
        F: Fn(bool) + Send + Sync + 'static,
    {
        self.mobile.soft_keyboard_callback = Some(Arc::new(callback));
    }

    pub(in crate::app_controller) fn sync_soft_keyboard_visibility(&mut self) {
        let should_show = self
            .app
            .as_ref()
            .and_then(|app| app.ime_cursor_area())
            .is_some();
        if should_show != self.mobile.soft_keyboard_visible {
            self.mobile.soft_keyboard_visible = should_show;
            if let Some(cb) = self.mobile.soft_keyboard_callback.as_ref() {
                cb(should_show);
            }
        }
    }

    /// Dispatches IME composition (preedit) text from iOS/Android/HarmonyOS input methods.
    pub fn on_ime_preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) -> bool {
        if !matches!(
            self.state,
            AppLifecycleState::Active | AppLifecycleState::StartedNoSurface
        ) {
            return false;
        }
        let changed = self.app.as_mut().is_some_and(|app| {
            app.handle_ime(ImeEventKind::Preedit {
                text: text.to_string(),
                cursor,
            })
        });
        self.sync_soft_keyboard_visibility();
        changed
    }
}

fn sanitize_non_negative(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}
