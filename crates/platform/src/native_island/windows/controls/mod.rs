//! Pure-Rust Win32 registry and lifecycle coordinator for all 6 unified `.native()` controls
//! (ADR-0041): `EDIT` (single-line / `ES_PASSWORD` / `ES_MULTILINE`), `SysDateTimePick32`,
//! `COMBOBOX` (`CBS_DROPDOWNLIST`), and `BUTTON` (`BS_AUTOCHECKBOX`).

mod events;
#[cfg(target_os = "windows")]
pub(super) mod ffi;
mod props;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use ironside_core::geometry::Rect;
use ironside_core::native_control::{
    DatePickerMode, KeyboardKind, NativeControlEvent, NativeControlKind, NativeSelectOption,
};
use ironside_core::types::WidgetId;

use super::super::{NativeControlState, NativeIslandError};
use super::codec::{EchoSuppressionGuard, Win32Backend, Win32ControlClass, logical_to_win32_rect};
use super::model::{Win32HostCore, Win32ViewSlot};

pub use events::{
    WIN32_BN_CLICKED, WIN32_BN_KILLFOCUS, WIN32_BN_SETFOCUS, WIN32_CBN_KILLFOCUS,
    WIN32_CBN_SELCHANGE, WIN32_CBN_SETFOCUS, WIN32_EN_CHANGE, WIN32_EN_KILLFOCUS,
    WIN32_EN_SETFOCUS,
};
pub use props::win32_class_for_kind;

#[derive(Debug, Clone)]
pub(super) enum Win32ControlMirror {
    TextInput {
        password: bool,
        last_value: String,
        placeholder: String,
        disabled: bool,
    },
    NumberInput {
        min: f64,
        max: f64,
        precision: u8,
        last_value: f64,
        disabled: bool,
    },
    TextArea {
        last_value: String,
        placeholder: String,
        disabled: bool,
    },
    DatePicker {
        mode: DatePickerMode,
        last_ymd: (i32, u8, u8),
        disabled: bool,
    },
    Select {
        options: Vec<NativeSelectOption>,
        last_value: String,
        disabled: bool,
    },
    Switch {
        last_checked: bool,
        label: String,
        disabled: bool,
    },
}

impl Win32ControlMirror {
    pub(super) fn class(&self) -> Win32ControlClass {
        match *self {
            Self::TextInput { password, .. } => Win32ControlClass::SingleLineEdit { password },
            Self::NumberInput { .. } => Win32ControlClass::SingleLineEdit { password: false },
            Self::TextArea { .. } => Win32ControlClass::MultiLineEdit,
            Self::DatePicker { mode, .. } => Win32ControlClass::DateTimePicker { mode },
            Self::Select { .. } => Win32ControlClass::ComboBox,
            Self::Switch { .. } => Win32ControlClass::CheckBox,
        }
    }

    fn matches_kind(&self, kind: &NativeControlKind) -> bool {
        matches!(
            (self, kind),
            (
                Self::TextInput { password, .. },
                NativeControlKind::TextInput { keyboard, .. }
            ) if *password == (*keyboard == KeyboardKind::Password)
        ) || matches!(
            (self, kind),
            (
                Self::NumberInput { .. },
                NativeControlKind::NumberInput { .. }
            ) | (Self::TextArea { .. }, NativeControlKind::TextArea { .. })
                | (Self::Select { .. }, NativeControlKind::Select { .. })
                | (Self::Switch { .. }, NativeControlKind::Switch { .. })
        ) || matches!(
            (self, kind),
            (
                Self::DatePicker { mode: m0, .. },
                NativeControlKind::DatePicker { mode: m1, .. }
            ) if m0 == m1
        )
    }
}

#[derive(Debug, Clone)]
pub(super) struct Win32ControlRecord<H> {
    pub(super) handle: H,
    pub(super) control_id: u16,
    pub(super) logical_frame: Rect<f32>,
    pub(super) visible: bool,
    pub(super) focused: bool,
    pub(super) revision: u64,
    pub(super) mirror: Win32ControlMirror,
}

#[derive(Debug)]
pub(super) struct Win32ControlRegistry<H> {
    pub(super) records: HashMap<WidgetId, Win32ControlRecord<H>>,
    pub(super) pending_events: Vec<NativeControlEvent>,
}

impl<H> Default for Win32ControlRegistry<H> {
    fn default() -> Self {
        Self {
            records: HashMap::new(),
            pending_events: Vec::new(),
        }
    }
}

impl<B: Win32Backend> Win32HostCore<B> {
    pub fn control_count(&self) -> usize {
        self.controls.records.len()
    }

