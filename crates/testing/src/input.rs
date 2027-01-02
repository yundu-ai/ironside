//! End-to-end pointer, keyboard, scroll, pinch, drag, focus, and virtual IME input drivers for
//! [`super::TestHarness`].

use std::time::Duration;

use ironside_core::component::{
    Event, GestureEvent, GestureKind, ImeEvent, ImeEventKind, Key, Modifiers, PointerButton,
    PointerEvent, PointerEventKind, ScrollDelta, WheelEvent,
};
use ironside_core::geometry::Point;
use ironside_core::types::WidgetId;

use crate::config::HarnessError;
use crate::harness::TestHarness;
use crate::locator::Locator;
use crate::trace::{TraceAction, TraceKey, TraceModifiers, TracePointerButton, TraceScrollDelta};

/// Deterministic inter-click delay used by `double_click` (well inside default 500ms threshold).
const DOUBLE_CLICK_STEP: Duration = Duration::from_millis(20);

impl TestHarness {
    /// Moves keyboard focus directly to the located widget (or its nearest focusable ancestor).
    pub fn focus(&mut self, target: impl Into<Locator>) -> Result<WidgetId, HarnessError> {
        let locator = target.into();
        let handle = self.locate(&locator)?;
        let focusable = self
            .runtime
            .nearest_focusable(handle.widget_id)
            .unwrap_or(handle.widget_id);
        self.record_action(TraceAction::Focus { target: locator });
        self.runtime
            .set_focus_with_layout(&self.layout, Some(focusable))?;
        self.update();
        Ok(focusable)
    }

    /// Performs a primary left click on the center of the node matched by `target`.
    pub fn click(&mut self, target: impl Into<Locator>) -> Result<Option<WidgetId>, HarnessError> {
        self.click_with_button(target, PointerButton::Left)
    }

    /// Performs a pointer click with an explicit [`PointerButton`] on `target`.
    pub fn click_with_button(
        &mut self,
        target: impl Into<Locator>,
        button: PointerButton,
    ) -> Result<Option<WidgetId>, HarnessError> {
        let locator = target.into();
        let handle = self.locate(&locator)?;
        self.record_action(TraceAction::Click {
            target: locator,
            button: TracePointerButton::from(button),
        });
        self.dispatch_click_point(handle.center, button)
    }

    /// Performs a primary left click at explicit viewport logical coordinates `point`.
    pub fn click_at(&mut self, point: Point<f32>) -> Result<Option<WidgetId>, HarnessError> {
        self.click_at_with_button(point, PointerButton::Left)
    }

    /// Performs a pointer click with `button` at explicit viewport logical coordinates `point`.
    pub fn click_at_with_button(
        &mut self,
        point: Point<f32>,
        button: PointerButton,
    ) -> Result<Option<WidgetId>, HarnessError> {
        self.record_action(TraceAction::ClickAt {
            x: point.x,
            y: point.y,
            button: TracePointerButton::from(button),
        });
        self.dispatch_click_point(point, button)
    }

    /// Performs a double-click on the center of `target` (yielding `click_count == 2` on the
    /// second pointer down via the virtual runtime clock).
    pub fn double_click(
        &mut self,
        target: impl Into<Locator>,
    ) -> Result<Option<WidgetId>, HarnessError> {
        let locator = target.into();
        let handle = self.locate(&locator)?;
        self.record_action(TraceAction::DoubleClick { target: locator });
        self.dispatch_double_click_point(handle.center)
    }

    /// Performs a double-click at explicit viewport logical coordinates `point`.
    pub fn double_click_at(&mut self, point: Point<f32>) -> Result<Option<WidgetId>, HarnessError> {
        self.record_action(TraceAction::DoubleClickAt {
            x: point.x,
            y: point.y,
        });
        self.dispatch_double_click_point(point)
    }

