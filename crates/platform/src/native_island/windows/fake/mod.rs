//! Deterministic offline Win32 backend test double shared by unit and integration tests.

mod state;

use std::cell::RefCell;
use std::rc::Rc;

use super::super::{NativeIslandError, NativeViewKind};
use super::codec::{Win32Backend, Win32ControlClass, Win32RawEvent, encode_utf16_null};
use super::controls::{WIN32_BN_CLICKED, WIN32_CBN_SELCHANGE, WIN32_EN_CHANGE};
use state::control_focus_raw_event;

pub use state::{
    FakeWin32Control, FakeWin32CustomView, FakeWin32Edit, FakeWin32Op, FakeWin32State,
};

/// Offline test double simulating Win32 `EDIT`, custom containers, 6-class unified controls,
/// synchronous `WM_COMMAND`/`WM_NOTIFY` echo, and subclass refcount teardown.
#[derive(Debug, Clone)]
pub struct FakeWin32Backend {
    state: Rc<RefCell<FakeWin32State>>,
}

impl Default for FakeWin32Backend {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeWin32Backend {
    pub fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(FakeWin32State {
                parent_alive: true,
                next_handle: 1,
                ..FakeWin32State::default()
            })),
        }
    }

    pub fn state(&self) -> Rc<RefCell<FakeWin32State>> {
        Rc::clone(&self.state)
    }

    /// Simulates user typing inside an `EDIT` or unified text/number control (emits `EN_CHANGE`).
    pub fn simulate_user_text(&self, handle: u32, text: &str) {
        let mut s = self.state.borrow_mut();
        if let Some(edit) = s.edits.get_mut(&handle) {
            edit.text_utf16 = encode_utf16_null(text);
            s.raw_events.push(Win32RawEvent::TextChanged { handle });
        } else if let Some(ctrl) = s.controls.get_mut(&handle) {
            ctrl.text_utf16 = encode_utf16_null(text);
            s.raw_events.push(Win32RawEvent::Command {
                handle,
                notify_code: WIN32_EN_CHANGE,
            });
        }
    }

    /// Simulates user selecting an item in a Win32 `COMBOBOX` (emits `CBN_SELCHANGE`).
    pub fn simulate_combo_select(&self, handle: u32, index: usize) {
        let mut s = self.state.borrow_mut();
        if let Some(ctrl) = s.controls.get_mut(&handle) {
            ctrl.combo_selected = Some(index);
            s.raw_events.push(Win32RawEvent::Command {
                handle,
                notify_code: WIN32_CBN_SELCHANGE,
            });
        }
    }

    /// Simulates user clicking a Win32 `BS_AUTOCHECKBOX` `BUTTON` (emits `BN_CLICKED`).
    pub fn simulate_checkbox_toggle(&self, handle: u32, checked: bool) {
        let mut s = self.state.borrow_mut();
        if let Some(ctrl) = s.controls.get_mut(&handle) {
            ctrl.checked = checked;
            s.raw_events.push(Win32RawEvent::Command {
                handle,
                notify_code: WIN32_BN_CLICKED,
            });
        }
    }

    /// Simulates user changing a `SysDateTimePick32` date (emits `DTN_DATETIMECHANGE`).
    pub fn simulate_date_change(&self, handle: u32, year: i32, month: u8, day: u8) {
        let mut s = self.state.borrow_mut();
        if let Some(ctrl) = s.controls.get_mut(&handle) {
            ctrl.date_ymd = Some((year, month, day));
            s.raw_events.push(Win32RawEvent::DateTimeChanged {
                handle,
                year,
                month,
                day,
            });
        }
    }

    /// Simulates user focusing an `EDIT`, custom container, or unified Win32 control.
    pub fn simulate_focus(&self, handle: u32) {
        let mut s = self.state.borrow_mut();
        if s.edits.contains_key(&handle) || s.custom_views.contains_key(&handle) {
            s.focused_handle = Some(handle);
            s.raw_events.push(Win32RawEvent::Focused { handle });
        } else if let Some(class) = s.controls.get(&handle).map(|c| c.class) {
            s.focused_handle = Some(handle);
            s.raw_events
                .push(control_focus_raw_event(class, handle, true));
        }
    }

    /// Simulates OS focus leaving an `EDIT`, custom container, or unified Win32 control.
    pub fn simulate_blur(&self, handle: u32) {
        let mut s = self.state.borrow_mut();
        if s.focused_handle == Some(handle) {
            s.focused_handle = None;
        }
        let ev = match s.controls.get(&handle).map(|c| c.class) {
            Some(class) => control_focus_raw_event(class, handle, false),
            None => Win32RawEvent::Blurred { handle },
        };
        s.raw_events.push(ev);
    }

    /// Simulates Win32 destroying the parent `HWND` before the host drops (`WM_NCDESTROY`).
    pub fn simulate_parent_ncdestroy(&self) {
        let mut s = self.state.borrow_mut();
        s.parent_alive = false;
        s.edits.clear();
        s.custom_views.clear();
        s.controls.clear();
        s.focused_handle = None;
        if s.subclass_installed {
            s.subclass_installed = false;
            s.subclass_remove_count += 1;
            s.ops.push(FakeWin32Op::RemoveSubclass);
            s.ref_data_reclaimed += 1;
            s.ops.push(FakeWin32Op::ReclaimRefData);
        }
        s.raw_events.push(Win32RawEvent::ParentDestroyed);
    }
}

