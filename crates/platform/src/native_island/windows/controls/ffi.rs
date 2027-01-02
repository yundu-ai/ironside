//! Real Win32 FFI helpers for the 6 unified `.native()` controls (`EDIT`, `SysDateTimePick32`,
//! `COMBOBOX`, `BUTTON` checkbox) and `WM_COMMAND` / `WM_NOTIFY` parsing (ADR-0041).

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;
use std::sync::Once;

use ironside_core::native_control::DatePickerMode;
use windows_sys::Win32::Foundation::{HWND, LPARAM, SYSTEMTIME, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{DEFAULT_GUI_FONT, GetStockObject};
use windows_sys::Win32::UI::Controls::{
    BST_CHECKED, BST_UNCHECKED, DTM_GETSYSTEMTIME, DTM_SETSYSTEMTIME, DTN_DATETIMECHANGE,
    DTS_LONGDATEFORMAT, DTS_SHORTDATEFORMAT, DTS_TIMEFORMAT, EM_SETCUEBANNER, GDT_VALID,
    ICC_DATE_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, NM_KILLFOCUS, NM_SETFOCUS,
    NMDATETIMECHANGE, NMHDR,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BN_CLICKED, BN_KILLFOCUS, BN_SETFOCUS, BS_AUTOCHECKBOX, CB_ADDSTRING,
    CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CBN_KILLFOCUS, CBN_SELCHANGE, CBN_SETFOCUS,
    CBS_DROPDOWNLIST, CBS_HASSTRINGS, CreateWindowExW, EN_CHANGE, EN_KILLFOCUS, EN_SETFOCUS,
    ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_LEFT, ES_MULTILINE, ES_PASSWORD, ES_WANTRETURN, HMENU,
    SendMessageW, WM_COMMAND, WM_NOTIFY, WM_SETFONT, WS_BORDER, WS_CHILD, WS_TABSTOP, WS_VISIBLE,
    WS_VSCROLL,
};

use super::super::super::NativeIslandError;
use super::super::codec::{Win32ControlClass, Win32RawEvent, encode_utf16_null};
use super::super::ffi::Win32Hwnd;

static INIT_DATE_CLASSES: Once = Once::new();

fn ensure_date_common_controls() {
    INIT_DATE_CLASSES.call_once(|| {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_DATE_CLASSES,
        };
        // SAFETY: `icc` has exact Win32 struct size and valid `ICC_DATE_CLASSES` bitmask.
        unsafe {
            InitCommonControlsEx(&icc);
        }
    });
}