    /// Performs a pointer drag (`Down` → `steps` interpolated `Move`s → `Up`) from `from` to `to`,
    /// also advancing any internal widget drag-and-drop session started by the source widget.
    pub fn drag(
        &mut self,
        from: Point<f32>,
        to: Point<f32>,
        steps: usize,
    ) -> Result<Option<WidgetId>, HarnessError> {
        let steps = steps.max(1);
        self.record_action(TraceAction::Drag {
            from: [from.x, from.y],
            to: [to.x, to.y],
            steps,
        });
        self.dispatch_drag_points(from, to, steps)
    }

    /// Performs a pointer drag from the center of `from` to the center of `to`.
    pub fn drag_between(
        &mut self,
        from: impl Into<Locator>,
        to: impl Into<Locator>,
        steps: usize,
    ) -> Result<Option<WidgetId>, HarnessError> {
        let from_loc = from.into();
        let to_loc = to.into();
        let start = self.locate(&from_loc)?;
        let end = self.locate(&to_loc)?;
        let steps = steps.max(1);
        self.record_action(TraceAction::DragBetween {
            from: from_loc,
            to: to_loc,
            steps,
        });
        self.dispatch_drag_points(start.center, end.center, steps)
    }

    /// Dispatches a wheel scroll event on `target` and runs the runtime's scrollable-ancestor
    /// scroll handler when the widget does not consume the wheel event itself.
    pub fn scroll(
        &mut self,
        target: impl Into<Locator>,
        delta: ScrollDelta,
    ) -> Result<bool, HarnessError> {
        let locator = target.into();
        let handle = self.locate(&locator)?;
        self.record_action(TraceAction::Scroll {
            target: locator,
            delta: TraceScrollDelta::from(delta),
        });
        self.dispatch_scroll_on(handle.widget_id, handle.center, delta)
    }

    /// Dispatches a wheel scroll event at explicit viewport logical coordinates `point`.
    pub fn scroll_at(
        &mut self,
        point: Point<f32>,
        delta: ScrollDelta,
    ) -> Result<bool, HarnessError> {
        self.record_action(TraceAction::ScrollAt {
            x: point.x,
            y: point.y,
            delta: TraceScrollDelta::from(delta),
        });
        let Some(hit) = self.runtime.hit_test_with_overlays(&self.layout, point) else {
            return Ok(false);
        };
        self.dispatch_scroll_on(hit, point, delta)
    }

    /// Dispatches a pinch [`GestureEvent`] (`GestureKind::Pinch`) centered on `target`.
    pub fn pinch(
        &mut self,
        target: impl Into<Locator>,
        scale_delta: f32,
    ) -> Result<bool, HarnessError> {
        let locator = target.into();
        let handle = self.locate(&locator)?;
        self.record_action(TraceAction::Pinch {
            target: locator,
            scale_delta,
        });
        self.dispatch_pinch_on(handle.widget_id, handle.center, scale_delta)
    }

    /// Dispatches a pinch [`GestureEvent`] at explicit viewport logical coordinates `point`.
    pub fn pinch_at(&mut self, point: Point<f32>, scale_delta: f32) -> Result<bool, HarnessError> {
        self.record_action(TraceAction::PinchAt {
            x: point.x,
            y: point.y,
            scale_delta,
        });
        let Some(hit) = self.runtime.hit_test_with_overlays(&self.layout, point) else {
            return Ok(false);
        };
        self.dispatch_pinch_on(hit, point, scale_delta)
    }

    /// Dispatches an untargeted keyboard event (`Escape` dismisses overlays, `Tab` cycles focus,
    /// other keys route to the focused widget).
    pub fn press_key(&mut self, key: Key, modifiers: Modifiers) -> Result<bool, HarnessError> {
        self.record_action(TraceAction::KeyPress {
            key: TraceKey::from(&key),
            modifiers: TraceModifiers::from(modifiers),
        });
        let handled = self
            .runtime
            .dispatch_keyboard_with_layout(&self.layout, key, modifiers)?;
        self.update();
        Ok(handled)
    }