impl Win32Backend for FakeWin32Backend {
    type Handle = u32;

    fn ensure_parent_clip_children(&mut self) -> Result<(), NativeIslandError> {
        let mut s = self.state.borrow_mut();
        s.clip_children_enabled = true;
        s.ops.push(FakeWin32Op::ClipChildren);
        Ok(())
    }

    fn install_subclass(&mut self) -> Result<(), NativeIslandError> {
        let mut s = self.state.borrow_mut();
        s.subclass_installed = true;
        s.subclass_install_count += 1;
        s.ref_data_allocated += 1;
        s.ops.push(FakeWin32Op::InstallSubclass);
        Ok(())
    }

    fn remove_subclass(&mut self) {
        let mut s = self.state.borrow_mut();
        if s.subclass_installed {
            s.subclass_installed = false;
            s.subclass_remove_count += 1;
            s.ops.push(FakeWin32Op::RemoveSubclass);
            s.ref_data_reclaimed += 1;
            s.ops.push(FakeWin32Op::ReclaimRefData);
        }
    }

    fn create_edit(
        &mut self,
        control_id: u16,
        rect: (i32, i32, i32, i32),
        value_utf16: &[u16],
        placeholder_utf16: &[u16],
    ) -> Result<Self::Handle, NativeIslandError> {
        let mut s = self.state.borrow_mut();
        let handle = s.alloc_handle();
        s.edits.insert(
            handle,
            FakeWin32Edit {
                handle,
                control_id,
                rect,
                text_utf16: value_utf16.to_vec(),
                placeholder_utf16: placeholder_utf16.to_vec(),
                visible: true,
            },
        );
        s.ops.push(FakeWin32Op::CreateEdit(handle));
        s.emit_or_suppress(Win32RawEvent::TextChanged { handle });
        Ok(handle)
    }

    fn create_custom_container(
        &mut self,
        control_id: u16,
        rect: (i32, i32, i32, i32),
        visible: bool,
        kind: &NativeViewKind,
    ) -> Result<Self::Handle, NativeIslandError> {
        let mut s = self.state.borrow_mut();
        let handle = s.alloc_handle();
        s.custom_views.insert(
            handle,
            FakeWin32CustomView {
                handle,
                control_id,
                kind: kind.clone(),
                rect,
                visible,
            },
        );
        s.ops.push(FakeWin32Op::CreateCustomContainer(handle));
        Ok(handle)
    }

    fn create_control(
        &mut self,
        control_id: u16,
        rect: (i32, i32, i32, i32),
        visible: bool,
        class: Win32ControlClass,
    ) -> Result<Self::Handle, NativeIslandError> {
        let mut s = self.state.borrow_mut();
        let handle = s.alloc_handle();
        s.controls.insert(
            handle,
            FakeWin32Control {
                handle,
                control_id,
                class,
                rect,
                visible,
                enabled: true,
                text_utf16: vec![0],
                placeholder_utf16: vec![0],
                combo_items: Vec::new(),
                combo_selected: None,
                checked: false,
                date_ymd: None,
            },
        );
        s.ops.push(FakeWin32Op::CreateControl(handle, class));
        Ok(handle)
    }

    fn set_control_enabled(&mut self, handle: Self::Handle, enabled: bool) {
        let mut s = self.state.borrow_mut();
        if let Some(ctrl) = s.controls.get_mut(&handle) {
            ctrl.enabled = enabled;
        }
        s.ops.push(FakeWin32Op::SetEnabled(handle, enabled));
    }

    fn set_control_placeholder(&mut self, handle: Self::Handle, placeholder_utf16: &[u16]) {
        if let Some(ctrl) = self.state.borrow_mut().controls.get_mut(&handle) {
            ctrl.placeholder_utf16 = placeholder_utf16.to_vec();
        }
    }

    fn set_combo_items(
        &mut self,
        handle: Self::Handle,
        items_utf16: &[Vec<u16>],
        selected_index: Option<usize>,
    ) {
        let mut s = self.state.borrow_mut();
        if let Some(ctrl) = s.controls.get_mut(&handle) {
            ctrl.combo_items = items_utf16.to_vec();
            ctrl.combo_selected = selected_index;
        }
        s.emit_or_suppress(Win32RawEvent::Command {
            handle,
            notify_code: WIN32_CBN_SELCHANGE,
        });
    }