pub(in crate::native_island::windows) fn create_win32_control(
    parent_hwnd: HWND,
    control_id: u16,
    rect: (i32, i32, i32, i32),
    visible: bool,
    class: Win32ControlClass,
) -> Result<Win32Hwnd, NativeIslandError> {
    let (class_str, mut style, create_h) = match class {
        Win32ControlClass::SingleLineEdit { password } => {
            let mut s =
                WS_CHILD | WS_TABSTOP | WS_BORDER | (ES_AUTOHSCROLL as u32) | (ES_LEFT as u32);
            if password {
                s |= ES_PASSWORD as u32;
            }
            ("EDIT", s, rect.3)
        }
        Win32ControlClass::MultiLineEdit => (
            "EDIT",
            WS_CHILD
                | WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | (ES_MULTILINE as u32)
                | (ES_AUTOVSCROLL as u32)
                | (ES_WANTRETURN as u32)
                | (ES_LEFT as u32),
            rect.3,
        ),
        Win32ControlClass::DateTimePicker { mode } => {
            ensure_date_common_controls();
            let mode_style = match mode {
                DatePickerMode::Date => DTS_SHORTDATEFORMAT,
                DatePickerMode::Time => DTS_TIMEFORMAT,
                DatePickerMode::DateTime => DTS_LONGDATEFORMAT,
            };
            (
                "SysDateTimePick32",
                WS_CHILD | WS_TABSTOP | mode_style,
                rect.3,
            )
        }
        Win32ControlClass::ComboBox => (
            "COMBOBOX",
            WS_CHILD
                | WS_TABSTOP
                | WS_VSCROLL
                | (CBS_DROPDOWNLIST as u32)
                | (CBS_HASSTRINGS as u32),
            rect.3.max(160),
        ),
        Win32ControlClass::CheckBox => (
            "BUTTON",
            WS_CHILD | WS_TABSTOP | (BS_AUTOCHECKBOX as u32),
            rect.3,
        ),
    };
    if visible {
        style |= WS_VISIBLE;
    }

    let class_w = encode_utf16_null(class_str);
    let empty_w = encode_utf16_null("");
    // SAFETY: NUL-terminated UTF-16 buffers live across `CreateWindowExW`; `parent_hwnd` is live.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_w.as_ptr(),
            empty_w.as_ptr(),
            style,
            rect.0,
            rect.1,
            rect.2,
            create_h,
            parent_hwnd,
            usize::from(control_id) as HMENU,
            ptr::null_mut(),
            ptr::null::<c_void>(),
        )
    };
    if hwnd.is_null() {
        return Err(NativeIslandError::PlatformCallFailed {
            op: "CreateWindowExW",
            detail: format!("failed to create Win32 {class_str} child control"),
        });
    }
    // SAFETY: Stock `DEFAULT_GUI_FONT` is owned by GDI and valid for synchronous `WM_SETFONT`.
    unsafe {
        let font = GetStockObject(DEFAULT_GUI_FONT);
        if !font.is_null() {
            SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
        }
    }
    Ok(Win32Hwnd::from_raw(hwnd))
}

pub(in crate::native_island::windows) fn set_enabled(handle: Win32Hwnd, enabled: bool) {
    // SAFETY: `handle` is a live child control HWND owned by `Win32HostCore`.
    unsafe {
        EnableWindow(handle.as_raw(), i32::from(enabled));
    }
}

pub(in crate::native_island::windows) fn set_placeholder(
    handle: Win32Hwnd,
    placeholder_utf16: &[u16],
) {
    if placeholder_utf16.is_empty() {
        return;
    }
    // SAFETY: `placeholder_utf16` is NUL-terminated for synchronous `EM_SETCUEBANNER`.
    unsafe {
        SendMessageW(
            handle.as_raw(),
            EM_SETCUEBANNER,
            1,
            placeholder_utf16.as_ptr() as LPARAM,
        );
    }
}

pub(in crate::native_island::windows) fn set_combo_items(
    handle: Win32Hwnd,
    items_utf16: &[Vec<u16>],
    selected_index: Option<usize>,
) {
    // SAFETY: `handle` is a live `COMBOBOX` HWND and every item buffer is NUL-terminated UTF-16.
    unsafe {
        SendMessageW(handle.as_raw(), CB_RESETCONTENT, 0, 0);
        for item in items_utf16 {
            SendMessageW(handle.as_raw(), CB_ADDSTRING, 0, item.as_ptr() as LPARAM);
        }
        let sel = selected_index.unwrap_or(usize::MAX);
        SendMessageW(handle.as_raw(), CB_SETCURSEL, sel, 0);
    }
}

pub(in crate::native_island::windows) fn get_combo_selection(handle: Win32Hwnd) -> Option<usize> {
    // SAFETY: `handle` is a live `COMBOBOX` HWND.
    let idx = unsafe { SendMessageW(handle.as_raw(), CB_GETCURSEL, 0, 0) };
    usize::try_from(idx).ok()
}

pub(in crate::native_island::windows) fn set_checkbox_checked(handle: Win32Hwnd, checked: bool) {
    let state = if checked { BST_CHECKED } else { BST_UNCHECKED };
    // SAFETY: `handle` is a live `BUTTON` checkbox HWND.
    unsafe {
        SendMessageW(handle.as_raw(), BM_SETCHECK, state as WPARAM, 0);
    }
}

pub(in crate::native_island::windows) fn get_checkbox_checked(handle: Win32Hwnd) -> bool {
    // SAFETY: `handle` is a live `BUTTON` checkbox HWND.
    unsafe { SendMessageW(handle.as_raw(), BM_GETCHECK, 0, 0) as u32 == BST_CHECKED }
}

