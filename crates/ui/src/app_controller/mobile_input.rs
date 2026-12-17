//! Mobile touch-drag scrolling, clock-driven inertia, safe-area/soft-keyboard insets, keyboard
//! avoidance, focus-driven soft-keyboard visibility, and IME preedit (issue 39).

use std::sync::Arc;
use std::time::Duration;

use ironside_engine::runtime::{ImeEventKind, Modifiers as KeyModifiers, ScrollDelta};

use super::{AppController, AppLifecycleState, TouchPhase};

const DRAG_SLOP_LOGICAL_PX: f32 = 4.0;
const INERTIA_FRICTION_PER_SEC: f32 = 5.0;
const INERTIA_MIN_VELOCITY_PX_PER_SEC: f32 = 25.0;
const INERTIA_FRAME_INTERVAL: Duration = Duration::from_millis(16);

/// Physical/logical safe-area insets reported by iOS, Android, or HarmonyOS shells.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SafeAreaInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl SafeAreaInsets {
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    pub fn sanitized(self) -> Self {
        Self {
            top: sanitize_non_negative(self.top),
            right: sanitize_non_negative(self.right),
            bottom: sanitize_non_negative(self.bottom),
            left: sanitize_non_negative(self.left),
        }
    }
}

pub type SoftKeyboardCallback = Arc<dyn Fn(bool) + Send + Sync>;

#[derive(Default)]
pub(super) struct MobileInputState {
    pub(super) safe_area: SafeAreaInsets,
    pub(super) soft_keyboard_height: f32,
    pub(super) soft_keyboard_visible: bool,
    pub(super) soft_keyboard_callback: Option<SoftKeyboardCallback>,
    pub(super) touch_down_pos: Option<(f32, f32)>,
    pub(super) last_touch_pos: Option<(f32, f32)>,
    pub(super) last_touch_time: Option<Duration>,
    pub(super) dragging: bool,
    pub(super) velocity_px_per_sec: (f32, f32),
    pub(super) inertia_anchor_pos: (f64, f64),
    pub(super) last_clock: Duration,
}

impl MobileInputState {
    pub(super) fn has_active_inertia(&self) -> bool {
        self.velocity_px_per_sec.0.hypot(self.velocity_px_per_sec.1)
            >= INERTIA_MIN_VELOCITY_PX_PER_SEC
    }
}

impl AppController {
    /// Updates safe-area insets (notch, home indicator, status bar) in logical pixels.
    pub fn set_safe_area_insets(&mut self, insets: SafeAreaInsets) {
        self.mobile.safe_area = insets.sanitized();
    }

    pub fn safe_area_insets(&self) -> SafeAreaInsets {
        self.mobile.safe_area
    }

    /// Updates the currently visible soft-keyboard height in logical pixels and returns the
    /// computed vertical avoidance offset required to keep the focused input visible.
    pub fn set_soft_keyboard_height(&mut self, logical_height: f32) -> f32 {
        self.mobile.soft_keyboard_height = sanitize_non_negative(logical_height);
        self.keyboard_avoidance_offset()
    }

    pub fn soft_keyboard_height(&self) -> f32 {
        self.mobile.soft_keyboard_height
    }

