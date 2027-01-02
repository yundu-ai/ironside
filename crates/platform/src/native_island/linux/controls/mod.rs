//! Linux X11 embedded native child-window registry for all 6 unified `.native()` controls
//! (ADR-0041): `TextInput`, `NumberInput`, `TextArea`, `DatePicker`, `Select`, and `Switch`.

mod interact;
mod state;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use ironside_core::geometry::Rect;
use ironside_core::native_control::NativeControlEvent;
use ironside_core::types::WidgetId;

use super::super::{NativeControlState, NativeIslandError};
use super::backend::X11Backend;
use super::input::{X11KeyInput, logical_to_x11_rect};
use super::model::{X11HostCore, X11WindowSlot};
use state::X11ControlState;

#[derive(Debug, Clone)]
pub(super) struct X11ControlRecord<W> {
    pub(super) window: W,
    pub(super) logical_frame: Rect<f32>,
    pub(super) physical_rect: (i16, i16, u16, u16),
    pub(super) visible: bool,
    pub(super) focused: bool,
    pub(super) revision: u64,
    state: X11ControlState,
}

#[derive(Debug)]
pub(super) struct X11ControlRegistry<W> {
    pub(super) records: HashMap<WidgetId, X11ControlRecord<W>>,
    pub(super) pending_events: Vec<NativeControlEvent>,
}

impl<W> Default for X11ControlRegistry<W> {
    fn default() -> Self {
        Self {
            records: HashMap::new(),
            pending_events: Vec::new(),
        }
    }
}

impl<B: X11Backend> X11HostCore<B> {
    pub fn control_count(&self) -> usize {
        self.controls.records.len()
    }

    pub fn control_window(&self, id: WidgetId) -> Option<B::WindowId> {
        self.controls.records.get(&id).map(|rec| rec.window)
    }

    pub(super) fn redraw_control_window(&mut self, id: WidgetId) {
        if let Some(rec) = self.controls.records.get(&id) {
            let (text, placeholder, caret) = rec.state.display_parts();
            self.backend
                .redraw_text(rec.window, &text, &placeholder, caret, rec.focused);
        }
    }

