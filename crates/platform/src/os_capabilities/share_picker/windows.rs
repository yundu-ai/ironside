//! Windows zero-subprocess system share via WinRT `IDataTransferManagerInterop` (`combase.dll`)
//! with Win32 `ShellExecuteW` URL fallback when an owned foreground window is active.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;

use ironside_core::os_capabilities::{
    OsCapabilityError, OsCapabilityResult, ShareRequest, ShareResult,
};

use super::super::deeplink::deeplink_open_url;

type HResult = i32;
type HString = *mut c_void;

const S_OK: HResult = 0;
const S_FALSE: HResult = 1;
const RPC_E_CHANGED_MODE: HResult = 0x8001_0106u32 as i32;
const RO_INIT_MULTITHREADED: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

// IDataTransferManagerInterop {3A3DCD6C-3EAB-43DC-BCDE-45671CE800C8}
const IID_IDATA_TRANSFER_MANAGER_INTEROP: Guid = Guid {
    data1: 0x3A3D_CD6C,
    data2: 0x3EAB,
    data3: 0x43DC,
    data4: [0xBC, 0xDE, 0x45, 0x67, 0x1C, 0xE8, 0x00, 0xC8],
};

#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(lp_lib_file_name: *const u16) -> *mut c_void;
    fn GetProcAddress(hmodule: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
    fn FreeLibrary(hlib_module: *mut c_void) -> i32;
}

type RoInitializeFn = unsafe extern "system" fn(u32) -> HResult;
type RoUninitializeFn = unsafe extern "system" fn();
type WindowsCreateStringFn = unsafe extern "system" fn(*const u16, u32, *mut HString) -> HResult;
type WindowsDeleteStringFn = unsafe extern "system" fn(HString) -> HResult;
type RoGetActivationFactoryFn =
    unsafe extern "system" fn(HString, *const Guid, *mut *mut c_void) -> HResult;

fn owned_foreground_hwnd() -> Option<*mut c_void> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut pid: u32 = 0;
    let _ = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    (pid == std::process::id()).then_some(hwnd)
}

fn try_show_winrt_share_ui(hwnd: *mut c_void) -> bool {
    let lib_name: Vec<u16> = "combase.dll\0".encode_utf16().collect();
    let module = unsafe { LoadLibraryW(lib_name.as_ptr()) };
    if module.is_null() {
        return false;
    }

    let outcome = unsafe {
        let p_init = GetProcAddress(module, c"RoInitialize".as_ptr().cast::<u8>());
        let p_uninit = GetProcAddress(module, c"RoUninitialize".as_ptr().cast::<u8>());
        let p_create = GetProcAddress(module, c"WindowsCreateString".as_ptr().cast::<u8>());
        let p_delete = GetProcAddress(module, c"WindowsDeleteString".as_ptr().cast::<u8>());
        let p_factory = GetProcAddress(module, c"RoGetActivationFactory".as_ptr().cast::<u8>());
        if p_init.is_null()
            || p_uninit.is_null()
            || p_create.is_null()
            || p_delete.is_null()
            || p_factory.is_null()
        {
            false
        } else {
            let ro_init: RoInitializeFn = std::mem::transmute(p_init);
            let ro_uninit: RoUninitializeFn = std::mem::transmute(p_uninit);
            let create_str: WindowsCreateStringFn = std::mem::transmute(p_create);
            let delete_str: WindowsDeleteStringFn = std::mem::transmute(p_delete);
            let get_factory: RoGetActivationFactoryFn = std::mem::transmute(p_factory);

            let hr_init = ro_init(RO_INIT_MULTITHREADED);
            let should_uninit = hr_init == S_OK || hr_init == S_FALSE;
            if !should_uninit && hr_init != RPC_E_CHANGED_MODE {
                false
            } else {
                let class_utf16: Vec<u16> =
                    "Windows.ApplicationModel.DataTransfer.DataTransferManager"
                        .encode_utf16()
                        .collect();
                let mut hclass: HString = ptr::null_mut();
                let mut shown = false;
                if create_str(class_utf16.as_ptr(), class_utf16.len() as u32, &mut hclass) >= 0 {
                    let mut interop: *mut c_void = ptr::null_mut();
                    let hr_fac =
                        get_factory(hclass, &IID_IDATA_TRANSFER_MANAGER_INTEROP, &mut interop);
                    let _ = delete_str(hclass);
                    if hr_fac >= 0 && !interop.is_null() {
                        let vtable = *(interop.cast::<*const *const c_void>());
                        let show_ui: unsafe extern "system" fn(
                            *mut c_void,
                            *mut c_void,
                        ) -> HResult = std::mem::transmute(*vtable.add(7));
                        shown = show_ui(interop, hwnd) >= 0;
                        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                            std::mem::transmute(*vtable.add(2));
                        let _ = release(interop);
                    }
                }
                if should_uninit {
                    ro_uninit();
                }
                shown
            }
        }
    };

    unsafe {
        let _ = FreeLibrary(module);
    }
    outcome
}

pub fn share(request: &ShareRequest) -> OsCapabilityResult<ShareResult> {
    let Some(hwnd) = owned_foreground_hwnd() else {
        return Err(OsCapabilityError::Unavailable);
    };
    if try_show_winrt_share_ui(hwnd) {
        return Ok(ShareResult {
            completed: true,
            target_activity: Some("windows.DataTransferManager".to_string()),
        });
    }
    if let Some(url) = &request.url {
        let opened = deeplink_open_url(url)?;
        return Ok(ShareResult {
            completed: opened,
            target_activity: Some("windows.ShellExecuteW".to_string()),
        });
    }
    Err(OsCapabilityError::Unavailable)
}
