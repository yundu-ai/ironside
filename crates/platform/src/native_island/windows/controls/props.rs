//! Property initialization and diffed bidirectional sync for Win32 `.native()` controls.

use ironside_core::native_control::{KeyboardKind, NativeControlKind};

use super::super::codec::{Win32Backend, Win32ControlClass, encode_utf16_null};
use super::Win32ControlMirror;

/// Maps a unified [`NativeControlKind`] into its concrete Win32 child control class.
pub fn win32_class_for_kind(kind: &NativeControlKind) -> Win32ControlClass {
    match kind {
        NativeControlKind::TextInput { keyboard, .. } => Win32ControlClass::SingleLineEdit {
            password: *keyboard == KeyboardKind::Password,
        },
        NativeControlKind::NumberInput { .. } => {
            Win32ControlClass::SingleLineEdit { password: false }
        }
        NativeControlKind::TextArea { .. } => Win32ControlClass::MultiLineEdit,
        NativeControlKind::DatePicker { mode, .. } => {
            Win32ControlClass::DateTimePicker { mode: *mode }
        }
        NativeControlKind::Select { .. } => Win32ControlClass::ComboBox,
        NativeControlKind::Switch { .. } => Win32ControlClass::CheckBox,
    }
}

pub(super) fn init_control_props<B: Win32Backend>(
    backend: &mut B,
    handle: B::Handle,
    kind: &NativeControlKind,
) -> Win32ControlMirror {
    match kind {
        NativeControlKind::TextInput {
            value,
            placeholder,
            keyboard,
            disabled,
            ..
        } => {
            backend.set_edit_text(handle, &encode_utf16_null(value));
            backend.set_control_placeholder(handle, &encode_utf16_null(placeholder));
            backend.set_control_enabled(handle, !disabled);
            Win32ControlMirror::TextInput {
                password: *keyboard == KeyboardKind::Password,
                last_value: value.clone(),
                placeholder: placeholder.clone(),
                disabled: *disabled,
            }
        }
        NativeControlKind::NumberInput {
            value,
            min,
            max,
            precision,
            disabled,
            ..
        } => {
            let formatted = format!("{value:.prec$}", prec = usize::from(*precision));
            backend.set_edit_text(handle, &encode_utf16_null(&formatted));
            backend.set_control_enabled(handle, !disabled);
            Win32ControlMirror::NumberInput {
                min: *min,
                max: *max,
                precision: *precision,
                last_value: *value,
                disabled: *disabled,
            }
        }
        NativeControlKind::TextArea {
            value,
            placeholder,
            disabled,
            ..
        } => {
            backend.set_edit_text(handle, &encode_utf16_null(value));
            backend.set_control_placeholder(handle, &encode_utf16_null(placeholder));
            backend.set_control_enabled(handle, !disabled);
            Win32ControlMirror::TextArea {
                last_value: value.clone(),
                placeholder: placeholder.clone(),
                disabled: *disabled,
            }
        }
        NativeControlKind::DatePicker {
            year,
            month,
            day,
            mode,
            disabled,
        } => {
            backend.set_date_time(handle, *year, *month, *day);
            backend.set_control_enabled(handle, !disabled);
            Win32ControlMirror::DatePicker {
                mode: *mode,
                last_ymd: (*year, *month, *day),
                disabled: *disabled,
            }
        }
        NativeControlKind::Select {
            options,
            selected_value,
            disabled,
            ..
        } => {
            let labels: Vec<Vec<u16>> = options
                .iter()
                .map(|o| encode_utf16_null(&o.label))
                .collect();
            let sel = options.iter().position(|o| o.value == *selected_value);
            backend.set_combo_items(handle, &labels, sel);
            backend.set_control_enabled(handle, !disabled);
            Win32ControlMirror::Select {
                options: options.clone(),
                last_value: selected_value.clone(),
                disabled: *disabled,
            }
        }
        NativeControlKind::Switch {
            checked,
            label,
            disabled,
        } => {
            backend.set_edit_text(handle, &encode_utf16_null(label));
            backend.set_checkbox_checked(handle, *checked);
            backend.set_control_enabled(handle, !disabled);
            Win32ControlMirror::Switch {
                last_checked: *checked,
                label: label.clone(),
                disabled: *disabled,
            }
        }
    }
}

