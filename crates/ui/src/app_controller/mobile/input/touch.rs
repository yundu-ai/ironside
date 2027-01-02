//! Mobile touch-drag scrolling via [`GestureArena`], nested scroll delta handoff via
//! [`resolve_nested_scroll_delta`], multi-touch gestures, and non-linear [`AxisScrollPhysics`]
//! inertia & rubber-band overscroll (ADR-0032).

use std::time::Duration;

use ironside_core::component::{Event, GestureEvent};
use ironside_core::geometry::Point;
use ironside_core::types::WidgetId;
use ironside_engine::runtime::{
    ArenaOutcome, ArenaRecognizerKind, Modifiers as KeyModifiers, ScrollAxisLock, ScrollDelta,
};

use super::super::super::{AppController, AppLifecycleState, TouchPhase};
use super::nested_scroll::{
    apply_nested_scroll_delta, build_arena_participants, collect_nested_scroll_chain,
    try_wheel_before_nested_scroll,
};

impl AppController {
    /// Injects a multi-touch pointer event (`pointer_id`), running [`GestureRecognizer`] to emit
    /// Pinch / Rotate / Pan / Swipe [`GestureEvent`]s alongside primary single-touch drag/inertia.
    pub fn on_multi_touch(
        &mut self,
        pointer_id: u64,
        phase: TouchPhase,
        physical_x: f32,
        physical_y: f32,
        timestamp: Duration,
    ) -> bool {
        if self.state != AppLifecycleState::Active {
            return false;
        }
        let scale = self
            .app
            .as_ref()
            .map(|a| a.scale_factor().max(0.01))
            .unwrap_or(1.0);
        let logical = (physical_x / scale, physical_y / scale);

        let gestures = match phase {
            TouchPhase::Down => {
                self.mobile
                    .gestures
                    .on_touch_down(pointer_id, logical, timestamp);
                Vec::new()
            }
            TouchPhase::Move => self
                .mobile
                .gestures
                .on_touch_move(pointer_id, logical, timestamp),
            TouchPhase::Up => self
                .mobile
                .gestures
                .on_touch_up(pointer_id, logical, timestamp),
            TouchPhase::Cancel => {
                self.mobile.gestures.on_touch_cancel(pointer_id);
                Vec::new()
            }
        };

        let mut gesture_changed = false;
        if !gestures.is_empty()
            && let Some(app) = self.app.as_mut()
        {
            let (vx, vy) = app.runtime().viewport_offset();
            let target = app
                .runtime()
                .hit_test_with_overlays(app.layout(), Point::new(logical.0 - vx, logical.1 - vy))
                .or_else(|| app.runtime().widget_tree().map(|t| t.root().id()));
            if let Some(widget_id) = target {
                for kind in gestures {
                    let _ = app.runtime().dispatch_event(Event::Gesture(GestureEvent {
                        widget_id,
                        kind,
                        modifiers: KeyModifiers::default(),
                    }));
                }
                gesture_changed = app.flush_external_updates();
            }
        }

        let single_changed = if self.mobile.gestures.active_touch_count() <= 1 && pointer_id == 0 {
            self.on_touch_at(phase, physical_x, physical_y, timestamp)
        } else {
            false
        };
        gesture_changed || single_changed
    }

    /// Injects a timestamped single-touch event arbitrated by [`GestureArena`], routing scroll
    /// deltas through [`resolve_nested_scroll_delta`] and non-linear [`AxisScrollPhysics`].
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
        let now_ms = timestamp.as_millis() as u64;

        let scale = self
            .app
            .as_ref()
            .map(|a| a.scale_factor().max(0.01))
            .unwrap_or(1.0);
        let lx = physical_x / scale;
        let ly = physical_y / scale;

        let has_pointer_capture = self
            .app
            .as_ref()
            .is_some_and(|app| app.runtime().pointer_capture(0).is_some());

        if has_pointer_capture && phase != TouchPhase::Down {
            if matches!(phase, TouchPhase::Up | TouchPhase::Cancel) {
                self.clear_active_touch_tracking();
                self.mobile.arena.on_pointer_cancel(0);
            }
            let pointer_changed = self.on_touch(phase, physical_x, physical_y);
            self.sync_soft_keyboard_visibility();
            return pointer_changed;
        }

        let mut scrolled = false;
        let mut entered_drag = false;
        let mut suppress_pointer_up = false;

