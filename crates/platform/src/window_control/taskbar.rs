//! Platform taskbar and dock progress integration (Windows `ITaskbarList3` & macOS `NSDockTile`).

#[cfg(feature = "winit-host")]
use winit::window::Window;

use super::TaskbarProgressState;
#[cfg(feature = "winit-host")]
use super::WindowControlError;

/// Denominator passed to Windows `ITaskbarList3::SetProgressValue` (`0..=10_000` basis points).
pub const WINDOWS_PROGRESS_TOTAL: u64 = 10_000;

/// Win32 `TBPF_*` flag constants mirrored as cross-platform `i32` values for pure unit testing.
pub const TBPF_FLAG_NOPROGRESS: i32 = 0;
pub const TBPF_FLAG_INDETERMINATE: i32 = 1;
pub const TBPF_FLAG_NORMAL: i32 = 2;
pub const TBPF_FLAG_ERROR: i32 = 4;
pub const TBPF_FLAG_PAUSED: i32 = 8;

/// Formats a normalized [`TaskbarProgressState`] into a concise macOS `NSDockTile` badge label.
///
/// Returns `None` for [`TaskbarProgressState::None`] (clearing any existing badge), `"…"` for
/// indeterminate progress, `"!"` for errors, and `"<0..=100>%"` for determinate states.
pub fn format_dock_badge_label(state: TaskbarProgressState) -> Option<String> {
    match state.normalized() {
        TaskbarProgressState::None => None,
        TaskbarProgressState::Indeterminate => Some("…".to_string()),
        TaskbarProgressState::Normal(v) | TaskbarProgressState::Paused(v) => {
            Some(format!("{}%", (v * 100.0).round() as u32))
        }
        TaskbarProgressState::Error(_) => Some("!".to_string()),
    }
}

/// Maps a normalized [`TaskbarProgressState`] into `(TBPFLAG, Option<completed>)` out of
/// [`WINDOWS_PROGRESS_TOTAL`] for Windows `ITaskbarList3`.
pub fn map_windows_progress(state: TaskbarProgressState) -> (i32, Option<u64>) {
    let scale = |v: f32| (f64::from(v) * (WINDOWS_PROGRESS_TOTAL as f64)).round() as u64;
    match state.normalized() {
        TaskbarProgressState::None => (TBPF_FLAG_NOPROGRESS, None),
        TaskbarProgressState::Indeterminate => (TBPF_FLAG_INDETERMINATE, None),
        TaskbarProgressState::Normal(v) => (TBPF_FLAG_NORMAL, Some(scale(v))),
        TaskbarProgressState::Paused(v) => (TBPF_FLAG_PAUSED, Some(scale(v))),
        TaskbarProgressState::Error(v) => (TBPF_FLAG_ERROR, Some(scale(v))),
    }
}

/// Applies taskbar or dock progress feedback to the host OS window.
#[cfg(feature = "winit-host")]
pub fn apply_taskbar_progress(
    window: &Window,
    state: TaskbarProgressState,
) -> Result<(), WindowControlError> {
    let normalized = state.normalized();

    #[cfg(target_os = "windows")]
    {
        windows_impl::apply(window, normalized)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = window;
        macos_impl::apply(normalized)
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = (window, normalized);
        Err(WindowControlError::Unsupported(
            "taskbar progress is not supported on web host",
        ))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_arch = "wasm32")))]
    {
        let _ = (window, normalized);
        Err(WindowControlError::Unsupported(
            "taskbar progress requires Windows ITaskbarList3 or macOS NSDockTile",
        ))
    }
}

#[cfg(all(feature = "winit-host", target_os = "macos"))]
mod macos_impl {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::{MainThreadMarker, NSString};

    use super::{TaskbarProgressState, WindowControlError, format_dock_badge_label};

