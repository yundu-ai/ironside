//! Pointer click, keyboard editing/navigation, and calendar stepping rules for X11 `.native()`
//! controls.

use ironside_core::native_control::{NativeControlEvent, NativeSelectOption};
use ironside_core::types::WidgetId;

use super::super::input::{X11KeyInput, apply_key_input};
use super::state::X11ControlState;

impl X11ControlState {
    /// Handles pointer click interaction (`Select` cycles next option, `Switch` toggles).
    pub(super) fn on_button_press(
        &mut self,
        id: WidgetId,
        revision: &mut u64,
    ) -> Option<NativeControlEvent> {
        if self.is_disabled() {
            return None;
        }
        match self {
            Self::Switch { checked, .. } => {
                *checked = !*checked;
                *revision = revision.saturating_add(1);
                Some(NativeControlEvent::SwitchToggled {
                    widget_id: id,
                    checked: *checked,
                    revision: *revision,
                })
            }
            Self::Select {
                options,
                selected_value,
                ..
            } => cycle_select(id, options, selected_value, 1, revision),
            _ => None,
        }
    }

    /// Handles X11 keyboard input across all 6 controls, returning an optional inbound event.
    pub(super) fn on_key_press(
        &mut self,
        id: WidgetId,
        input: &X11KeyInput,
        revision: &mut u64,
    ) -> Option<NativeControlEvent> {
        if self.is_disabled() {
            return None;
        }
        match self {
            Self::TextInput { value, caret, .. } => {
                if *input == X11KeyInput::Return {
                    return Some(NativeControlEvent::Submitted {
                        widget_id: id,
                        value: value.clone(),
                    });
                }
                if apply_key_input(value, caret, input) {
                    *revision = revision.saturating_add(1);
                    return Some(NativeControlEvent::TextChanged {
                        widget_id: id,
                        value: value.clone(),
                        revision: *revision,
                    });
                }
                None
            }
            Self::NumberInput {
                value,
                text,
                min,
                max,
                step,
                precision,
                caret,
                ..
            } => {
                let next_val = match input {
                    X11KeyInput::Up => Some((*value + *step).clamp(*min, *max)),
                    X11KeyInput::Down => Some((*value - *step).clamp(*min, *max)),
                    _ => {
                        if apply_key_input(text, caret, input)
                            && let Ok(parsed) = text.trim().parse::<f64>()
                            && parsed.is_finite()
                        {
                            Some(parsed.clamp(*min, *max))
                        } else {
                            None
                        }
                    }
                };
                if let Some(nv) = next_val
                    && (nv - *value).abs() > 1e-6
                {
                    *value = nv;
                    if matches!(input, X11KeyInput::Up | X11KeyInput::Down) {
                        *text = format!("{nv:.prec$}", prec = usize::from(*precision));
                        *caret = text.len();
                    }
                    *revision = revision.saturating_add(1);
                    return Some(NativeControlEvent::NumberChanged {
                        widget_id: id,
                        value: nv,
                        revision: *revision,
                    });
                }
                None
            }
            Self::TextArea {
                value,
                max_lines,
                caret,
                ..
            } => {
                let changed = if *input == X11KeyInput::Return {
                    let cur_lines = value.lines().count().max(1) as u32;
                    if max_lines.is_none_or(|limit| cur_lines < limit) {
                        let pos = (*caret).min(value.len());
                        value.insert(pos, '\n');
                        *caret = pos + 1;
                        true
                    } else {
                        false
                    }
                } else {
                    apply_key_input(value, caret, input)
                };
                if changed {
                    *revision = revision.saturating_add(1);
                    return Some(NativeControlEvent::TextChanged {
                        widget_id: id,
                        value: value.clone(),
                        revision: *revision,
                    });
                }
                None
            }
            Self::DatePicker {
                year, month, day, ..
            } => {
                let delta = match input {
                    X11KeyInput::Up | X11KeyInput::Right => 1,
                    X11KeyInput::Down | X11KeyInput::Left => -1,
                    _ => return None,
                };
                let (ny, nm, nd) = step_date(*year, *month, *day, delta);
                if (ny, nm, nd) != (*year, *month, *day) {
                    (*year, *month, *day) = (ny, nm, nd);
                    *revision = revision.saturating_add(1);
                    return Some(NativeControlEvent::DateChanged {
                        widget_id: id,
                        year: ny,
                        month: nm,
                        day: nd,
                        revision: *revision,
                    });
                }
                None
            }
            Self::Select {
                options,
                selected_value,
                ..
            } => match input {
                X11KeyInput::Down | X11KeyInput::Right => {
                    cycle_select(id, options, selected_value, 1, revision)
                }
                X11KeyInput::Up | X11KeyInput::Left => {
                    cycle_select(id, options, selected_value, -1, revision)
                }
                X11KeyInput::Text(s) if s == " " => {
                    cycle_select(id, options, selected_value, 1, revision)
                }
                _ => None,
            },
            Self::Switch { checked, .. } => {
                let toggle = *input == X11KeyInput::Return
                    || matches!(input, X11KeyInput::Text(s) if s == " ");
                if toggle {
                    *checked = !*checked;
                    *revision = revision.saturating_add(1);
                    return Some(NativeControlEvent::SwitchToggled {
                        widget_id: id,
                        checked: *checked,
                        revision: *revision,
                    });
                }
                None
            }
        }
    }
}

fn cycle_select(
    id: WidgetId,
    options: &[NativeSelectOption],
    selected_value: &mut String,
    delta: isize,
    revision: &mut u64,
) -> Option<NativeControlEvent> {
    if options.is_empty() {
        return None;
    }
    let cur = options
        .iter()
        .position(|o| o.value == *selected_value)
        .unwrap_or(0);
    let len = options.len() as isize;
    let next = (cur as isize + delta).rem_euclid(len) as usize;
    let next_val = &options[next].value;
    if *selected_value == *next_val {
        return None;
    }
    *selected_value = next_val.clone();
    *revision = revision.saturating_add(1);
    Some(NativeControlEvent::SelectionChanged {
        widget_id: id,
        value: selected_value.clone(),
        revision: *revision,
    })
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

pub(super) fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 30,
    }
}

fn step_date(year: i32, month: u8, day: u8, delta: i32) -> (i32, u8, u8) {
    if delta > 0 {
        let max_d = days_in_month(year, month);
        if day < max_d {
            (year, month, day + 1)
        } else if month < 12 {
            (year, month + 1, 1)
        } else {
            (year + 1, 1, 1)
        }
    } else if delta < 0 {
        if day > 1 {
            (year, month, day - 1)
        } else if month > 1 {
            let pm = month - 1;
            (year, pm, days_in_month(year, pm))
        } else {
            (year - 1, 12, 31)
        }
    } else {
        (year, month, day)
    }
}