    pub fn control_handle(&self, id: WidgetId) -> Option<B::Handle> {
        self.controls.records.get(&id).map(|rec| rec.handle)
    }

    pub(super) fn reflow_controls(&mut self) {
        let mut ids: Vec<WidgetId> = self.controls.records.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());
        for id in ids {
            if let Some(rec) = self.controls.records.get(&id) {
                let rect = logical_to_win32_rect(rec.logical_frame, self.scale_factor);
                self.backend.move_edit(rec.handle, rect);
            }
        }
    }

    pub(super) fn blur_control(&mut self, id: WidgetId) -> bool {
        let Some(rec) = self.controls.records.get_mut(&id) else {
            return false;
        };
        let should_focus_parent = rec.focused || self.backend.is_focused(rec.handle);
        rec.focused = false;
        if should_focus_parent {
            self.backend.focus_parent();
        }
        true
    }

    pub(super) fn any_control_focused(&self) -> bool {
        self.controls
            .records
            .values()
            .any(|rec| rec.focused || self.backend.is_focused(rec.handle))
    }

    pub(super) fn teardown_controls(&mut self) {
        let mut ids: Vec<WidgetId> = self.controls.records.keys().copied().collect();
        ids.sort_by_key(|id| id.as_u64());
        for id in ids {
            if let Some(rec) = self.controls.records.remove(&id) {
                self.handle_to_slot.remove(&rec.handle);
                self.control_ids.release(rec.control_id);
                self.backend.destroy_edit(rec.handle);
            }
        }
    }

    pub(super) fn upsert_native_control_inner(
        &mut self,
        state: &NativeControlState,
    ) -> Result<(), NativeIslandError> {
        if !self.is_parent_alive() || self.tearing_down {
            return Err(NativeIslandError::PlatformCallFailed {
                op: "upsert_native_control",
                detail: "parent Win32 HWND is no longer alive".into(),
            });
        }

        let needs_recreate = self
            .controls
            .records
            .get(&state.id)
            .is_some_and(|rec| !rec.mirror.matches_kind(&state.descriptor.kind));
        if needs_recreate {
            self.destroy_native_control_inner(state.id);
        }

        if let Some(rec) = self.controls.records.get_mut(&state.id) {
            let handle = rec.handle;
            if !state.visible && (rec.focused || self.backend.is_focused(handle)) {
                rec.focused = false;
                self.backend.focus_parent();
            }
            if rec.logical_frame != state.frame {
                rec.logical_frame = state.frame;
                let rect = logical_to_win32_rect(state.frame, self.scale_factor);
                self.backend.move_edit(handle, rect);
            }
            if rec.visible != state.visible {
                rec.visible = state.visible;
                self.backend.set_edit_visible(handle, state.visible);
            }

            let stale_revision =
                state.descriptor.sync_revision > 0 && state.descriptor.sync_revision < rec.revision;
            rec.revision = rec.revision.max(state.descriptor.sync_revision);

            let mut guard = EchoSuppressionGuard::new(&mut self.backend);
            props::sync_mirror_props(
                guard.backend_mut(),
                handle,
                &mut rec.mirror,
                &state.descriptor.kind,
                stale_revision,
            );
            return Ok(());
        }

        let control_id = self.control_ids.allocate()?;
        let rect = logical_to_win32_rect(state.frame, self.scale_factor);
        let class = props::win32_class_for_kind(&state.descriptor.kind);
        let created = {
            let mut guard = EchoSuppressionGuard::new(&mut self.backend);
            let h = guard
                .backend_mut()
                .create_control(control_id, rect, state.visible, class)?;
            let mirror = props::init_control_props(guard.backend_mut(), h, &state.descriptor.kind);
            Ok::<_, NativeIslandError>((h, mirror))
        };

        match created {
            Ok((handle, mirror)) => {
                self.handle_to_slot
                    .insert(handle, Win32ViewSlot::Control(state.id));
                self.controls.records.insert(
                    state.id,
                    Win32ControlRecord {
                        handle,
                        control_id,
                        logical_frame: state.frame,
                        visible: state.visible,
                        focused: false,
                        revision: state.descriptor.sync_revision,
                        mirror,
                    },
                );
                Ok(())
            }
            Err(err) => {
                self.control_ids.release(control_id);
                Err(err)
            }
        }
    }

    pub(super) fn destroy_native_control_inner(&mut self, id: WidgetId) {
        if let Some(rec) = self.controls.records.remove(&id) {
            self.release_child_window(rec.handle, rec.control_id, rec.focused);
        }
    }
}