    #[allow(unsafe_code)]
    pub(super) fn apply(state: TaskbarProgressState) -> Result<(), WindowControlError> {
        // AppKit's `NSApplication.sharedApplication.dockTile` must only be mutated on the main thread.
        if MainThreadMarker::new().is_none() {
            return Err(WindowControlError::Platform(
                "macOS NSDockTile updates must execute on the main thread".into(),
            ));
        }

        // SAFETY: Main-thread execution was just verified via `MainThreadMarker::new()`.
        // `NSApplication`, `sharedApplication`, `dockTile`, and `setBadgeLabel:` are standard
        // AppKit selectors with stable signatures across macOS versions.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if app.is_null() {
                return Err(WindowControlError::Platform(
                    "NSApplication.sharedApplication returned null".into(),
                ));
            }
            let dock_tile: *mut AnyObject = msg_send![app, dockTile];
            if dock_tile.is_null() {
                return Err(WindowControlError::Platform(
                    "NSApplication.dockTile returned null".into(),
                ));
            }
            let badge = format_dock_badge_label(state).map(|text| NSString::from_str(&text));
            let badge_ref: Option<&NSString> = badge.as_deref();
            let _: () = msg_send![dock_tile, setBadgeLabel: badge_ref];
        }
        Ok(())
    }
}

#[cfg(all(feature = "winit-host", target_os = "windows"))]
mod windows_impl {
    use std::ffi::c_void;
    use std::ptr;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{HWND, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows_sys::Win32::UI::Shell::{TBPFLAG, TaskbarList};
    use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl};
    use winit::window::Window;

    use super::{
        TaskbarProgressState, WINDOWS_PROGRESS_TOTAL, WindowControlError, map_windows_progress,
    };

    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;

    // Official Windows SDK IID for `ITaskbarList3`: {EA1AFB91-9E28-4B86-90E9-9E9F8A5EEFAF}.
    const IID_ITASKBAR_LIST3: GUID = GUID::from_u128(0xea1afb91_9e28_4b86_90e9_9e9f8a5eefaf);

