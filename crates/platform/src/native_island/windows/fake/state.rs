//! Recorded Win32 fake backend state, child window mirrors, and raw notification helpers.

use std::collections::HashMap;

use super::super::super::NativeViewKind;
use super::super::codec::{Win32ControlClass, Win32RawEvent};
use super::super::controls::{
    WIN32_BN_KILLFOCUS, WIN32_BN_SETFOCUS, WIN32_CBN_KILLFOCUS, WIN32_CBN_SETFOCUS,
    WIN32_EN_KILLFOCUS, WIN32_EN_SETFOCUS,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakeWin32Op {
    ClipChildren,
    InstallSubclass,
    RemoveSubclass,
    ReclaimRefData,
    CreateEdit(u32),
    CreateCustomContainer(u32),
    CreateControl(u32, Win32ControlClass),
    MoveEdit(u32, (i32, i32, i32, i32)),
    SetText(u32),
    SetVisible(u32, bool),
    SetEnabled(u32, bool),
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
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FakeWin32CustomView {
    pub handle: u32,
    pub control_id: u16,
    pub kind: NativeViewKind,
    pub rect: (i32, i32, i32, i32),
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeWin32Control {
    pub handle: u32,
    pub control_id: u16,
    pub class: Win32ControlClass,
    pub rect: (i32, i32, i32, i32),
    pub visible: bool,
    pub enabled: bool,
    pub text_utf16: Vec<u16>,
    pub placeholder_utf16: Vec<u16>,
    pub combo_items: Vec<Vec<u16>>,
    pub combo_selected: Option<usize>,
    pub checked: bool,
    pub date_ymd: Option<(i32, u8, u8)>,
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
    pub custom_views: HashMap<u32, FakeWin32CustomView>,
    pub controls: HashMap<u32, FakeWin32Control>,
    pub focused_handle: Option<u32>,
    pub parent_focus_calls: usize,
    pub ops: Vec<FakeWin32Op>,
    pub raw_events: Vec<Win32RawEvent<u32>>,
}

impl FakeWin32State {
    pub(super) fn alloc_handle(&mut self) -> u32 {
        let h = self.next_handle;
        self.next_handle += 1;
        h
    }

    pub(super) fn emit_or_suppress(&mut self, event: Win32RawEvent<u32>) {
        if self.echo_suppressed {
            self.suppressed_echo_count += 1;
        } else {
            self.raw_events.push(event);
        }
    }
}

pub(super) fn control_focus_raw_event(
    class: Win32ControlClass,
    handle: u32,
    focused: bool,
) -> Win32RawEvent<u32> {
    match class {
        Win32ControlClass::SingleLineEdit { .. } | Win32ControlClass::MultiLineEdit => {
            Win32RawEvent::Command {
                handle,
                notify_code: if focused {
                    WIN32_EN_SETFOCUS
                } else {
                    WIN32_EN_KILLFOCUS
                },
            }
        }
        Win32ControlClass::ComboBox => Win32RawEvent::Command {
            handle,
            notify_code: if focused {
                WIN32_CBN_SETFOCUS
            } else {
                WIN32_CBN_KILLFOCUS
            },
        },
        Win32ControlClass::CheckBox => Win32RawEvent::Command {
            handle,
            notify_code: if focused {
                WIN32_BN_SETFOCUS
            } else {
                WIN32_BN_KILLFOCUS
            },
        },
        Win32ControlClass::DateTimePicker { .. } => Win32RawEvent::NotifyFocus { handle, focused },
    }
}
