//! Internal widget-to-widget Drag-and-Drop lifecycle managed by [`super::Runtime`].

use ironside_core::component::{DragEvent, DragEventKind, DragPayload, DropEffect, Event};
use ironside_core::geometry::Point;
use ironside_core::types::{Error, WidgetId};

use crate::layout::LayoutTree;

#[derive(Debug, Clone)]
pub(super) struct DragDropState {
    pub(super) source_widget: WidgetId,
    pub(super) payload: DragPayload,
    pub(super) hovered_target: Option<WidgetId>,
    pub(super) accepted_drop_effect: DropEffect,
    pub(super) over_accepted: Option<bool>,
}

impl super::Runtime {
    /// Starts an internal widget drag from `source` with `payload` at logical `pos`.
    ///
    /// Cancels any previously active drag before dispatching [`DragEventKind::Start`] to `source`.
    pub fn start_drag(
        &mut self,
        source: WidgetId,
        payload: DragPayload,
        pos: (f32, f32),
    ) -> Result<(), Error> {
        if self.get_widget(source).is_none() {
            return Err(Error::WidgetError(format!("widget {:?} not found", source)));
        }
        if self.active_drag.is_some() {
            self.cancel_drag()?;
        }
        self.active_drag = Some(DragDropState {
            source_widget: source,
            payload: payload.clone(),
            hovered_target: None,
            accepted_drop_effect: DropEffect::default(),
            over_accepted: None,
        });
        self.dispatch_event(Event::Drag(DragEvent {
            widget_id: source,
            kind: DragEventKind::Start {
                payload,
                position: pos,
            },
        }))
    }

    /// Sets the active drag operation's [`DropEffect`]. Setting [`DropEffect::None`] rejects the
    /// drop on [`Self::finish_drag`].
    pub fn set_drag_drop_effect(&mut self, effect: DropEffect) {
        if let Some(state) = self.active_drag.as_mut() {
            state.accepted_drop_effect = effect;
        }
    }

    /// Returns the active drag operation's [`DropEffect`], or [`DropEffect::None`] when no drag is
    /// active.
    pub fn drag_drop_effect(&self) -> DropEffect {
        self.active_drag
            .as_ref()
            .map_or(DropEffect::None, |state| state.accepted_drop_effect)
    }

    /// Advances an active drag to logical `pos`, hit-testing against `layout` (including active
    /// overlays and scroll offsets) and dispatching [`DragEventKind::Leave`] to the previous
    /// target, [`DragEventKind::Enter`] to the newly entered target, and [`DragEventKind::Over`]
    /// to the current target.
    pub fn update_drag(
        &mut self,
        layout: &LayoutTree,
        pos: (f32, f32),
    ) -> Result<Option<WidgetId>, Error> {
        let Some(payload) = self.active_drag.as_ref().map(|d| d.payload.clone()) else {
            return Ok(None);
        };
        let hit = self.hit_test_with_overlays(layout, Point::new(pos.0, pos.1));
        let prev = self.active_drag.as_mut().and_then(|state| {
            let old = state.hovered_target;
            state.hovered_target = hit;
            if old != hit {
                state.over_accepted = None;
            }
            old
        });

        if prev != hit {
            if let Some(prev_id) = prev
                && self.get_widget(prev_id).is_some()
            {
                self.dispatch_event(Event::Drag(DragEvent {
                    widget_id: prev_id,
                    kind: DragEventKind::Leave,
                }))?;
            }
            if let Some(target) = hit {
                self.dispatch_event(Event::Drag(DragEvent {
                    widget_id: target,
                    kind: DragEventKind::Enter {
                        payload: payload.clone(),
                        position: pos,
                    },
                }))?;
            }
        }
        if let Some(target) = hit {
            let outcome = self.dispatch_event_outcome(Event::Drag(DragEvent {
                widget_id: target,
                kind: DragEventKind::Over {
                    payload,
                    position: pos,
                },
            }))?;
            if let Some(state) = self.active_drag.as_mut() {
                state.over_accepted = Some(outcome.is_handled());
            }
        }
        Ok(hit)
    }

    /// Completes an active drag at logical `pos`: dispatches [`DragEventKind::Drop`] to the hit
    /// target (when accepted and `drop_effect != DropEffect::None`) and [`DragEventKind::End`] to
    /// the source widget.
    pub fn finish_drag(&mut self, layout: &LayoutTree, pos: (f32, f32)) -> Result<bool, Error> {
        let Some(state) = self.active_drag.take() else {
            return Ok(false);
        };
        let hit = self.hit_test_with_overlays(layout, Point::new(pos.0, pos.1));
        let drop_allowed =
            state.accepted_drop_effect != DropEffect::None && state.over_accepted.unwrap_or(true);
        if let Some(prev_id) = state.hovered_target
            && (Some(prev_id) != hit || !drop_allowed)
            && self.get_widget(prev_id).is_some()
        {
            self.dispatch_event(Event::Drag(DragEvent {
                widget_id: prev_id,
                kind: DragEventKind::Leave,
            }))?;
        }
        let dropped = if let Some(target) = hit
            && drop_allowed
        {
            self.dispatch_event(Event::Drag(DragEvent {
                widget_id: target,
                kind: DragEventKind::Drop {
                    payload: state.payload,
                    position: pos,
                },
            }))?;
            true
        } else {
            false
        };
        if self.get_widget(state.source_widget).is_some() {
            self.dispatch_event(Event::Drag(DragEvent {
                widget_id: state.source_widget,
                kind: DragEventKind::End { dropped },
            }))?;
        }
        Ok(dropped)
    }

    /// Aborts an active drag, dispatching [`DragEventKind::Leave`] to any hovered target and
    /// [`DragEventKind::End`] with `dropped: false` to the source widget.
    pub fn cancel_drag(&mut self) -> Result<(), Error> {
        let Some(state) = self.active_drag.take() else {
            return Ok(());
        };
        if let Some(prev_id) = state.hovered_target
            && self.get_widget(prev_id).is_some()
        {
            self.dispatch_event(Event::Drag(DragEvent {
                widget_id: prev_id,
                kind: DragEventKind::Leave,
            }))?;
        }
        if self.get_widget(state.source_widget).is_some() {
            self.dispatch_event(Event::Drag(DragEvent {
                widget_id: state.source_widget,
                kind: DragEventKind::End { dropped: false },
            }))?;
        }
        Ok(())
    }

    /// Returns the source widget and payload of the currently active internal drag, if any.
    pub fn active_drag(&self) -> Option<(WidgetId, &DragPayload)> {
        self.active_drag
            .as_ref()
            .map(|state| (state.source_widget, &state.payload))
    }

    pub(super) fn clear_drag_on_detach(&mut self, id: WidgetId) {
        let Some(state) = self.active_drag.as_mut() else {
            return;
        };
        if state.source_widget == id {
            self.active_drag = None;
        } else if state.hovered_target == Some(id) {
            state.hovered_target = None;
        }
    }
}
