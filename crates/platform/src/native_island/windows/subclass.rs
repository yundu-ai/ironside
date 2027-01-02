//! Win32 parent `HWND` subclass procedure and shared event/wake state.

#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::ptr;
use std::rc::Rc;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::WM_NCDESTROY;

use super::codec::Win32RawEvent;
use super::controls::ffi::parse_subclass_message;

/// Opaque numeric wrapper around a Win32 `HWND`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Win32Hwnd(usize);

impl Win32Hwnd {
    pub(super) fn from_raw(hwnd: HWND) -> Self {
        Self(hwnd as usize)
    }

    pub(super) fn from_usize(raw: usize) -> Self {
        Self(raw)
    }

    pub(super) fn as_raw(self) -> HWND {
        self.0 as HWND
    }

    pub(super) fn as_usize(self) -> usize {
        self.0
    }
}

pub(super) struct Win32SharedState {
    pub(super) parent_alive: Cell<bool>,
    pub(super) subclass_installed: Cell<bool>,
    pub(super) suppress_echo: Cell<bool>,
    pub(super) events: RefCell<Vec<Win32RawEvent<Win32Hwnd>>>,
    pub(super) on_wake: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Win32SharedState {
    pub(super) fn new() -> Self {
        Self {
            parent_alive: Cell::new(true),
            subclass_installed: Cell::new(false),
            suppress_echo: Cell::new(false),
            events: RefCell::new(Vec::new()),
            on_wake: RefCell::new(None),
        }
    }

    pub(super) fn push_event(&self, event: Win32RawEvent<Win32Hwnd>) {
        if let Ok(mut queue) = self.events.try_borrow_mut() {
            queue.push(event);
        }
    }

    pub(super) fn notify_wake(&self, parent_hwnd: HWND) {
        let wake = self.on_wake.try_borrow().ok().and_then(|cb| cb.clone());
        if let Some(wake) = wake {
            wake();
            return;
        }
        // SAFETY: `parent_hwnd` is the live UI-thread parent HWND dispatching a window message.
        unsafe {
            InvalidateRect(parent_hwnd, ptr::null(), 0);
        }
    }
}

pub(super) unsafe extern "system" fn parent_subclass_proc(
    hwnd: HWND,
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uidsubclass: usize,
    dwrefdata: usize,
) -> LRESULT {
    if dwrefdata != 0 {
        // SAFETY: `dwrefdata` originates from `Rc::into_raw` in `install_subclass`. Taking a
        // temporary `Rc` guard guarantees `Win32SharedState` stays alive for this stack frame
        // even if `notify_wake` re-entrantly triggers `WM_NCDESTROY` or host teardown.
        let state_ptr = dwrefdata as *const Win32SharedState;
        let state = unsafe {
            Rc::increment_strong_count(state_ptr);
            Rc::from_raw(state_ptr)
        };
        if umsg == WM_NCDESTROY {
            state.parent_alive.set(false);
            state.push_event(Win32RawEvent::ParentDestroyed);
            if state.subclass_installed.replace(false) {
                // SAFETY: `WM_NCDESTROY` is terminal for `hwnd`; reclaim single installed `Rc`.
                unsafe {
                    RemoveWindowSubclass(hwnd, Some(parent_subclass_proc), uidsubclass);
                    drop(Rc::from_raw(state_ptr));
                }
            }
            drop(state);
            return unsafe { DefSubclassProc(hwnd, umsg, wparam, lparam) };
        }

        if state.parent_alive.get()
            && let Some(ev) =
                parse_subclass_message(umsg, wparam, lparam, state.suppress_echo.get())
        {
            state.push_event(ev);
            state.notify_wake(hwnd);
        }
    }

    // SAFETY: Forwarding all messages to `DefSubclassProc` preserves winit's original WNDPROC.
    unsafe { DefSubclassProc(hwnd, umsg, wparam, lparam) }
}
