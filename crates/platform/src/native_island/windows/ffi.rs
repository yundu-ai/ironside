//! Real Win32 `HWND` child-window FFI implementation isolated behind [`Win32Backend`].

use std::ffi::c_void;
use std::ptr;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use raw_window_handle::RawWindowHandle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{DEFAULT_GUI_FONT, GetStockObject};
use windows_sys::Win32::UI::Controls::EM_SETCUEBANNER;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows_sys::Win32::UI::Shell::{RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, ES_AUTOHSCROLL, ES_LEFT, GWL_STYLE, GetWindowTextLengthW,
    GetWindowTextW, HMENU, IsChild, IsWindow, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER,
    SendMessageW, SetWindowPos, SetWindowTextW, ShowWindow, WM_SETFONT, WS_BORDER, WS_CHILD,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_TABSTOP, WS_VISIBLE,
};

use super::super::{NativeIslandError, NativeViewKind};
use super::codec::{Win32Backend, Win32ControlClass, Win32RawEvent, encode_utf16_null};
use super::controls::ffi as ctrl_ffi;
pub use super::subclass::Win32Hwnd;
use super::subclass::{Win32SharedState, parent_subclass_proc};

static NEXT_SUBCLASS_ID: AtomicUsize = AtomicUsize::new(0x4952_4F4E_0001);

/// Real Windows backend backed by Win32 child windows and a single parent window subclass.
pub struct RealWin32Backend {
    parent_hwnd: HWND,
    subclass_id: usize,
    shared: Rc<Win32SharedState>,
    ref_data_ptr: Option<*const Win32SharedState>,
}

impl RealWin32Backend {
    pub fn from_raw_handle(handle: RawWindowHandle) -> Result<Self, NativeIslandError> {
        let RawWindowHandle::Win32(win32) = handle else {
            return Err(NativeIslandError::UnsupportedWindowHandle {
                detail: "expected RawWindowHandle::Win32 on Windows".into(),
            });
        };
        let parent_hwnd = win32.hwnd.get() as HWND;
        if parent_hwnd.is_null() {
            return Err(NativeIslandError::UnsupportedWindowHandle {
                detail: "parent Win32 HWND is null".into(),
            });
        }
        Ok(Self {
            parent_hwnd,
            subclass_id: NEXT_SUBCLASS_ID.fetch_add(1, Ordering::Relaxed),
            shared: Rc::new(Win32SharedState::new()),
            ref_data_ptr: None,
        })
    }

    pub fn set_wake_callback(&mut self, callback: impl Fn() + 'static) {
        *self.shared.on_wake.borrow_mut() = Some(Rc::new(callback));
    }
}

#[cfg(target_pointer_width = "64")]
#[allow(unsafe_code)]
unsafe fn get_window_style(hwnd: HWND) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW;
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) }
}

#[cfg(target_pointer_width = "64")]
#[allow(unsafe_code)]
unsafe fn set_window_style(hwnd: HWND, style: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW;
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_STYLE, style);
    }
}

#[cfg(target_pointer_width = "32")]
#[allow(unsafe_code)]
unsafe fn get_window_style(hwnd: HWND) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongW;
    unsafe { GetWindowLongW(hwnd, GWL_STYLE) as isize }
}

#[cfg(target_pointer_width = "32")]
#[allow(unsafe_code)]
unsafe fn set_window_style(hwnd: HWND, style: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongW;
    unsafe {
        SetWindowLongW(hwnd, GWL_STYLE, style as i32);
    }
}

impl Win32Backend for RealWin32Backend {
    type Handle = Win32Hwnd;

    #[allow(unsafe_code)]
    fn ensure_parent_clip_children(&mut self) -> Result<(), NativeIslandError> {
        // SAFETY: `self.parent_hwnd` is a valid non-null UI-thread HWND validated at construction.
        unsafe {
            let current = get_window_style(self.parent_hwnd);
            let clip_bit = WS_CLIPCHILDREN as isize;
            if (current & clip_bit) == 0 {
                set_window_style(self.parent_hwnd, current | clip_bit);
            }
        }
        Ok(())
    }

