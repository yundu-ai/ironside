//! Per-control state mirror, diffed property sync, and display formatting for all 6 Linux X11
//! unified `.native()` controls (ADR-0041).

use ironside_core::native_control::{
    DatePickerMode, KeyboardKind, NativeControlKind, NativeSelectOption,
};

use super::interact::days_in_month;

#[derive(Debug, Clone)]
pub(super) enum X11ControlState {
    TextInput {
        value: String,
        placeholder: String,
        password: bool,
        caret: usize,
        disabled: bool,
    },
    NumberInput {
        value: f64,
        text: String,
        min: f64,
        max: f64,
        step: f64,
        precision: u8,
        caret: usize,
        disabled: bool,
    },
    TextArea {
        value: String,
        placeholder: String,
        max_lines: Option<u32>,
        caret: usize,
        disabled: bool,
    },
    DatePicker {
        year: i32,
        month: u8,
        day: u8,
        mode: DatePickerMode,
        disabled: bool,
    },
    Select {
        options: Vec<NativeSelectOption>,
        selected_value: String,
        placeholder: String,
        disabled: bool,
    },
    Switch {
        checked: bool,
        label: String,
        disabled: bool,
    },
}

impl X11ControlState {
    pub(super) fn from_kind(kind: &NativeControlKind) -> Self {
        match kind {
            NativeControlKind::TextInput {
                value,
                placeholder,
                keyboard,
                disabled,
                ..
            } => Self::TextInput {
                caret: value.len(),
                value: value.clone(),
                placeholder: placeholder.clone(),
                password: *keyboard == KeyboardKind::Password,
                disabled: *disabled,
            },
            NativeControlKind::NumberInput {
                value,
                min,
                max,
                step,
                precision,
                disabled,
            } => {
                let text = format!("{value:.prec$}", prec = usize::from(*precision));
                Self::NumberInput {
                    caret: text.len(),
                    value: *value,
                    text,
                    min: *min,
                    max: *max,
                    step: *step,
                    precision: *precision,
                    disabled: *disabled,
                }
            }
            NativeControlKind::TextArea {
                value,
                placeholder,
                max_lines,
                disabled,
            } => Self::TextArea {
                caret: value.len(),
                value: value.clone(),
                placeholder: placeholder.clone(),
                max_lines: *max_lines,
                disabled: *disabled,
            },
            NativeControlKind::DatePicker {
                year,
                month,
                day,
                mode,
                disabled,
            } => {
                let cm = (*month).clamp(1, 12);
                Self::DatePicker {
                    year: *year,
                    month: cm,
                    day: (*day).clamp(1, days_in_month(*year, cm)),
                    mode: *mode,
                    disabled: *disabled,
                }
            }
            NativeControlKind::Select {
                options,
                selected_value,
                placeholder,
                disabled,
            } => Self::Select {
                options: options.clone(),
                selected_value: selected_value.clone(),
                placeholder: placeholder.clone(),
                disabled: *disabled,
            },
            NativeControlKind::Switch {
                checked,
                label,
                disabled,
            } => Self::Switch {
                checked: *checked,
                label: label.clone(),
                disabled: *disabled,
            },
        }
    }

    pub(super) fn same_class(&self, kind: &NativeControlKind) -> bool {
        matches!(
            (self, kind),
            (Self::TextInput { .. }, NativeControlKind::TextInput { .. })
                | (
                    Self::NumberInput { .. },
                    NativeControlKind::NumberInput { .. }
                )
                | (Self::TextArea { .. }, NativeControlKind::TextArea { .. })
                | (
                    Self::DatePicker { .. },
                    NativeControlKind::DatePicker { .. }
                )
                | (Self::Select { .. }, NativeControlKind::Select { .. })
                | (Self::Switch { .. }, NativeControlKind::Switch { .. })
        )
    }

    pub(super) fn is_disabled(&self) -> bool {
        match *self {
            Self::TextInput { disabled, .. }
            | Self::NumberInput { disabled, .. }
            | Self::TextArea { disabled, .. }
            | Self::DatePicker { disabled, .. }
            | Self::Select { disabled, .. }
            | Self::Switch { disabled, .. } => disabled,
        }
    }