    #[allow(unsafe_code)]
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> HRESULT;
        fn CoUninitialize();
        fn CoCreateInstance(
            rclsid: *const GUID,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const GUID,
            ppv: *mut *mut c_void,
        ) -> HRESULT;
    }

    /// Raw COM vtable prefix for `ITaskbarList3` (inherits `IUnknown` -> `ITaskbarList` -> `ITaskbarList2`).
    #[repr(C)]
    #[allow(dead_code)]
    struct ITaskbarList3Vtbl {
        base: IUnknown_Vtbl,
        hr_init: unsafe extern "system" fn(this: *mut c_void) -> HRESULT,
        add_tab: unsafe extern "system" fn(this: *mut c_void, hwnd: HWND) -> HRESULT,
        delete_tab: unsafe extern "system" fn(this: *mut c_void, hwnd: HWND) -> HRESULT,
        activate_tab: unsafe extern "system" fn(this: *mut c_void, hwnd: HWND) -> HRESULT,
        set_active_alt: unsafe extern "system" fn(this: *mut c_void, hwnd: HWND) -> HRESULT,
        mark_fullscreen_window:
            unsafe extern "system" fn(this: *mut c_void, hwnd: HWND, fullscreen: i32) -> HRESULT,
        set_progress_value: unsafe extern "system" fn(
            this: *mut c_void,
            hwnd: HWND,
            completed: u64,
            total: u64,
        ) -> HRESULT,
        set_progress_state:
            unsafe extern "system" fn(this: *mut c_void, hwnd: HWND, flags: TBPFLAG) -> HRESULT,
    }

    #[repr(C)]
    struct ITaskbarList3 {
        vtbl: *const ITaskbarList3Vtbl,
    }

    struct ComInitGuard {
        should_uninitialize: bool,
    }

    impl ComInitGuard {
        #[allow(unsafe_code)]
        fn init() -> Result<Self, WindowControlError> {
            // SAFETY: `CoInitializeEx(null, COINIT_APARTMENTTHREADED)` initializes COM on the
            // calling thread; `S_OK` and `S_FALSE` must be balanced with `CoUninitialize`, while
            // `RPC_E_CHANGED_MODE` indicates COM is already initialized in MTA mode.
            let hr = unsafe { CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED) };
            if hr == S_OK || hr == S_FALSE {
                Ok(Self {
                    should_uninitialize: true,
                })
            } else if hr == RPC_E_CHANGED_MODE {
                Ok(Self {
                    should_uninitialize: false,
                })
            } else {
                Err(WindowControlError::Platform(format!(
                    "CoInitializeEx failed with HRESULT 0x{:08x}",
                    hr as u32
                )))
            }
        }
    }

    impl Drop for ComInitGuard {
        #[allow(unsafe_code)]
        fn drop(&mut self) {
            if self.should_uninitialize {
                // SAFETY: Balances the matching `S_OK`/`S_FALSE` `CoInitializeEx` on this thread.
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    struct ComTaskbarGuard {
        ptr: *mut ITaskbarList3,
    }

    impl Drop for ComTaskbarGuard {
        #[allow(unsafe_code)]
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                // SAFETY: `self.ptr` was returned by `CoCreateInstance` with `IID_ITaskbarList3`
                // and has a valid `IUnknown_Vtbl::Release` entry; releasing once drops our ref.
                unsafe {
                    let vtbl = (*self.ptr).vtbl;
                    ((*vtbl).base.Release)(self.ptr.cast::<c_void>());
                }
            }
        }
    }

    fn check_hr(op: &'static str, hr: HRESULT) -> Result<(), WindowControlError> {
        if hr >= 0 {
            Ok(())
        } else {
            Err(WindowControlError::Platform(format!(
                "{op} failed with HRESULT 0x{:08x}",
                hr as u32
            )))
        }
    }

    #[allow(unsafe_code)]
    pub(super) fn apply(
        window: &Window,
        state: TaskbarProgressState,
    ) -> Result<(), WindowControlError> {
        let handle = window
            .window_handle()
            .map_err(|err| WindowControlError::Platform(err.to_string()))?;
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return Err(WindowControlError::Unsupported(
                "expected RawWindowHandle::Win32 for Windows taskbar progress",
            ));
        };
        let hwnd = win32.hwnd.get() as HWND;
        if hwnd.is_null() {
            return Err(WindowControlError::Platform(
                "Win32 HWND is null for taskbar progress".into(),
            ));
        }

        let _com = ComInitGuard::init()?;
        let mut raw_interface: *mut c_void = ptr::null_mut();
        // SAFETY: `TaskbarList` CLSID and `IID_ITASKBAR_LIST3` are valid COM GUIDs; `raw_interface`
        // receives a non-null `ITaskbarList3*` on success, immediately wrapped in `ComTaskbarGuard`.
        let hr = unsafe {
            CoCreateInstance(
                &TaskbarList,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBAR_LIST3,
                &mut raw_interface,
            )
        };
        check_hr("CoCreateInstance(TaskbarList)", hr)?;
        if raw_interface.is_null() {
            return Err(WindowControlError::Platform(
                "CoCreateInstance returned null ITaskbarList3".into(),
            ));
        }

        let taskbar = ComTaskbarGuard {
            ptr: raw_interface.cast::<ITaskbarList3>(),
        };
        let (tbp_flag, completed) = map_windows_progress(state);

        // SAFETY: `taskbar.ptr` is a live COM `ITaskbarList3` instance whose vtable matches the
        // official Windows SDK `ITaskbarList3` layout; `hwnd` is a valid non-null Win32 window.
        unsafe {
            let vtbl = (*taskbar.ptr).vtbl;
            check_hr("ITaskbarList::HrInit", ((*vtbl).hr_init)(raw_interface))?;
            check_hr(
                "ITaskbarList3::SetProgressState",
                ((*vtbl).set_progress_state)(raw_interface, hwnd, tbp_flag as TBPFLAG),
            )?;
            if let Some(value) = completed {
                check_hr(
                    "ITaskbarList3::SetProgressValue",
                    ((*vtbl).set_progress_value)(
                        raw_interface,
                        hwnd,
                        value,
                        WINDOWS_PROGRESS_TOTAL,
                    ),
                )?;
            }
        }
        Ok(())
    }
}