    fn get_combo_selection(&self, handle: Self::Handle) -> Option<usize> {
        self.state.borrow().controls.get(&handle)?.combo_selected
    }

    fn set_checkbox_checked(&mut self, handle: Self::Handle, checked: bool) {
        let mut s = self.state.borrow_mut();
        if let Some(ctrl) = s.controls.get_mut(&handle) {
            ctrl.checked = checked;
        }
        s.emit_or_suppress(Win32RawEvent::Command {
            handle,
            notify_code: WIN32_BN_CLICKED,
        });
    }

    fn get_checkbox_checked(&self, handle: Self::Handle) -> bool {
        self.state
            .borrow()
            .controls
            .get(&handle)
            .is_some_and(|c| c.checked)
    }

    fn set_date_time(&mut self, handle: Self::Handle, year: i32, month: u8, day: u8) {
        let mut s = self.state.borrow_mut();
        if let Some(ctrl) = s.controls.get_mut(&handle) {
            ctrl.date_ymd = Some((year, month, day));
        }
        s.emit_or_suppress(Win32RawEvent::DateTimeChanged {
            handle,
            year,
            month,
            day,
        });
    }

    fn get_date_time(&self, handle: Self::Handle) -> Option<(i32, u8, u8)> {
        self.state.borrow().controls.get(&handle)?.date_ymd
    }

    fn move_edit(&mut self, handle: Self::Handle, rect: (i32, i32, i32, i32)) {
        let mut s = self.state.borrow_mut();
        if let Some(e) = s.edits.get_mut(&handle) {
            e.rect = rect;
        } else if let Some(v) = s.custom_views.get_mut(&handle) {
            v.rect = rect;
        } else if let Some(c) = s.controls.get_mut(&handle) {
            c.rect = rect;
        }
        s.ops.push(FakeWin32Op::MoveEdit(handle, rect));
    }

    fn set_edit_text(&mut self, handle: Self::Handle, value_utf16: &[u16]) {
        let mut s = self.state.borrow_mut();
        let is_ctrl = if let Some(e) = s.edits.get_mut(&handle) {
            e.text_utf16 = value_utf16.to_vec();
            false
        } else if let Some(c) = s.controls.get_mut(&handle) {
            c.text_utf16 = value_utf16.to_vec();
            true
        } else {
            false
        };
        s.ops.push(FakeWin32Op::SetText(handle));
        let ev = if is_ctrl {
            Win32RawEvent::Command {
                handle,
                notify_code: WIN32_EN_CHANGE,
            }
        } else {
            Win32RawEvent::TextChanged { handle }
        };
        s.emit_or_suppress(ev);
    }

    fn get_edit_text(&self, handle: Self::Handle) -> Vec<u16> {
        let s = self.state.borrow();
        s.edits
            .get(&handle)
            .map(|e| e.text_utf16.clone())
            .or_else(|| s.controls.get(&handle).map(|c| c.text_utf16.clone()))
            .unwrap_or_else(|| vec![0])
    }

    fn is_focused(&self, handle: Self::Handle) -> bool {
        self.state.borrow().focused_handle == Some(handle)
    }

    fn focus_parent(&mut self) {
        let mut s = self.state.borrow_mut();
        s.focused_handle = None;
        s.parent_focus_calls += 1;
        s.ops.push(FakeWin32Op::FocusParent);
    }

    fn set_edit_visible(&mut self, handle: Self::Handle, visible: bool) {
        let mut s = self.state.borrow_mut();
        if let Some(e) = s.edits.get_mut(&handle) {
            e.visible = visible;
        } else if let Some(v) = s.custom_views.get_mut(&handle) {
            v.visible = visible;
        } else if let Some(c) = s.controls.get_mut(&handle) {
            c.visible = visible;
        }
        s.ops.push(FakeWin32Op::SetVisible(handle, visible));
    }

    fn destroy_edit(&mut self, handle: Self::Handle) {
        let mut s = self.state.borrow_mut();
        s.edits.remove(&handle);
        s.custom_views.remove(&handle);
        s.controls.remove(&handle);
        if s.focused_handle == Some(handle) {
            s.focused_handle = None;
        }
        s.ops.push(FakeWin32Op::DestroyEdit(handle));
    }

    fn drain_raw_events(&mut self) -> Vec<Win32RawEvent<Self::Handle>> {
        std::mem::take(&mut self.state.borrow_mut().raw_events)
    }

    fn set_echo_suppressed(&mut self, suppressed: bool) {
        self.state.borrow_mut().echo_suppressed = suppressed;
    }

    fn is_parent_alive(&self) -> bool {
        self.state.borrow().parent_alive
    }
}
