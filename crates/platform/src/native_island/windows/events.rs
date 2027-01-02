//! Inbound Win32 raw event routing for legacy `EDIT` fields, custom containers, and the 6
//! unified `.native()` controls.

use super::super::NativeIslandEvent;
use super::codec::{Win32Backend, Win32RawEvent, decode_utf16_slice};
use super::controls::{WIN32_EN_CHANGE, WIN32_EN_KILLFOCUS, WIN32_EN_SETFOCUS};
use super::model::{Win32HostCore, Win32ViewSlot};

impl<B: Win32Backend> Win32HostCore<B> {
    /// Pumps all queued raw Win32 backend notifications into both legacy island and unified
    /// native control queues so neither stream can starve or drop events regardless of poll order.
    pub(super) fn pump_raw_events(&mut self) {
        let raw_events = self.backend.drain_raw_events();
        for event in raw_events {
            match event {
                Win32RawEvent::ParentDestroyed => {
                    self.parent_alive = false;
                    self.subclass_installed = false;
                    self.fields.clear();
                    self.custom_views.clear();
                    self.controls.records.clear();
                    self.handle_to_slot.clear();
                }
                Win32RawEvent::Focused { handle } => {
                    if !self.tearing_down && self.parent_alive {
                        self.dispatch_focus(handle, true);
                    }
                }
                Win32RawEvent::Blurred { handle } => {
                    if !self.tearing_down && self.parent_alive {
                        self.dispatch_focus(handle, false);
                    }
                }
                Win32RawEvent::TextChanged { handle } => {
                    if !self.tearing_down && self.parent_alive {
                        self.dispatch_edit_text_changed(handle);
                    }
                }
                Win32RawEvent::Command {
                    handle,
                    notify_code,
                } => {
                    if self.tearing_down || !self.parent_alive {
                        continue;
                    }
                    match self.handle_to_slot.get(&handle).copied() {
                        Some(Win32ViewSlot::Control(id)) => {
                            self.handle_control_command(id, notify_code);
                        }
                        Some(Win32ViewSlot::Edit(_)) => match notify_code {
                            WIN32_EN_CHANGE => self.dispatch_edit_text_changed(handle),
                            WIN32_EN_SETFOCUS => self.dispatch_focus(handle, true),
                            WIN32_EN_KILLFOCUS => self.dispatch_focus(handle, false),
                            _ => {}
                        },
                        Some(Win32ViewSlot::CustomView(_)) | None => {}
                    }
                }
                Win32RawEvent::DateTimeChanged {
                    handle,
                    year,
                    month,
                    day,
                } => {
                    if !self.tearing_down
                        && self.parent_alive
                        && let Some(Win32ViewSlot::Control(id)) =
                            self.handle_to_slot.get(&handle).copied()
                    {
                        self.handle_control_date_changed(id, year, month, day);
                    }
                }
                Win32RawEvent::NotifyFocus { handle, focused } => {
                    if !self.tearing_down
                        && self.parent_alive
                        && let Some(Win32ViewSlot::Control(id)) =
                            self.handle_to_slot.get(&handle).copied()
                    {
                        self.handle_control_focus(id, focused);
                    }
                }
            }
        }
    }

    fn dispatch_focus(&mut self, handle: B::Handle, focused: bool) {
        match self.handle_to_slot.get(&handle).copied() {
            Some(Win32ViewSlot::Edit(id)) => {
                if let Some(rec) = self.fields.get_mut(&id) {
                    rec.focused = focused;
                    self.pending_island_events.push(if focused {
                        NativeIslandEvent::Focused { id }
                    } else {
                        NativeIslandEvent::Blurred { id }
                    });
                }
            }
            Some(Win32ViewSlot::CustomView(id)) => {
                if let Some(rec) = self.custom_views.get_mut(&id) {
                    rec.focused = focused;
                    self.pending_island_events.push(if focused {
                        NativeIslandEvent::Focused { id }
                    } else {
                        NativeIslandEvent::Blurred { id }
                    });
                }
            }
            Some(Win32ViewSlot::Control(id)) => {
                self.handle_control_focus(id, focused);
            }
            None => {}
        }
    }

    fn dispatch_edit_text_changed(&mut self, handle: B::Handle) {
        if let Some(Win32ViewSlot::Edit(id)) = self.handle_to_slot.get(&handle).copied() {
            let utf16 = self.backend.get_edit_text(handle);
            let text = decode_utf16_slice(&utf16);
            if let Some(record) = self.fields.get_mut(&id)
                && record.last_text != text
            {
                record.last_text = text.clone();
                self.pending_island_events
                    .push(NativeIslandEvent::TextChanged { id, value: text });
            }
        }
    }
}