        match phase {
            TouchPhase::Down => {
                self.sync_physics_viewport();
                self.mobile.touch_down_pos = Some((lx, ly));
                self.mobile.last_touch_pos = Some((lx, ly));
                self.mobile.last_touch_time = Some(timestamp);
                self.mobile.dragging = false;
                self.mobile.edge_yielded = false;
                self.mobile.active_axis_lock = ScrollAxisLock::Both;
                self.mobile.pending_velocity = (0.0, 0.0);
                self.mobile.physics.stop_velocity(now_ms);
                self.mobile.physics.inertia_anchor_pos =
                    (f64::from(physical_x), f64::from(physical_y));

                let (viewport_w, target_id, participants, root_dir) =
                    if let Some(app) = self.app.as_ref() {
                        let vp_w = app.logical_size().width;
                        let (vx, vy) = app.runtime().viewport_offset();
                        let hit = app
                            .runtime()
                            .hit_test_with_overlays(app.layout(), Point::new(lx - vx, ly - vy));
                        let parts = build_arena_participants(app, hit);
                        let dir = app
                            .runtime()
                            .widget_tree()
                            .map(|t| app.layout().resolved_direction(t.root_id()))
                            .unwrap_or(ironside_core::style::LayoutDirection::Ltr);
                        (vp_w, hit, parts, dir)
                    } else {
                        (
                            0.0,
                            None,
                            Vec::new(),
                            ironside_core::style::LayoutDirection::Ltr,
                        )
                    };
                self.mobile.touch_down_target = target_id;
                self.mobile.inertia_target = target_id;
                self.mobile.arena.set_layout_direction(root_dir);
                let _ = self.mobile.arena.on_pointer_down(
                    0,
                    (lx, ly),
                    viewport_w,
                    now_ms,
                    &participants,
                );
            }
            TouchPhase::Move => {
                let outcome = self.mobile.arena.on_pointer_move(0, (lx, ly), now_ms);
                match &outcome {
                    ArenaOutcome::EdgeSwipeYielded { .. } => {
                        self.record_arena_outcome(outcome);
                        if !self.mobile.edge_yielded {
                            self.mobile.edge_yielded = true;
                            entered_drag = true;
                        }
                    }
                    ArenaOutcome::Winner { kind, .. }
                        if matches!(
                            kind,
                            ArenaRecognizerKind::VerticalDrag | ArenaRecognizerKind::HorizontalDrag
                        ) =>
                    {
                        let lock = if *kind == ArenaRecognizerKind::HorizontalDrag {
                            ScrollAxisLock::Horizontal
                        } else {
                            ScrollAxisLock::Vertical
                        };
                        if !self.mobile.dragging {
                            self.mobile.dragging = true;
                            self.mobile.active_axis_lock = lock;
                            self.mobile.physics.set_axis_lock(lock);
                            entered_drag = true;
                            self.record_arena_outcome(outcome);
                        }
                    }
                    ArenaOutcome::Winner { .. } => {
                        self.record_arena_outcome(outcome);
                    }
                    ArenaOutcome::Pending | ArenaOutcome::AllRejected => {}
                }

                if self.mobile.dragging
                    && !self.mobile.edge_yielded
                    && let Some((prev_x, prev_y)) = self.mobile.last_touch_pos
                {
                    let raw_dx = lx - prev_x;
                    let raw_dy = ly - prev_y;
                    let (dx, dy) = self.mobile.active_axis_lock.filter_delta((raw_dx, raw_dy));
                    let dt = self
                        .mobile
                        .last_touch_time
                        .and_then(|t| timestamp.checked_sub(t))
                        .map(|d| d.as_secs_f32())
                        .unwrap_or(0.0);
                    self.mobile.physics.inertia_anchor_pos =
                        (f64::from(physical_x), f64::from(physical_y));

                    let (rem_x, rem_y, retracted) = self.mobile.physics.retract_overscroll(dx, dy);
                    if retracted {
                        let _ = self.apply_mobile_viewport_offset();
                        scrolled = true;
                    }
                    if rem_x != 0.0 || rem_y != 0.0 {
                        scrolled |=
                            self.apply_touch_scroll_step(physical_x, physical_y, rem_x, rem_y, dt);
                    }
                }
                self.mobile.last_touch_pos = Some((lx, ly));
                self.mobile.last_touch_time = Some(timestamp);
            }
            TouchPhase::Up => {
                suppress_pointer_up = self.mobile.dragging || self.mobile.edge_yielded;
                let outcome = self.mobile.arena.on_pointer_up(0, (lx, ly), now_ms);
                if matches!(
                    outcome,
                    ArenaOutcome::Winner { .. } | ArenaOutcome::EdgeSwipeYielded { .. }
                ) {
                    self.record_arena_outcome(outcome);
                }
                if self.mobile.dragging
                    && !self.mobile.edge_yielded
                    && !self.mobile.physics.has_active_overscroll()
                {
                    self.mobile
                        .physics
                        .start_fling(self.mobile.pending_velocity, now_ms);
                } else {
                    self.mobile.physics.stop_velocity(now_ms);
                }
                self.clear_active_touch_tracking();
                if self.mobile.physics.settle_small_overscroll() {
                    let _ = self.apply_mobile_viewport_offset();
                    scrolled = true;
                }
            }
            TouchPhase::Cancel => {
                suppress_pointer_up = self.mobile.dragging || self.mobile.edge_yielded;
                self.mobile.arena.on_pointer_cancel(0);
                self.mobile.physics.stop_velocity(now_ms);
                self.clear_active_touch_tracking();
                if self.mobile.physics.settle_small_overscroll() {
                    let _ = self.apply_mobile_viewport_offset();
                    scrolled = true;
                }
            }
        }

