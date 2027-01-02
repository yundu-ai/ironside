//! X11 inbound event dispatch, destruction reconciliation, and teardown for [`X11HostCore`].

use ironside_core::types::WidgetId;

use super::super::NativeIslandEvent;
use super::backend::{X11Backend, X11RawEvent};
use super::input::apply_key_input;
use super::model::{X11HostCore, X11WindowSlot};

impl<B: X11Backend> X11HostCore<B> {
    pub(super) fn poll_destruction_events(&mut self) {
        let polled = self.backend.poll_raw_events();
        let mut blurred = Vec::new();
        for ev in polled {
            match ev {
                X11RawEvent::ParentDestroyed => {
                    self.parent_alive = false;
                    self.clear_all_maps();
                }
                X11RawEvent::DestroyNotify { window } => {
                    self.remove_destroyed_window(window, &mut blurred);
                }
                other => self.pending_events.push(other),
            }
        }
        self.pending_outbound.extend(blurred);
    }

    pub(super) fn cleanup_all(&mut self) {
        self.poll_destruction_events();
        self.pending_events.clear();
        self.pending_outbound.clear();
        self.controls.pending_events.clear();
        if !self.parent_alive
            || (self.fields.is_empty()
                && self.custom_views.is_empty()
                && self.controls.records.is_empty())
        {
            self.clear_all_maps();
            return;
        }
        let mut field_ids: Vec<WidgetId> = self.fields.keys().copied().collect();
        field_ids.sort_by_key(|id| id.as_u64());
        let mut custom_ids: Vec<WidgetId> = self.custom_views.keys().copied().collect();
        custom_ids.sort_by_key(|id| id.as_u64());

        let any_focused = field_ids
            .iter()
            .any(|id| self.fields.get(id).is_some_and(|rec| rec.focused))
            || custom_ids
                .iter()
                .any(|id| self.custom_views.get(id).is_some_and(|rec| rec.focused))
            || self.any_control_focused();
        if any_focused {
            self.backend.focus_parent();
        }

        for id in field_ids {
            if let Some(rec) = self.fields.remove(&id) {
                self.window_to_slot.remove(&rec.window);
                self.backend.destroy_window(rec.window);
            }
        }
        for id in custom_ids {
            if let Some(rec) = self.custom_views.remove(&id) {
                self.window_to_slot.remove(&rec.window);
                self.backend.destroy_window(rec.window);
            }
        }
        self.teardown_controls();
        self.backend.flush();
    }

    /// Pumps all queued X11 events into both legacy island and unified `.native()` control queues.
    pub(super) fn pump_raw_events(&mut self) {
        let mut raw_events = std::mem::take(&mut self.pending_events);
        raw_events.extend(self.backend.poll_raw_events());
        let mut out = std::mem::take(&mut self.pending_outbound);
        let mut needs_flush = false;

        for event in raw_events {
            match event {
                X11RawEvent::ParentDestroyed => {
                    self.parent_alive = false;
                    self.clear_all_maps();
                }
                X11RawEvent::DestroyNotify { window } => {
                    self.remove_destroyed_window(window, &mut out);
                }
                X11RawEvent::Expose { window } => match self.window_to_slot.get(&window).copied() {
                    Some(X11WindowSlot::TextField(id)) => {
                        if let Some(rec) = self.fields.get(&id) {
                            self.backend.redraw_text(
                                rec.window,
                                &rec.text,
                                &rec.placeholder,
                                rec.caret,
                                rec.focused,
                            );
                            needs_flush = true;
                        }
                    }
                    Some(X11WindowSlot::Control(id)) => {
                        needs_flush |= self.handle_control_expose(id);
                    }
                    Some(X11WindowSlot::CustomView(_)) | None => {}
                },
                X11RawEvent::ButtonPress { window } => {
                    match self.window_to_slot.get(&window).copied() {
                        Some(X11WindowSlot::TextField(id)) => {
                            if let Some(rec) = self.fields.get_mut(&id) {
                                self.backend.focus_window(rec.window);
                                if !rec.focused {
                                    rec.focused = true;
                                    out.push(NativeIslandEvent::Focused { id });
                                }
                                self.backend.redraw_text(
                                    rec.window,
                                    &rec.text,
                                    &rec.placeholder,
                                    rec.caret,
                                    true,
                                );
                                needs_flush = true;
                            }
                        }
                        Some(X11WindowSlot::CustomView(id)) => {
                            if let Some(rec) = self.custom_views.get_mut(&id) {
                                self.backend.focus_window(rec.window);
                                if !rec.focused {
                                    rec.focused = true;
                                    out.push(NativeIslandEvent::Focused { id });
                                }
                                needs_flush = true;
                            }
                        }
                        Some(X11WindowSlot::Control(id)) => {
                            needs_flush |= self.handle_control_button_press(id);
                        }
                        None => {}
                    }
                }
                X11RawEvent::FocusIn { window } => {
                    needs_flush |= self.apply_focus_event(window, true, &mut out);
                }
                X11RawEvent::FocusOut { window } => {
                    needs_flush |= self.apply_focus_event(window, false, &mut out);
                }
                X11RawEvent::KeyPress { window, input } => {
                    match self.window_to_slot.get(&window).copied() {
                        Some(X11WindowSlot::TextField(id)) => {
                            if let Some(rec) = self.fields.get_mut(&id) {
                                let changed =
                                    apply_key_input(&mut rec.text, &mut rec.caret, &input);
                                self.backend.redraw_text(
                                    rec.window,
                                    &rec.text,
                                    &rec.placeholder,
                                    rec.caret,
                                    rec.focused,
                                );
                                needs_flush = true;
                                if changed {
                                    out.push(NativeIslandEvent::TextChanged {
                                        id,
                                        value: rec.text.clone(),
                                    });
                                }
                            }
                        }
                        Some(X11WindowSlot::Control(id)) => {
                            needs_flush |= self.handle_control_key_press(id, &input);
                        }
                        Some(X11WindowSlot::CustomView(_)) | None => {}
                    }
                }
            }
        }

        if needs_flush && self.parent_alive {
            self.backend.flush();
        }
        self.pending_outbound = out;
    }

    fn apply_focus_event(
        &mut self,
        window: B::WindowId,
        focused: bool,
        out: &mut Vec<NativeIslandEvent>,
    ) -> bool {
        match self.window_to_slot.get(&window).copied() {
            Some(X11WindowSlot::TextField(id)) => {
                if let Some(rec) = self.fields.get_mut(&id)
                    && rec.focused != focused
                {
                    rec.focused = focused;
                    out.push(if focused {
                        NativeIslandEvent::Focused { id }
                    } else {
                        NativeIslandEvent::Blurred { id }
                    });
                    self.backend.redraw_text(
                        rec.window,
                        &rec.text,
                        &rec.placeholder,
                        rec.caret,
                        focused,
                    );
                    return true;
                }
            }
            Some(X11WindowSlot::CustomView(id)) => {
                if let Some(rec) = self.custom_views.get_mut(&id)
                    && rec.focused != focused
                {
                    rec.focused = focused;
                    out.push(if focused {
                        NativeIslandEvent::Focused { id }
                    } else {
                        NativeIslandEvent::Blurred { id }
                    });
                }
            }
            Some(X11WindowSlot::Control(id)) => {
                return self.handle_control_focus(id, focused);
            }
            None => {}
        }
        false
    }
}