pub(in crate::native_island::windows) fn set_date_time(
    handle: Win32Hwnd,
    year: i32,
    month: u8,
    day: u8,
) {
    let st = SYSTEMTIME {
        wYear: year.clamp(1601, 9999) as u16,
        wMonth: u16::from(month.clamp(1, 12)),
        wDayOfWeek: 0,
        wDay: u16::from(day.clamp(1, 31)),
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    // SAFETY: `st` lives across synchronous `DTM_SETSYSTEMTIME` on a `SysDateTimePick32` HWND.
    unsafe {
        SendMessageW(
            handle.as_raw(),
            DTM_SETSYSTEMTIME,
            GDT_VALID as WPARAM,
            std::ptr::from_ref(&st) as LPARAM,
        );
    }
}

pub(in crate::native_island::windows) fn get_date_time(handle: Win32Hwnd) -> Option<(i32, u8, u8)> {
    let mut st = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    // SAFETY: `st` is writable stack storage for synchronous `DTM_GETSYSTEMTIME`.
    let res = unsafe {
        SendMessageW(
            handle.as_raw(),
            DTM_GETSYSTEMTIME,
            0,
            std::ptr::from_mut(&mut st) as LPARAM,
        ) as u32
    };
    (res == GDT_VALID).then_some((i32::from(st.wYear), st.wMonth as u8, st.wDay as u8))
}

/// Parses `WM_COMMAND` and `WM_NOTIFY` messages received by the parent window subclass into
/// structured [`Win32RawEvent`] values, honoring `suppress_echo` for programmatic state writes.
pub(in crate::native_island::windows) fn parse_subclass_message(
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    suppress_echo: bool,
) -> Option<Win32RawEvent<Win32Hwnd>> {
    if umsg == WM_COMMAND && lparam != 0 {
        let notify_code = ((wparam >> 16) & 0xffff) as u32;
        let handle = Win32Hwnd::from_usize(lparam as usize);
        let is_value_notify = matches!(notify_code, EN_CHANGE | CBN_SELCHANGE | BN_CLICKED);
        if is_value_notify && suppress_echo {
            return None;
        }
        if matches!(
            notify_code,
            EN_CHANGE
                | EN_SETFOCUS
                | EN_KILLFOCUS
                | CBN_SELCHANGE
                | CBN_SETFOCUS
                | CBN_KILLFOCUS
                | BN_CLICKED
                | BN_SETFOCUS
                | BN_KILLFOCUS
        ) {
            return Some(Win32RawEvent::Command {
                handle,
                notify_code,
            });
        }
    } else if umsg == WM_NOTIFY && lparam != 0 {
        // SAFETY: For `WM_NOTIFY`, Win32 guarantees `lparam` points to a valid `NMHDR` header
        // for the synchronous duration of the window procedure.
        let hdr = unsafe { &*(lparam as *const NMHDR) };
        if hdr.hwndFrom.is_null() {
            return None;
        }
        let handle = Win32Hwnd::from_raw(hdr.hwndFrom);
        if hdr.code == DTN_DATETIMECHANGE {
            if suppress_echo {
                return None;
            }
            // SAFETY: `hdr.code == DTN_DATETIMECHANGE` guarantees `lparam` is `NMDATETIMECHANGE`.
            let dt = unsafe { &*(lparam as *const NMDATETIMECHANGE) };
            if dt.dwFlags == GDT_VALID {
                return Some(Win32RawEvent::DateTimeChanged {
                    handle,
                    year: i32::from(dt.st.wYear),
                    month: dt.st.wMonth as u8,
                    day: dt.st.wDay as u8,
                });
            }
        } else if hdr.code == NM_SETFOCUS {
            return Some(Win32RawEvent::NotifyFocus {
                handle,
                focused: true,
            });
        } else if hdr.code == NM_KILLFOCUS {
            return Some(Win32RawEvent::NotifyFocus {
                handle,
                focused: false,
            });
        }
    }
    None
}