    pub(super) fn reflow_controls(&mut self) -> bool {
        let mut dirty = false;
        let mut ids: Vec<WidgetId> = self.controls.records.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());
        for id in ids {
            let mut changed_win = None;
            if let Some(rec) = self.controls.records.get_mut(&id) {
                let rect = logical_to_x11_rect(rec.logical_frame, self.scale_factor);
                if rect != rec.physical_rect {
                    rec.physical_rect = rect;
                    changed_win = Some((rec.window, rect));
                }
            }
            if let Some((win, rect)) = changed_win {
                self.backend.configure_window(win, rect);
                self.redraw_control_window(id);
                dirty = true;
            }
        }
        dirty
    }

    pub(super) fn blur_control(&mut self, id: WidgetId) -> bool {
        let Some(rec) = self.controls.records.get_mut(&id) else {
            return false;
        };
        if rec.focused {
            rec.focused = false;
            self.backend.focus_parent();
            self.redraw_control_window(id);
            self.backend.flush();
        }
        true
    }

    pub(super) fn any_control_focused(&self) -> bool {
        self.controls.records.values().any(|rec| rec.focused)
    }

    pub(super) fn teardown_controls(&mut self) {
        let mut ids: Vec<WidgetId> = self.controls.records.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());
        for id in ids {
            if let Some(rec) = self.controls.records.remove(&id) {
                self.window_to_slot.remove(&rec.window);
                self.backend.destroy_window(rec.window);
            }
        }
    }

    pub(super) fn upsert_native_control_inner(
        &mut self,
        state: &NativeControlState,
    ) -> Result<(), NativeIslandError> {
        self.poll_destruction_events();
        if !self.parent_alive {
            return Err(NativeIslandError::PlatformCallFailed {
                op: "upsert_native_control",
                detail: "parent X11 window is no longer alive".into(),
            });
        }

        let needs_recreate = self
            .controls
            .records
            .get(&state.id)
            .is_some_and(|rec| !rec.state.same_class(&state.descriptor.kind));
        if needs_recreate {
            self.destroy_native_control_inner(state.id);
        }

        if let Some(rec) = self.controls.records.get_mut(&state.id) {
            let mut dirty = false;
            let mut needs_redraw = false;
            let win = rec.window;

            if rec.logical_frame != state.frame {
                rec.logical_frame = state.frame;
                let rect = logical_to_x11_rect(state.frame, self.scale_factor);
                if rect != rec.physical_rect {
                    rec.physical_rect = rect;
                    self.backend.configure_window(win, rect);
                    dirty = true;
                    needs_redraw = true;
                }
            }
            if rec.visible != state.visible {
                rec.visible = state.visible;
                if !state.visible && rec.focused {
                    rec.focused = false;
                    self.backend.focus_parent();
                }
                self.backend.set_window_visible(win, state.visible);
                dirty = true;
                if state.visible {
                    needs_redraw = true;
                }
            }

            let stale_revision =
                state.descriptor.sync_revision > 0 && state.descriptor.sync_revision < rec.revision;
            rec.revision = rec.revision.max(state.descriptor.sync_revision);

            if rec
                .state
                .sync_from_kind(&state.descriptor.kind, stale_revision)
            {
                dirty = true;
                needs_redraw = true;
            }
            if needs_redraw {
                self.redraw_control_window(state.id);
            }
            if dirty {
                self.backend.flush();
            }
            return Ok(());
        }

        let rect = logical_to_x11_rect(state.frame, self.scale_factor);
        let window = self.backend.create_child_window(rect)?;
        if !state.visible {
            self.backend.set_window_visible(window, false);
        }
        let ctrl_state = X11ControlState::from_kind(&state.descriptor.kind);
        let (text, placeholder, caret) = ctrl_state.display_parts();
        self.backend
            .redraw_text(window, &text, &placeholder, caret, false);
        self.backend.flush();

        self.window_to_slot
            .insert(window, X11WindowSlot::Control(state.id));
        self.controls.records.insert(
            state.id,
            X11ControlRecord {
                window,
                logical_frame: state.frame,
                physical_rect: rect,
                visible: state.visible,
                focused: false,
                revision: state.descriptor.sync_revision,
                state: ctrl_state,
            },
        );
        Ok(())
    }

    pub(super) fn destroy_native_control_inner(&mut self, id: WidgetId) {
        self.poll_destruction_events();
        let Some(rec) = self.controls.records.remove(&id) else {
            return;
        };
        self.window_to_slot.remove(&rec.window);
        if !self.parent_alive {
            return;
        }
        if rec.focused {
            self.backend.focus_parent();
        }
        self.backend.destroy_window(rec.window);
        self.backend.flush();
    }

    pub(super) fn handle_control_expose(&mut self, id: WidgetId) -> bool {
        if self.controls.records.contains_key(&id) {
            self.redraw_control_window(id);
            return true;
        }
        false
    }

    pub(super) fn handle_control_button_press(&mut self, id: WidgetId) -> bool {
        let Some(rec) = self.controls.records.get_mut(&id) else {
            return false;
        };
        let win = rec.window;
        if rec.state.is_disabled() {
            return false;
        }
        self.backend.focus_window(win);
        if !rec.focused {
            rec.focused = true;
            self.controls
                .pending_events
                .push(NativeControlEvent::Focused { widget_id: id });
        }
        if let Some(ev) = rec.state.on_button_press(id, &mut rec.revision) {
            self.controls.pending_events.push(ev);
        }
        self.redraw_control_window(id);
        true
    }

    pub(super) fn handle_control_focus(&mut self, id: WidgetId, focused: bool) -> bool {
        if let Some(rec) = self.controls.records.get_mut(&id)
            && rec.focused != focused
        {
            rec.focused = focused;
            self.controls.pending_events.push(if focused {
                NativeControlEvent::Focused { widget_id: id }
            } else {
                NativeControlEvent::Blurred { widget_id: id }
            });
            self.redraw_control_window(id);
            return true;
        }
        false
    }

    pub(super) fn handle_control_key_press(&mut self, id: WidgetId, input: &X11KeyInput) -> bool {
        let Some(rec) = self.controls.records.get_mut(&id) else {
            return false;
        };
        if rec.state.is_disabled() {
            return false;
        }
        if let Some(ev) = rec.state.on_key_press(id, input, &mut rec.revision) {
            self.controls.pending_events.push(ev);
        }
        self.redraw_control_window(id);
        true
    }

    pub(super) fn handle_control_destroyed(&mut self, id: WidgetId) {
        if let Some(rec) = self.controls.records.remove(&id)
            && rec.focused
        {
            self.controls
                .pending_events
                .push(NativeControlEvent::Blurred { widget_id: id });
        }
    }
}