    /// Types Unicode text character-by-character into the currently focused widget via keyboard
    /// events (`'\n'` → `Enter`, `'\t'` → `Tab`, `' '` → `Space`, others → `Key::Character`).
    pub fn type_text(&mut self, text: &str) -> Result<usize, HarnessError> {
        if self.runtime.focused_widget().is_none() {
            return Err(HarnessError::NoFocusedWidget);
        }
        self.record_action(TraceAction::TypeText {
            text: text.to_string(),
        });
        let mut count = 0usize;
        for ch in text.chars() {
            let key = match ch {
                '\n' => Key::Enter,
                '\t' => Key::Tab,
                ' ' => Key::Space,
                other => Key::Character(other.to_string()),
            };
            let _ = self.runtime.dispatch_keyboard_with_layout(
                &self.layout,
                key,
                Modifiers::default(),
            )?;
            self.update();
            count += 1;
        }
        Ok(count)
    }

    /// Drives the virtual IME to emit an inline `Preedit` composition update to the focused widget.
    pub fn ime_preedit(
        &mut self,
        text: impl Into<String>,
        cursor: Option<(usize, usize)>,
    ) -> Result<(), HarnessError> {
        let focused = self
            .runtime
            .focused_widget()
            .ok_or(HarnessError::NoFocusedWidget)?;
        let text = text.into();
        self.record_action(TraceAction::ImePreedit {
            text: text.clone(),
            cursor,
        });
        self.runtime.dispatch_event(Event::Ime(ImeEvent {
            widget_id: focused,
            kind: ImeEventKind::Preedit { text, cursor },
        }))?;
        self.update();
        Ok(())
    }

    /// Drives the virtual IME to commit finalized text (e.g. CJK characters) to the focused widget.
    pub fn ime_commit(&mut self, text: impl Into<String>) -> Result<(), HarnessError> {
        let focused = self
            .runtime
            .focused_widget()
            .ok_or(HarnessError::NoFocusedWidget)?;
        let text = text.into();
        self.record_action(TraceAction::ImeCommit { text: text.clone() });
        self.runtime.dispatch_event(Event::Ime(ImeEvent {
            widget_id: focused,
            kind: ImeEventKind::Commit(text),
        }))?;
        self.update();
        Ok(())
    }

    /// Cancels the active IME composition by emitting `ImeEventKind::Disabled`.
    pub fn ime_cancel(&mut self) -> Result<(), HarnessError> {
        let focused = self
            .runtime
            .focused_widget()
            .ok_or(HarnessError::NoFocusedWidget)?;
        self.record_action(TraceAction::ImeCancel);
        self.runtime.dispatch_event(Event::Ime(ImeEvent {
            widget_id: focused,
            kind: ImeEventKind::Disabled,
        }))?;
        self.update();
        Ok(())
    }

    /// Scripted IME composition helper emitting `Preedit` followed by `Commit`.
    pub fn ime_compose(&mut self, preedit: &str, commit: &str) -> Result<(), HarnessError> {
        self.ime_preedit(preedit, Some((0, preedit.len())))?;
        self.ime_commit(commit)
    }

    pub(super) fn dispatch_click_point(
        &mut self,
        point: Point<f32>,
        button: PointerButton,
    ) -> Result<Option<WidgetId>, HarnessError> {
        let _ = self
            .runtime
            .handle_overlay_pointer_down(&self.layout, point)?;
        let hit = self.runtime.hit_test_with_overlays(&self.layout, point);
        if let Some(target) = hit {
            let focusable = self.runtime.nearest_focusable(target);
            let _ = self.runtime.set_focus_with_layout(&self.layout, focusable);
            let down = PointerEvent::down(target, (point.x, point.y), button);
            self.runtime
                .dispatch_pointer_with_layout(&self.layout, Some(target), down)?;
            let mut up = PointerEvent::down(target, (point.x, point.y), button);
            up.kind = PointerEventKind::Up;
            self.runtime
                .dispatch_pointer_with_layout(&self.layout, Some(target), up)?;
        }
        self.update();
        Ok(hit)
    }