    /// Synchronizes Rust-side descriptor properties into the X11 mirror while honoring
    /// `stale_revision` echo suppression. Returns `true` when the child window must redraw.
    pub(super) fn sync_from_kind(
        &mut self,
        kind: &NativeControlKind,
        stale_revision: bool,
    ) -> bool {
        let mut dirty = false;
        match (self, kind) {
            (
                Self::TextInput {
                    value,
                    placeholder,
                    password,
                    caret,
                    disabled,
                },
                NativeControlKind::TextInput {
                    value: nv,
                    placeholder: nph,
                    keyboard,
                    disabled: ndis,
                    ..
                },
            ) => {
                let npw = *keyboard == KeyboardKind::Password;
                if *password != npw || *placeholder != *nph || *disabled != *ndis {
                    *password = npw;
                    *placeholder = nph.clone();
                    *disabled = *ndis;
                    dirty = true;
                }
                if !stale_revision && *value != *nv {
                    *value = nv.clone();
                    *caret = value.len();
                    dirty = true;
                }
            }
            (
                Self::NumberInput {
                    value,
                    text,
                    min,
                    max,
                    step,
                    precision,
                    caret,
                    disabled,
                },
                NativeControlKind::NumberInput {
                    value: nv,
                    min: nmin,
                    max: nmax,
                    step: nstep,
                    precision: nprec,
                    disabled: ndis,
                },
            ) => {
                if *disabled != *ndis || *precision != *nprec {
                    dirty = true;
                }
                (*min, *max, *step, *precision, *disabled) = (*nmin, *nmax, *nstep, *nprec, *ndis);
                if !stale_revision && (*value - *nv).abs() > 1e-6 {
                    *value = *nv;
                    *text = format!("{nv:.prec$}", prec = usize::from(*nprec));
                    *caret = text.len();
                    dirty = true;
                }
            }
            (
                Self::TextArea {
                    value,
                    placeholder,
                    max_lines,
                    caret,
                    disabled,
                },
                NativeControlKind::TextArea {
                    value: nv,
                    placeholder: nph,
                    max_lines: nml,
                    disabled: ndis,
                },
            ) => {
                if *placeholder != *nph || *max_lines != *nml || *disabled != *ndis {
                    *placeholder = nph.clone();
                    *max_lines = *nml;
                    *disabled = *ndis;
                    dirty = true;
                }
                if !stale_revision && *value != *nv {
                    *value = nv.clone();
                    *caret = value.len();
                    dirty = true;
                }
            }
            (
                Self::DatePicker {
                    year,
                    month,
                    day,
                    mode,
                    disabled,
                },
                NativeControlKind::DatePicker {
                    year: ny,
                    month: nm,
                    day: nd,
                    mode: nmode,
                    disabled: ndis,
                },
            ) => {
                if *mode != *nmode || *disabled != *ndis {
                    *mode = *nmode;
                    *disabled = *ndis;
                    dirty = true;
                }
                let cm = (*nm).clamp(1, 12);
                let cd = (*nd).clamp(1, days_in_month(*ny, cm));
                if !stale_revision && (*year, *month, *day) != (*ny, cm, cd) {
                    (*year, *month, *day) = (*ny, cm, cd);
                    dirty = true;
                }
            }
            (
                Self::Select {
                    options,
                    selected_value,
                    placeholder,
                    disabled,
                },
                NativeControlKind::Select {
                    options: nopts,
                    selected_value: nsel,
                    placeholder: nph,
                    disabled: ndis,
                },
            ) => {
                if *placeholder != *nph || *disabled != *ndis {
                    *placeholder = nph.clone();
                    *disabled = *ndis;
                    dirty = true;
                }
                if !stale_revision && (*options != *nopts || *selected_value != *nsel) {
                    *options = nopts.clone();
                    *selected_value = nsel.clone();
                    dirty = true;
                }
            }
            (
                Self::Switch {
                    checked,
                    label,
                    disabled,
                },
                NativeControlKind::Switch {
                    checked: nchk,
                    label: nlbl,
                    disabled: ndis,
                },
            ) => {
                if *label != *nlbl || *disabled != *ndis {
                    *label = nlbl.clone();
                    *disabled = *ndis;
                    dirty = true;
                }
                if !stale_revision && *checked != *nchk {
                    *checked = *nchk;
                    dirty = true;
                }
            }
            _ => {}
        }
        dirty
    }

    /// Formats `(display_text, placeholder, caret_byte_offset)` for X11 `redraw_text`.
    pub(super) fn display_parts(&self) -> (String, String, usize) {
        match self {
            Self::TextInput {
                value,
                placeholder,
                password,
                caret,
                ..
            } => {
                if *password {
                    let masked = "*".repeat(value.chars().count());
                    let c = value
                        .get(..(*caret).min(value.len()))
                        .map_or(0, |s| s.chars().count());
                    (masked, placeholder.clone(), c)
                } else {
                    (value.clone(), placeholder.clone(), *caret)
                }
            }
            Self::NumberInput { text, caret, .. } => (text.clone(), String::new(), *caret),
            Self::TextArea {
                value,
                placeholder,
                caret,
                ..
            } => (value.replace('\n', " / "), placeholder.clone(), *caret),
            Self::DatePicker {
                year, month, day, ..
            } => {
                let s = format!("{year:04}-{month:02}-{day:02}");
                let len = s.len();
                (s, String::new(), len)
            }
            Self::Select {
                options,
                selected_value,
                placeholder,
                ..
            } => {
                let label = options
                    .iter()
                    .find(|o| o.value == *selected_value)
                    .map(|o| format!("{} [v]", o.label))
                    .unwrap_or_default();
                let len = label.len();
                (label, placeholder.clone(), len)
            }
            Self::Switch { checked, label, .. } => {
                let tag = if *checked { "[ON]" } else { "[OFF]" };
                let s = if label.is_empty() {
                    tag.to_string()
                } else {
                    format!("{tag} {label}")
                };
                let len = s.len();
                (s, String::new(), len)
            }
        }
    }
}