        let pointer_changed = if entered_drag {
            self.on_touch(TouchPhase::Cancel, physical_x, physical_y)
        } else if self.mobile.dragging || self.mobile.edge_yielded || suppress_pointer_up {
            false
        } else {
            self.on_touch(phase, physical_x, physical_y)
        };
        self.sync_soft_keyboard_visibility();
        scrolled || pointer_changed
    }

    /// Advances the Sans-I/O runtime clock, gesture arena timers, multi-touch timers, and
    /// non-linear [`AxisScrollPhysics`] inertia & overscroll spring return.
    pub fn advance_time(&mut self, now: Duration) -> bool {
        self.mobile.last_clock = self.mobile.last_clock.max(now);
        let now_ms = now.as_millis() as u64;

        let mut changed = self.app.as_mut().is_some_and(|app| app.advance_time(now));

        let arena_timed = self.mobile.arena.poll_time(now_ms);
        if matches!(arena_timed, ArenaOutcome::Winner { .. }) {
            self.record_arena_outcome(arena_timed);
        }

        let timed_gestures = self.mobile.gestures.poll_time(now);
        if !timed_gestures.is_empty()
            && let Some(app) = self.app.as_mut()
            && let Some(root_id) = app.runtime().widget_tree().map(|t| t.root().id())
        {
            for kind in timed_gestures {
                let _ = app.runtime().dispatch_event(Event::Gesture(GestureEvent {
                    widget_id: root_id,
                    kind,
                    modifiers: KeyModifiers::default(),
                }));
            }
            changed |= app.flush_external_updates();
        }

        // Never decay overscroll while a finger is still held down.
        if self.mobile.touch_down_pos.is_none() {
            let ((step_x, step_y), spring_changed) = self.mobile.physics.step(now_ms);
            if spring_changed {
                let _ = self.apply_mobile_viewport_offset();
                changed = true;
            }
            if step_x.abs() > 1e-4 || step_y.abs() > 1e-4 {
                let target_id = self.resolve_inertia_target();
                let (ax, ay) = self.mobile.physics.inertia_anchor_pos;
                let (consumed_any, remaining) = if let (Some(app), Some(tid)) =
                    (self.app.as_mut(), target_id)
                    && !collect_nested_scroll_chain(app, tid).is_empty()
                {
                    if try_wheel_before_nested_scroll(app, ax as f32, ay as f32, (step_x, step_y)) {
                        (true, (0.0, 0.0))
                    } else {
                        let res = apply_nested_scroll_delta(app, tid, (step_x, step_y));
                        (!res.consumed.is_empty(), res.remaining)
                    }
                } else {
                    let ok = self.app.as_mut().is_some_and(|app| {
                        app.handle_physical_wheel(
                            ax,
                            ay,
                            ScrollDelta::Pixels(step_x, step_y),
                            KeyModifiers::default(),
                        )
                    });
                    (ok, if ok { (0.0, 0.0) } else { (step_x, step_y) })
                };

                if consumed_any {
                    changed = true;
                }
                if remaining.0.abs() > 1e-4 || remaining.1.abs() > 1e-4 {
                    self.mobile.physics.stop_velocity(now_ms);
                    let allowed_y = if self.has_fixed_chrome() {
                        0.0
                    } else {
                        (-remaining.1).max(0.0)
                    };
                    if allowed_y > 0.0 && self.mobile.physics.accumulate_overscroll(0.0, allowed_y)
                    {
                        let _ = self.apply_mobile_viewport_offset();
                        changed = true;
                    }
                }
            }
        }

        changed
    }

    /// Returns the next wakeup deadline (merging runtime timers/transitions, long-press, inertia,
    /// and overscroll spring return).
    pub fn next_deadline(&self) -> Option<Duration> {
        let runtime_deadline = self.app.as_ref().and_then(|app| app.next_deadline());
        let physics_deadline = self
            .mobile
            .physics
            .next_deadline(self.mobile.last_clock, self.mobile.touch_down_pos.is_some());
        let gesture_deadline = self.mobile.gestures.next_deadline();
        [runtime_deadline, physics_deadline, gesture_deadline]
            .into_iter()
            .flatten()
            .min()
    }

    fn apply_touch_scroll_step(
        &mut self,
        physical_x: f32,
        physical_y: f32,
        rem_x: f32,
        rem_y: f32,
        dt: f32,
    ) -> bool {
        let target_id = self.mobile.touch_down_target;
        let scroll_delta = (-rem_x, -rem_y);
        let (consumed_any, remaining) = if let (Some(app), Some(tid)) =
            (self.app.as_mut(), target_id)
            && !collect_nested_scroll_chain(app, tid).is_empty()
        {
            if try_wheel_before_nested_scroll(app, physical_x, physical_y, scroll_delta) {
                (true, (0.0, 0.0))
            } else {
                let res = apply_nested_scroll_delta(app, tid, scroll_delta);
                (!res.consumed.is_empty(), res.remaining)
            }
        } else {
            let ok = self.app.as_mut().is_some_and(|app| {
                app.handle_physical_wheel(
                    f64::from(physical_x),
                    f64::from(physical_y),
                    ScrollDelta::Pixels(-rem_x, -rem_y),
                    KeyModifiers::default(),
                )
            });
            (ok, if ok { (0.0, 0.0) } else { scroll_delta })
        };

        let mut scrolled = consumed_any;
        if consumed_any && dt > 1e-4 {
            self.mobile.pending_velocity = (-rem_x / dt, -rem_y / dt);
        }
        // Only leftover overflow not consumed by any nested scroll container enters rubber-band.
        let overflow_y = -remaining.1;
        if overflow_y.abs() > 1e-4 {
            if !consumed_any {
                self.mobile.pending_velocity = (0.0, 0.0);
            }
            let allowed_y = if self.has_fixed_chrome() {
                0.0
            } else {
                overflow_y.max(0.0)
            };
            if allowed_y > 0.0 && self.mobile.physics.accumulate_overscroll(0.0, allowed_y) {
                let _ = self.apply_mobile_viewport_offset();
                scrolled = true;
            }
        }
        scrolled
    }

    fn resolve_inertia_target(&self) -> Option<WidgetId> {
        let app = self.app.as_ref()?;
        if let Some(tid) = self.mobile.inertia_target
            && app.runtime().get_widget(tid).is_some()
        {
            return Some(tid);
        }
        let scale = app.scale_factor().max(0.01);
        let (ax, ay) = self.mobile.physics.inertia_anchor_pos;
        let (vx, vy) = app.runtime().viewport_offset();
        app.runtime().hit_test_with_overlays(
            app.layout(),
            Point::new((ax as f32) / scale - vx, (ay as f32) / scale - vy),
        )
    }

    fn record_arena_outcome(&mut self, outcome: ArenaOutcome) {
        self.mobile.last_arena_outcome = Some(outcome.clone());
        if let Some(app) = self.app.as_mut() {
            app.record_gesture_outcome(outcome);
        }
    }

    fn clear_active_touch_tracking(&mut self) {
        self.mobile.touch_down_pos = None;
        self.mobile.touch_down_target = None;
        self.mobile.last_touch_pos = None;
        self.mobile.last_touch_time = None;
        self.mobile.dragging = false;
        self.mobile.edge_yielded = false;
        self.mobile.pending_velocity = (0.0, 0.0);
    }
}