    #[allow(unsafe_code)]
    fn install_subclass(&mut self) -> Result<(), NativeIslandError> {
        if self.shared.subclass_installed.get() {
            return Ok(());
        }
        let raw_ptr = Rc::into_raw(Rc::clone(&self.shared));
        // SAFETY: `self.parent_hwnd` is a live UI-thread HWND and `raw_ptr` transfers one strong
        // `Rc` ownership count to `parent_subclass_proc`, reclaimed on failure, `remove_subclass`,
        // or `WM_NCDESTROY`.
        let ok = unsafe {
            SetWindowSubclass(
                self.parent_hwnd,
                Some(parent_subclass_proc),
                self.subclass_id,
                raw_ptr as usize,
            )
        };
        if ok == 0 {
            unsafe {
                drop(Rc::from_raw(raw_ptr));
            }
            return Err(NativeIslandError::PlatformCallFailed {
                op: "SetWindowSubclass",
                detail: "failed to attach Win32 parent window subclass".into(),
            });
        }
        self.ref_data_ptr = Some(raw_ptr);
        self.shared.subclass_installed.set(true);
        Ok(())
    }

    #[allow(unsafe_code)]
    fn remove_subclass(&mut self) {
        if !self.shared.subclass_installed.get() {
            self.ref_data_ptr = None;
            return;
        }
        let removed = unsafe {
            RemoveWindowSubclass(
                self.parent_hwnd,
                Some(parent_subclass_proc),
                self.subclass_id,
            )
        };
        if removed != 0 {
            self.shared.subclass_installed.set(false);
            if let Some(raw_ptr) = self.ref_data_ptr.take() {
                unsafe {
                    drop(Rc::from_raw(raw_ptr));
                }
            }
        } else if unsafe { IsWindow(self.parent_hwnd) } == 0
            && self.shared.subclass_installed.replace(false)
        {
            self.shared.parent_alive.set(false);
            if let Some(raw_ptr) = self.ref_data_ptr.take() {
                unsafe {
                    drop(Rc::from_raw(raw_ptr));
                }
            }
        }
    }

