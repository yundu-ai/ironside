//! Deterministic offline Win32 backend test double shared by unit and integration tests.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::super::NativeIslandError;
use super::model::{Win32Backend, Win32RawEvent, encode_utf16_null};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakeWin32Op {
    ClipChildren,
    InstallSubclass,
    RemoveSubclass,
    ReclaimRefData,
    CreateEdit(u32),
    MoveEdit(u32, (i32, i32, i32, i32)),
    SetText(u32),
    FocusParent,
    DestroyEdit(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeWin32Edit {
    pub handle: u32,
    pub control_id: u16,
    pub rect: (i32, i32, i32, i32),
    pub text_utf16: Vec<u16>,
    pub placeholder_utf16: Vec<u16>,
}

#[derive(Debug, Default)]
pub struct FakeWin32State {
    pub clip_children_enabled: bool,
    pub parent_alive: bool,
    pub subclass_installed: bool,
    pub subclass_install_count: usize,
    pub subclass_remove_count: usize,
    pub ref_data_allocated: usize,
    pub ref_data_reclaimed: usize,
    pub echo_suppressed: bool,
    pub suppressed_echo_count: usize,
    pub next_handle: u32,
    pub edits: HashMap<u32, FakeWin32Edit>,
    pub focused_handle: Option<u32>,
    pub parent_focus_calls: usize,
    pub ops: Vec<FakeWin32Op>,
    pub raw_events: Vec<Win32RawEvent<u32>>,
}

/// Offline test double simulating Win32 `EDIT` child windows, `SetWindowTextW` echo, and subclass refcount teardown.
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

    /// Simulates user typing inside an `EDIT` control (emits `EN_CHANGE`).
    pub fn simulate_user_text(&self, handle: u32, text: &str) {
        let mut s = self.state.borrow_mut();
        if let Some(edit) = s.edits.get_mut(&handle) {
            edit.text_utf16 = encode_utf16_null(text);
            s.raw_events.push(Win32RawEvent::TextChanged { handle });
        }
    }

    /// Simulates user clicking an `EDIT` control (emits `EN_SETFOCUS`).
    pub fn simulate_focus(&self, handle: u32) {
        let mut s = self.state.borrow_mut();
        if s.edits.contains_key(&handle) {
            s.focused_handle = Some(handle);
            s.raw_events.push(Win32RawEvent::Focused { handle });
        }
    }

    /// Simulates OS focus leaving an `EDIT` control (emits `EN_KILLFOCUS`).
    pub fn simulate_blur(&self, handle: u32) {
        let mut s = self.state.borrow_mut();
        if s.focused_handle == Some(handle) {
            s.focused_handle = None;
        }
        s.raw_events.push(Win32RawEvent::Blurred { handle });
    }

    /// Simulates Win32 destroying the parent `HWND` before the host drops (`WM_NCDESTROY`).
    pub fn simulate_parent_ncdestroy(&self) {
        let mut s = self.state.borrow_mut();
        s.parent_alive = false;
        s.edits.clear();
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
        let handle = s.next_handle;
        s.next_handle += 1;
        s.edits.insert(
            handle,
            FakeWin32Edit {
                handle,
                control_id,
                rect,
                text_utf16: value_utf16.to_vec(),
                placeholder_utf16: placeholder_utf16.to_vec(),
            },
        );
        s.ops.push(FakeWin32Op::CreateEdit(handle));
        // Simulate Win32 synchronous EN_CHANGE fired while setting initial text.
        if s.echo_suppressed {
            s.suppressed_echo_count += 1;
        } else {
            s.raw_events.push(Win32RawEvent::TextChanged { handle });
        }
        Ok(handle)
    }

    fn move_edit(&mut self, handle: Self::Handle, rect: (i32, i32, i32, i32)) {
        let mut s = self.state.borrow_mut();
        if let Some(edit) = s.edits.get_mut(&handle) {
            edit.rect = rect;
        }
        s.ops.push(FakeWin32Op::MoveEdit(handle, rect));
    }

    fn set_edit_text(&mut self, handle: Self::Handle, value_utf16: &[u16]) {
        let mut s = self.state.borrow_mut();
        if let Some(edit) = s.edits.get_mut(&handle) {
            edit.text_utf16 = value_utf16.to_vec();
        }
        s.ops.push(FakeWin32Op::SetText(handle));
        // Win32 SetWindowTextW synchronously triggers WM_COMMAND(EN_CHANGE) before returning.
        if s.echo_suppressed {
            s.suppressed_echo_count += 1;
        } else {
            s.raw_events.push(Win32RawEvent::TextChanged { handle });
        }
    }

    fn get_edit_text(&self, handle: Self::Handle) -> Vec<u16> {
        let s = self.state.borrow();
        s.edits
            .get(&handle)
            .map(|edit| edit.text_utf16.clone())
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

    fn destroy_edit(&mut self, handle: Self::Handle) {
        let mut s = self.state.borrow_mut();
        s.edits.remove(&handle);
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