pub(super) fn sync_mirror_props<B: Win32Backend>(
    backend: &mut B,
    handle: B::Handle,
    mirror: &mut Win32ControlMirror,
    kind: &NativeControlKind,
    stale_revision: bool,
) {
    match (mirror, kind) {
        (
            Win32ControlMirror::TextInput {
                last_value,
                placeholder,
                disabled,
                ..
            },
            NativeControlKind::TextInput {
                value,
                placeholder: next_ph,
                disabled: next_dis,
                ..
            },
        ) => {
            if *disabled != *next_dis {
                *disabled = *next_dis;
                backend.set_control_enabled(handle, !next_dis);
            }
            if *placeholder != *next_ph {
                *placeholder = next_ph.clone();
                backend.set_control_placeholder(handle, &encode_utf16_null(next_ph));
            }
            if !stale_revision && *last_value != *value {
                *last_value = value.clone();
                backend.set_edit_text(handle, &encode_utf16_null(value));
            }
        }
        (
            Win32ControlMirror::NumberInput {
                min,
                max,
                precision,
                last_value,
                disabled,
            },
            NativeControlKind::NumberInput {
                value,
                min: nmin,
                max: nmax,
                precision: nprec,
                disabled: next_dis,
                ..
            },
        ) => {
            (*min, *max, *precision) = (*nmin, *nmax, *nprec);
            if *disabled != *next_dis {
                *disabled = *next_dis;
                backend.set_control_enabled(handle, !next_dis);
            }
            if !stale_revision && (*last_value - *value).abs() > 1e-6 {
                *last_value = *value;
                let text = format!("{value:.prec$}", prec = usize::from(*nprec));
                backend.set_edit_text(handle, &encode_utf16_null(&text));
            }
        }
        (
            Win32ControlMirror::TextArea {
                last_value,
                placeholder,
                disabled,
            },
            NativeControlKind::TextArea {
                value,
                placeholder: next_ph,
                disabled: next_dis,
                ..
            },
        ) => {
            if *disabled != *next_dis {
                *disabled = *next_dis;
                backend.set_control_enabled(handle, !next_dis);
            }
            if *placeholder != *next_ph {
                *placeholder = next_ph.clone();
                backend.set_control_placeholder(handle, &encode_utf16_null(next_ph));
            }
            if !stale_revision && *last_value != *value {
                *last_value = value.clone();
                backend.set_edit_text(handle, &encode_utf16_null(value));
            }
        }
        (
            Win32ControlMirror::DatePicker {
                last_ymd, disabled, ..
            },
            NativeControlKind::DatePicker {
                year,
                month,
                day,
                disabled: next_dis,
                ..
            },
        ) => {
            if *disabled != *next_dis {
                *disabled = *next_dis;
                backend.set_control_enabled(handle, !next_dis);
            }
            if !stale_revision && *last_ymd != (*year, *month, *day) {
                *last_ymd = (*year, *month, *day);
                backend.set_date_time(handle, *year, *month, *day);
            }
        }
        (
            Win32ControlMirror::Select {
                options,
                last_value,
                disabled,
            },
            NativeControlKind::Select {
                options: next_opts,
                selected_value,
                disabled: next_dis,
                ..
            },
        ) => {
            if *disabled != *next_dis {
                *disabled = *next_dis;
                backend.set_control_enabled(handle, !next_dis);
            }
            if !stale_revision && (*options != *next_opts || *last_value != *selected_value) {
                *options = next_opts.clone();
                *last_value = selected_value.clone();
                let labels: Vec<Vec<u16>> = next_opts
                    .iter()
                    .map(|o| encode_utf16_null(&o.label))
                    .collect();
                let sel = next_opts.iter().position(|o| o.value == *selected_value);
                backend.set_combo_items(handle, &labels, sel);
            }
        }
        (
            Win32ControlMirror::Switch {
                last_checked,
                label,
                disabled,
            },
            NativeControlKind::Switch {
                checked,
                label: next_label,
                disabled: next_dis,
            },
        ) => {
            if *disabled != *next_dis {
                *disabled = *next_dis;
                backend.set_control_enabled(handle, !next_dis);
            }
            if *label != *next_label {
                *label = next_label.clone();
                backend.set_edit_text(handle, &encode_utf16_null(next_label));
            }
            if !stale_revision && *last_checked != *checked {
                *last_checked = *checked;
                backend.set_checkbox_checked(handle, *checked);
            }
        }
        _ => {}
    }
}