    pub(super) fn dispatch_double_click_point(
        &mut self,
        point: Point<f32>,
    ) -> Result<Option<WidgetId>, HarnessError> {
        let _ = self.dispatch_click_point(point, PointerButton::Left)?;
        let next = self.runtime.now().saturating_add(DOUBLE_CLICK_STEP);
        let _ = self.runtime.advance_time(next);
        self.update();
        self.dispatch_click_point(point, PointerButton::Left)
    }

    pub(super) fn dispatch_drag_points(
        &mut self,
        from: Point<f32>,
        to: Point<f32>,
        steps: usize,
    ) -> Result<Option<WidgetId>, HarnessError> {
        let _ = self
            .runtime
            .handle_overlay_pointer_down(&self.layout, from)?;
        let start_hit = self.runtime.hit_test_with_overlays(&self.layout, from);
        if let Some(target) = start_hit {
            let focusable = self.runtime.nearest_focusable(target);
            let _ = self.runtime.set_focus_with_layout(&self.layout, focusable);
            let down = PointerEvent::down(target, (from.x, from.y), PointerButton::Left);
            self.runtime
                .dispatch_pointer_with_layout(&self.layout, Some(target), down)?;
            self.update();
        }

        let steps = steps.max(1);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let pos = Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            let hit = self.runtime.hit_test_with_overlays(&self.layout, pos);
            if let Some(target) = hit.or(start_hit) {
                let mut mv = PointerEvent::down(target, (pos.x, pos.y), PointerButton::Left);
                mv.kind = PointerEventKind::Move;
                self.runtime
                    .dispatch_pointer_with_layout(&self.layout, hit, mv)?;
            }
            if self.runtime.active_drag().is_some() {
                let _ = self.runtime.update_drag(&self.layout, (pos.x, pos.y))?;
            }
            self.update();
        }

        let end_hit = self.runtime.hit_test_with_overlays(&self.layout, to);
        if let Some(target) = end_hit.or(start_hit) {
            let mut up = PointerEvent::down(target, (to.x, to.y), PointerButton::Left);
            up.kind = PointerEventKind::Up;
            self.runtime
                .dispatch_pointer_with_layout(&self.layout, end_hit, up)?;
        }
        if self.runtime.active_drag().is_some() {
            let _ = self.runtime.finish_drag(&self.layout, (to.x, to.y))?;
        }
        self.update();
        Ok(end_hit)
    }

    pub(super) fn dispatch_scroll_on(
        &mut self,
        widget_id: WidgetId,
        point: Point<f32>,
        delta: ScrollDelta,
    ) -> Result<bool, HarnessError> {
        let hit = self
            .runtime
            .hit_test_with_overlays(&self.layout, point)
            .unwrap_or(widget_id);
        let wheel = Event::Wheel(WheelEvent {
            widget_id: hit,
            delta,
            position: (point.x, point.y),
            modifiers: Modifiers::default(),
        });
        self.runtime.dispatch_event(wheel)?;
        let scrolled = self.runtime.handle_wheel(&self.layout, hit, delta);
        self.update();
        Ok(scrolled)
    }

    pub(super) fn dispatch_pinch_on(
        &mut self,
        widget_id: WidgetId,
        point: Point<f32>,
        scale_delta: f32,
    ) -> Result<bool, HarnessError> {
        let hit = self
            .runtime
            .hit_test_with_overlays(&self.layout, point)
            .unwrap_or(widget_id);
        let scale = (1.0 + scale_delta).max(0.01);
        let gesture = Event::Gesture(GestureEvent {
            widget_id: hit,
            kind: GestureKind::Pinch {
                scale,
                delta: scale_delta,
                center: (point.x, point.y),
            },
            modifiers: Modifiers::default(),
        });
        self.runtime.dispatch_event(gesture)?;
        self.update();
        Ok(true)
    }
}