    /// Computes how many logical pixels the viewport should shift upward so the currently focused
    /// editable widget is not occluded by the soft keyboard or bottom safe area.
    pub fn keyboard_avoidance_offset(&self) -> f32 {
        let Some(app) = self.app.as_ref() else {
            return 0.0;
        };
        let Some(focused_rect) = app.ime_cursor_area() else {
            return 0.0;
        };
        let viewport_h = app.logical_size().height;
        let occluded_bottom = self
            .mobile
            .soft_keyboard_height
            .max(self.mobile.safe_area.bottom);
        let visible_bottom = (viewport_h - occluded_bottom).max(0.0);
        let focused_bottom = focused_rect.y + focused_rect.height;
        (focused_bottom - visible_bottom).max(0.0)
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

    pub(super) fn sync_soft_keyboard_visibility(&mut self) {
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

    /// Injects a timestamped single-touch event supporting touch-drag scrolling and clock-driven
    /// inertial fling on release (issue 39).
    pub fn on_touch_at(
        &mut self,
        phase: TouchPhase,
        physical_x: f32,
        physical_y: f32,
        timestamp: Duration,
    ) -> bool {
        if self.state != AppLifecycleState::Active {
            return false;
        }
        self.mobile.last_clock = self.mobile.last_clock.max(timestamp);

        let scale = self
            .app
            .as_ref()
            .map(|a| a.scale_factor().max(0.01))
            .unwrap_or(1.0);
        let lx = physical_x / scale;
        let ly = physical_y / scale;

        let mut scrolled = false;
        match phase {
            TouchPhase::Down => {
                self.mobile.touch_down_pos = Some((lx, ly));
                self.mobile.last_touch_pos = Some((lx, ly));
                self.mobile.last_touch_time = Some(timestamp);
                self.mobile.dragging = false;
                self.mobile.velocity_px_per_sec = (0.0, 0.0);
                self.mobile.inertia_anchor_pos = (f64::from(physical_x), f64::from(physical_y));
            }
            TouchPhase::Move => {
                if let Some((start_x, start_y)) = self.mobile.touch_down_pos {
                    if !self.mobile.dragging
                        && (lx - start_x).hypot(ly - start_y) >= DRAG_SLOP_LOGICAL_PX
                    {
                        self.mobile.dragging = true;
                    }
                }
                if self.mobile.dragging
                    && let Some((prev_x, prev_y)) = self.mobile.last_touch_pos
                {
                    let dx = lx - prev_x;
                    let dy = ly - prev_y;
                    let dt = self
                        .mobile
                        .last_touch_time
                        .and_then(|t| timestamp.checked_sub(t))
                        .map(|d| d.as_secs_f32())
                        .unwrap_or(0.0);
                    if dt > 1e-4 {
                        // Scroll delta is opposite finger movement direction.
                        self.mobile.velocity_px_per_sec = (-dx / dt, -dy / dt);
                    }
                    self.mobile.inertia_anchor_pos = (f64::from(physical_x), f64::from(physical_y));
                    if let Some(app) = self.app.as_mut() {
                        scrolled = app.handle_physical_wheel(
                            f64::from(physical_x),
                            f64::from(physical_y),
                            ScrollDelta::Pixels(-dx, -dy),
                            KeyModifiers::default(),
                        );
                    }
                }
                self.mobile.last_touch_pos = Some((lx, ly));
                self.mobile.last_touch_time = Some(timestamp);
            }
            TouchPhase::Up => {
                if !self.mobile.dragging {
                    self.mobile.velocity_px_per_sec = (0.0, 0.0);
                }
                self.mobile.touch_down_pos = None;
                self.mobile.last_touch_pos = None;
                self.mobile.last_touch_time = None;
                self.mobile.dragging = false;
            }
            TouchPhase::Cancel => {
                self.mobile.touch_down_pos = None;
                self.mobile.last_touch_pos = None;
                self.mobile.last_touch_time = None;
                self.mobile.dragging = false;
                self.mobile.velocity_px_per_sec = (0.0, 0.0);
            }
        }

        let pointer_changed = self.on_touch(phase, physical_x, physical_y);
        self.sync_soft_keyboard_visibility();
        scrolled || pointer_changed
    }

    /// Advances the Sans-I/O runtime clock and steps any active touch-scroll inertia animation.
    pub fn advance_time(&mut self, now: Duration) -> bool {
        let dt = now
            .checked_sub(self.mobile.last_clock)
            .map(|d| d.as_secs_f32())
            .unwrap_or(0.0);
        self.mobile.last_clock = self.mobile.last_clock.max(now);

        let mut changed = self.app.as_mut().is_some_and(|app| app.advance_time(now));

        if dt > 0.0 && self.mobile.has_active_inertia() {
            let (vx, vy) = self.mobile.velocity_px_per_sec;
            let decay = (-INERTIA_FRICTION_PER_SEC * dt).exp();
            let avg_vx = vx * (1.0 + decay) * 0.5;
            let avg_vy = vy * (1.0 + decay) * 0.5;
            let step_x = avg_vx * dt;
            let step_y = avg_vy * dt;
            self.mobile.velocity_px_per_sec = (vx * decay, vy * decay);
            if !self.mobile.has_active_inertia() {
                self.mobile.velocity_px_per_sec = (0.0, 0.0);
            }
            if let Some(app) = self.app.as_mut() {
                let (ax, ay) = self.mobile.inertia_anchor_pos;
                if app.handle_physical_wheel(
                    ax,
                    ay,
                    ScrollDelta::Pixels(step_x, step_y),
                    KeyModifiers::default(),
                ) {
                    changed = true;
                } else {
                    // Hit scroll boundary; halt remaining inertia cleanly.
                    self.mobile.velocity_px_per_sec = (0.0, 0.0);
                }
            }
        }

        changed
    }

    /// Returns the next wakeup deadline (merging runtime timers/transitions and active touch
    /// inertia frames).
    pub fn next_deadline(&self) -> Option<Duration> {
        let runtime_deadline = self.app.as_ref().and_then(|app| app.next_deadline());
        let inertia_deadline = self
            .mobile
            .has_active_inertia()
            .then(|| self.mobile.last_clock + INERTIA_FRAME_INTERVAL);
        match (runtime_deadline, inertia_deadline) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }
}

fn sanitize_non_negative(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}
