//! Win32 `WM_COMMAND` (`EN_*`, `CBN_*`, `BN_*`) and `WM_NOTIFY` (`DTN_DATETIMECHANGE`, `NM_*`)
//! inbound notification translation into [`NativeControlEvent`].

use ironside_core::native_control::NativeControlEvent;
use ironside_core::types::WidgetId;

use super::super::codec::{Win32Backend, Win32ControlClass, decode_utf16_slice};
use super::super::model::Win32HostCore;
use super::Win32ControlMirror;

pub const WIN32_BN_CLICKED: u32 = 0;
pub const WIN32_CBN_SELCHANGE: u32 = 1;
pub const WIN32_CBN_SETFOCUS: u32 = 3;
pub const WIN32_CBN_KILLFOCUS: u32 = 4;
pub const WIN32_BN_SETFOCUS: u32 = 6;
pub const WIN32_BN_KILLFOCUS: u32 = 7;
pub const WIN32_EN_SETFOCUS: u32 = 0x0100;
pub const WIN32_EN_KILLFOCUS: u32 = 0x0200;
pub const WIN32_EN_CHANGE: u32 = 0x0300;

impl<B: Win32Backend> Win32HostCore<B> {
    pub(in crate::native_island::windows) fn handle_control_command(
        &mut self,
        id: WidgetId,
        notify_code: u32,
    ) {
        let Some(rec) = self.controls.records.get_mut(&id) else {
            return;
        };
        let handle = rec.handle;
        let class = rec.mirror.class();
        match (class, notify_code) {
            (
                Win32ControlClass::SingleLineEdit { .. } | Win32ControlClass::MultiLineEdit,
                WIN32_EN_SETFOCUS,
            )
            | (Win32ControlClass::ComboBox, WIN32_CBN_SETFOCUS)
            | (Win32ControlClass::CheckBox, WIN32_BN_SETFOCUS) => {
                if !rec.focused {
                    rec.focused = true;
                    self.controls
                        .pending_events
                        .push(NativeControlEvent::Focused { widget_id: id });
                }
            }
            (
                Win32ControlClass::SingleLineEdit { .. } | Win32ControlClass::MultiLineEdit,
                WIN32_EN_KILLFOCUS,
            )
            | (Win32ControlClass::ComboBox, WIN32_CBN_KILLFOCUS)
            | (Win32ControlClass::CheckBox, WIN32_BN_KILLFOCUS) => {
                if rec.focused {
                    rec.focused = false;
                    self.controls
                        .pending_events
                        .push(NativeControlEvent::Blurred { widget_id: id });
                }
            }
            (
                Win32ControlClass::SingleLineEdit { .. } | Win32ControlClass::MultiLineEdit,
                WIN32_EN_CHANGE,
            ) => {
                let utf16 = self.backend.get_edit_text(handle);
                let text = decode_utf16_slice(&utf16);
                match &mut rec.mirror {
                    Win32ControlMirror::TextInput { last_value, .. }
                    | Win32ControlMirror::TextArea { last_value, .. } => {
                        if *last_value != text {
                            *last_value = text.clone();
                            rec.revision = rec.revision.saturating_add(1);
                            self.controls
                                .pending_events
                                .push(NativeControlEvent::TextChanged {
                                    widget_id: id,
                                    value: text,
                                    revision: rec.revision,
                                });
                        }
                    }
                    Win32ControlMirror::NumberInput {
                        min,
                        max,
                        last_value,
                        ..
                    } => {
                        if let Ok(parsed) = text.trim().parse::<f64>()
                            && parsed.is_finite()
                        {
                            let clamped = parsed.clamp(*min, *max);
                            if (clamped - *last_value).abs() > 1e-6 {
                                *last_value = clamped;
                                rec.revision = rec.revision.saturating_add(1);
                                self.controls.pending_events.push(
                                    NativeControlEvent::NumberChanged {
                                        widget_id: id,
                                        value: clamped,
                                        revision: rec.revision,
                                    },
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
            (Win32ControlClass::ComboBox, WIN32_CBN_SELCHANGE) => {
                if let Win32ControlMirror::Select {
                    options,
                    last_value,
                    ..
                } = &mut rec.mirror
                    && let Some(idx) = self.backend.get_combo_selection(handle)
                    && let Some(opt) = options.get(idx)
                    && opt.value != *last_value
                {
                    *last_value = opt.value.clone();
                    rec.revision = rec.revision.saturating_add(1);
                    self.controls
                        .pending_events
                        .push(NativeControlEvent::SelectionChanged {
                            widget_id: id,
                            value: opt.value.clone(),
                            revision: rec.revision,
                        });
                }
            }
            (Win32ControlClass::CheckBox, WIN32_BN_CLICKED) => {
                if let Win32ControlMirror::Switch { last_checked, .. } = &mut rec.mirror {
                    let checked = self.backend.get_checkbox_checked(handle);
                    if checked != *last_checked {
                        *last_checked = checked;
                        rec.revision = rec.revision.saturating_add(1);
                        self.controls
                            .pending_events
                            .push(NativeControlEvent::SwitchToggled {
                                widget_id: id,
                                checked,
                                revision: rec.revision,
                            });
                    }
                }
            }
            _ => {}
        }
    }

    pub(in crate::native_island::windows) fn handle_control_date_changed(
        &mut self,
        id: WidgetId,
        year: i32,
        month: u8,
        day: u8,
    ) {
        let Some(rec) = self.controls.records.get_mut(&id) else {
            return;
        };
        if let Win32ControlMirror::DatePicker { last_ymd, .. } = &mut rec.mirror {
            let ymd = (year, month.clamp(1, 12), day.clamp(1, 31));
            if ymd != *last_ymd {
                *last_ymd = ymd;
                rec.revision = rec.revision.saturating_add(1);
                self.controls
                    .pending_events
                    .push(NativeControlEvent::DateChanged {
                        widget_id: id,
                        year: ymd.0,
                        month: ymd.1,
                        day: ymd.2,
                        revision: rec.revision,
                    });
            }
        }
    }

    pub(in crate::native_island::windows) fn handle_control_focus(
        &mut self,
        id: WidgetId,
        focused: bool,
    ) {
        if let Some(rec) = self.controls.records.get_mut(&id)
            && rec.focused != focused
        {
            rec.focused = focused;
            self.controls.pending_events.push(if focused {
                NativeControlEvent::Focused { widget_id: id }
            } else {
                NativeControlEvent::Blurred { widget_id: id }
            });
        }
    }
}