    #[allow(unsafe_code)]
    fn create_edit(
        &mut self,
        control_id: u16,
        rect: (i32, i32, i32, i32),
        value_utf16: &[u16],
        placeholder_utf16: &[u16],
    ) -> Result<Self::Handle, NativeIslandError> {
        let class_name = encode_utf16_null("EDIT");
        let style = WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | WS_BORDER
            | (ES_AUTOHSCROLL as u32)
            | (ES_LEFT as u32);
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                value_utf16.as_ptr(),
                style,
                rect.0,
                rect.1,
                rect.2,
                rect.3,
                self.parent_hwnd,
                usize::from(control_id) as HMENU,
                ptr::null_mut(),
                ptr::null::<c_void>(),
            )
        };
        if hwnd.is_null() {
            return Err(NativeIslandError::PlatformCallFailed {
                op: "CreateWindowExW",
                detail: "failed to create Win32 EDIT child window".into(),
            });
        }
        unsafe {
            let font = GetStockObject(DEFAULT_GUI_FONT);
            if !font.is_null() {
                SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
            }
            if !placeholder_utf16.is_empty() {
                SendMessageW(
                    hwnd,
                    EM_SETCUEBANNER,
                    1,
                    placeholder_utf16.as_ptr() as LPARAM,
                );
            }
        }
        Ok(Win32Hwnd::from_raw(hwnd))
    }

    #[allow(unsafe_code)]
    fn create_custom_container(
        &mut self,
        control_id: u16,
        rect: (i32, i32, i32, i32),
        visible: bool,
        _kind: &NativeViewKind,
    ) -> Result<Self::Handle, NativeIslandError> {
        let class_name = encode_utf16_null("STATIC");
        let empty_title = encode_utf16_null("");
        let mut style = WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
        if visible {
            style |= WS_VISIBLE;
        }
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                empty_title.as_ptr(),
                style,
                rect.0,
                rect.1,
                rect.2,
                rect.3,
                self.parent_hwnd,
                usize::from(control_id) as HMENU,
                ptr::null_mut(),
                ptr::null::<c_void>(),
            )
        };
        if hwnd.is_null() {
            return Err(NativeIslandError::PlatformCallFailed {
                op: "CreateWindowExW",
                detail: "failed to create Win32 custom container child window".into(),
            });
        }
        Ok(Win32Hwnd::from_raw(hwnd))
    }

    fn create_control(
        &mut self,
        control_id: u16,
        rect: (i32, i32, i32, i32),
        visible: bool,
        class: Win32ControlClass,
    ) -> Result<Self::Handle, NativeIslandError> {
        ctrl_ffi::create_win32_control(self.parent_hwnd, control_id, rect, visible, class)
    }

    fn set_control_enabled(&mut self, handle: Self::Handle, enabled: bool) {
        ctrl_ffi::set_enabled(handle, enabled);
    }

    fn set_control_placeholder(&mut self, handle: Self::Handle, placeholder_utf16: &[u16]) {
        ctrl_ffi::set_placeholder(handle, placeholder_utf16);
    }

    fn set_combo_items(
        &mut self,
        handle: Self::Handle,
        items_utf16: &[Vec<u16>],
        selected_index: Option<usize>,
    ) {
        ctrl_ffi::set_combo_items(handle, items_utf16, selected_index);
    }

    fn get_combo_selection(&self, handle: Self::Handle) -> Option<usize> {
        ctrl_ffi::get_combo_selection(handle)
    }

    fn set_checkbox_checked(&mut self, handle: Self::Handle, checked: bool) {
        ctrl_ffi::set_checkbox_checked(handle, checked);
    }

    fn get_checkbox_checked(&self, handle: Self::Handle) -> bool {
        ctrl_ffi::get_checkbox_checked(handle)
    }

    fn set_date_time(&mut self, handle: Self::Handle, year: i32, month: u8, day: u8) {
        ctrl_ffi::set_date_time(handle, year, month, day);
    }

    fn get_date_time(&self, handle: Self::Handle) -> Option<(i32, u8, u8)> {
        ctrl_ffi::get_date_time(handle)
    }

    #[allow(unsafe_code)]
    fn move_edit(&mut self, handle: Self::Handle, rect: (i32, i32, i32, i32)) {
        unsafe {
            SetWindowPos(
                handle.as_raw(),
                ptr::null_mut(),
                rect.0,
                rect.1,
                rect.2,
                rect.3,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    #[allow(unsafe_code)]
    fn set_edit_text(&mut self, handle: Self::Handle, value_utf16: &[u16]) {
        unsafe {
            SetWindowTextW(handle.as_raw(), value_utf16.as_ptr());
        }
    }

    #[allow(unsafe_code)]
    fn get_edit_text(&self, handle: Self::Handle) -> Vec<u16> {
        unsafe {
            let len = GetWindowTextLengthW(handle.as_raw());
            if len <= 0 {
                return vec![0];
            }
            let mut buf = vec![0u16; (len as usize) + 1];
            let copied = GetWindowTextW(handle.as_raw(), buf.as_mut_ptr(), buf.len() as i32);
            let used = copied.max(0) as usize;
            buf.truncate(used.min(buf.len().saturating_sub(1)));
            buf.push(0);
            buf
        }
    }

    #[allow(unsafe_code)]
    fn is_focused(&self, handle: Self::Handle) -> bool {
        unsafe {
            let focused = GetFocus();
            !focused.is_null()
                && (focused == handle.as_raw() || IsChild(handle.as_raw(), focused) != 0)
        }
    }

    #[allow(unsafe_code)]
    fn focus_parent(&mut self) {
        if !self.shared.parent_alive.get() {
            return;
        }
        unsafe {
            SetFocus(self.parent_hwnd);
        }
    }

    #[allow(unsafe_code)]
    fn set_edit_visible(&mut self, handle: Self::Handle, visible: bool) {
        if !self.shared.parent_alive.get() {
            return;
        }
        unsafe {
            ShowWindow(handle.as_raw(), if visible { SW_SHOW } else { SW_HIDE });
        }
    }

    #[allow(unsafe_code)]
    fn destroy_edit(&mut self, handle: Self::Handle) {
        if !self.shared.parent_alive.get() {
            return;
        }
        unsafe {
            DestroyWindow(handle.as_raw());
        }
    }

    fn drain_raw_events(&mut self) -> Vec<Win32RawEvent<Self::Handle>> {
        std::mem::take(&mut *self.shared.events.borrow_mut())
    }

    fn set_echo_suppressed(&mut self, suppressed: bool) {
        self.shared.suppress_echo.set(suppressed);
    }

    fn is_parent_alive(&self) -> bool {
        self.shared.parent_alive.get()
    }
}
