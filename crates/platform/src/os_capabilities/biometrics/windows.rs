//! Windows Hello (`Windows.Security.Credentials.UI.UserConsentVerifier`) over WinRT COM ABI
//! dynamically loaded from `combase.dll` (zero subprocesses, zero extra link libraries).

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;
use std::time::{Duration, Instant};

use ironside_core::os_capabilities::{
    BiometricAuthRequest, BiometricAuthResult, BiometricAvailability, OsCapabilityError,
    OsCapabilityResult,
};

use super::{map_windows_hello_availability, map_windows_hello_verification_result};

type HResult = i32;
type HString = *mut c_void;

const S_OK: HResult = 0;
const S_FALSE: HResult = 1;
const RPC_E_CHANGED_MODE: HResult = 0x8001_0106u32 as i32;
const RO_INIT_MULTITHREADED: u32 = 1;
const ASYNC_STATUS_STARTED: u32 = 0;
const ASYNC_STATUS_COMPLETED: u32 = 1;
const ASYNC_STATUS_CANCELED: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

// Windows.Security.Credentials.UI.IUserConsentVerifierStatics
const IID_IUSER_CONSENT_VERIFIER_STATICS: Guid = Guid {
    data1: 0xAF4F_3F91,
    data2: 0x564C,
    data3: 0x4DDC,
    data4: [0xB8, 0xB5, 0x97, 0x34, 0x47, 0x62, 0x7C, 0x65],
};

// Windows.Foundation.IAsyncInfo
const IID_IASYNC_INFO: Guid = Guid {
    data1: 0x0000_0036,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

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

struct CombaseApi {
    module: *mut c_void,
    ro_init: RoInitializeFn,
    ro_uninit: RoUninitializeFn,
    create_string: WindowsCreateStringFn,
    delete_string: WindowsDeleteStringFn,
    get_factory: RoGetActivationFactoryFn,
}

impl CombaseApi {
    fn load() -> Option<Self> {
        let name: Vec<u16> = "combase.dll\0".encode_utf16().collect();
        let module = unsafe { LoadLibraryW(name.as_ptr()) };
        if module.is_null() {
            return None;
        }
        unsafe {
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
                let _ = FreeLibrary(module);
                return None;
            }
            Some(Self {
                module,
                ro_init: std::mem::transmute::<*const c_void, RoInitializeFn>(p_init),
                ro_uninit: std::mem::transmute::<*const c_void, RoUninitializeFn>(p_uninit),
                create_string: std::mem::transmute::<*const c_void, WindowsCreateStringFn>(
                    p_create,
                ),
                delete_string: std::mem::transmute::<*const c_void, WindowsDeleteStringFn>(
                    p_delete,
                ),
                get_factory: std::mem::transmute::<*const c_void, RoGetActivationFactoryFn>(
                    p_factory,
                ),
            })
        }
    }

    fn create_hstring(&self, s: &str) -> OsCapabilityResult<HStringOwned<'_>> {
        let utf16: Vec<u16> = s.encode_utf16().collect();
        let len = u32::try_from(utf16.len()).map_err(|_| OsCapabilityError::InvalidInput)?;
        let mut raw: HString = ptr::null_mut();
        let hr = unsafe { (self.create_string)(utf16.as_ptr(), len, &mut raw) };
        if hr < 0 {
            return Err(OsCapabilityError::Internal(format!(
                "WindowsCreateString failed hr=0x{:08x}",
                hr as u32
            )));
        }
        Ok(HStringOwned { api: self, raw })
    }
}

impl Drop for CombaseApi {
    fn drop(&mut self) {
        if !self.module.is_null() {
            unsafe {
                let _ = FreeLibrary(self.module);
            }
        }
    }
}

struct RoGuard<'a> {
    api: &'a CombaseApi,
    should_uninit: bool,
}

impl<'a> RoGuard<'a> {
    fn enter(api: &'a CombaseApi) -> OsCapabilityResult<Self> {
        let hr = unsafe { (api.ro_init)(RO_INIT_MULTITHREADED) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self {
                api,
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self {
                api,
                should_uninit: false,
            })
        } else {
            Err(OsCapabilityError::Unavailable)
        }
    }
}

impl Drop for RoGuard<'_> {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { (self.api.ro_uninit)() };
        }
    }
}

struct HStringOwned<'a> {
    api: &'a CombaseApi,
    raw: HString,
}

impl Drop for HStringOwned<'_> {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                let _ = (self.api.delete_string)(self.raw);
            }
        }
    }
}

struct ComPtr(*mut c_void);

impl ComPtr {
    unsafe fn vtable_slot(&self, index: usize) -> *const c_void {
        unsafe {
            let vtable = *(self.0.cast::<*const *const c_void>());
            *vtable.add(index)
        }
    }

    fn query_interface(&self, iid: &Guid) -> Option<Self> {
        let mut out: *mut c_void = ptr::null_mut();
        let hr = unsafe {
            let qi: unsafe extern "system" fn(
                *mut c_void,
                *const Guid,
                *mut *mut c_void,
            ) -> HResult = std::mem::transmute::<*const c_void, _>(self.vtable_slot(0));
            qi(self.0, iid, &mut out)
        };
        if hr >= 0 && !out.is_null() {
            Some(Self(out))
        } else {
            None
        }
    }
}

impl Drop for ComPtr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute::<*const c_void, _>(self.vtable_slot(2));
                let _ = release(self.0);
            }
        }
    }
}

fn activate_verifier_statics(api: &CombaseApi) -> OsCapabilityResult<ComPtr> {
    let class_id = api.create_hstring("Windows.Security.Credentials.UI.UserConsentVerifier")?;
    let mut factory: *mut c_void = ptr::null_mut();
    let hr = unsafe {
        (api.get_factory)(
            class_id.raw,
            &IID_IUSER_CONSENT_VERIFIER_STATICS,
            &mut factory,
        )
    };
    if hr < 0 || factory.is_null() {
        return Err(OsCapabilityError::Unavailable);
    }
    Ok(ComPtr(factory))
}

fn await_async_u32(op: &ComPtr, timeout: Duration) -> OsCapabilityResult<u32> {
    let info = op
        .query_interface(&IID_IASYNC_INFO)
        .ok_or(OsCapabilityError::Unavailable)?;
    let deadline = Instant::now() + timeout;
    loop {
        let mut status: u32 = 0;
        let hr = unsafe {
            let get_status: unsafe extern "system" fn(*mut c_void, *mut u32) -> HResult =
                std::mem::transmute::<*const c_void, _>(info.vtable_slot(7));
            get_status(info.0, &mut status)
        };
        if hr < 0 {
            return Err(OsCapabilityError::Unavailable);
        }
        match status {
            ASYNC_STATUS_COMPLETED => {
                let mut result: u32 = 0;
                let res_hr = unsafe {
                    let get_results: unsafe extern "system" fn(*mut c_void, *mut u32) -> HResult =
                        std::mem::transmute::<*const c_void, _>(op.vtable_slot(8));
                    get_results(op.0, &mut result)
                };
                if res_hr < 0 {
                    return Err(OsCapabilityError::Unavailable);
                }
                return Ok(result);
            }
            ASYNC_STATUS_CANCELED => return Err(OsCapabilityError::Cancelled),
            ASYNC_STATUS_STARTED => {
                if Instant::now() >= deadline {
                    unsafe {
                        let cancel: unsafe extern "system" fn(*mut c_void) -> HResult =
                            std::mem::transmute::<*const c_void, _>(info.vtable_slot(9));
                        let _ = cancel(info.0);
                    }
                    return Err(OsCapabilityError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            _ => return Err(OsCapabilityError::Unavailable),
        }
    }
}

pub fn availability() -> OsCapabilityResult<BiometricAvailability> {
    let Some(api) = CombaseApi::load() else {
        return Ok(BiometricAvailability::unavailable(
            "WinRT combase.dll unavailable",
        ));
    };
    let Ok(_ro) = RoGuard::enter(&api) else {
        return Ok(BiometricAvailability::unavailable(
            "WinRT runtime initialization failed",
        ));
    };
    let Ok(statics) = activate_verifier_statics(&api) else {
        return Ok(BiometricAvailability::unavailable(
            "Windows Hello UserConsentVerifier unavailable",
        ));
    };
    let mut async_op: *mut c_void = ptr::null_mut();
    let hr = unsafe {
        let check: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HResult =
            std::mem::transmute::<*const c_void, _>(statics.vtable_slot(6));
        check(statics.0, &mut async_op)
    };
    if hr < 0 || async_op.is_null() {
        return Ok(BiometricAvailability::unavailable(
            "Windows Hello CheckAvailabilityAsync failed",
        ));
    }
    let op = ComPtr(async_op);
    match await_async_u32(&op, Duration::from_secs(2)) {
        Ok(code) => Ok(map_windows_hello_availability(code)),
        Err(_) => Ok(BiometricAvailability::unavailable(
            "Windows Hello availability query timed out",
        )),
    }
}

pub fn authenticate(request: &BiometricAuthRequest) -> OsCapabilityResult<BiometricAuthResult> {
    let api = CombaseApi::load().ok_or(OsCapabilityError::Unavailable)?;
    let _ro = RoGuard::enter(&api)?;
    let statics = activate_verifier_statics(&api)?;
    let msg = api.create_hstring(&request.reason)?;

    let mut async_op: *mut c_void = ptr::null_mut();
    let hr = unsafe {
        let req: unsafe extern "system" fn(*mut c_void, HString, *mut *mut c_void) -> HResult =
            std::mem::transmute::<*const c_void, _>(statics.vtable_slot(7));
        req(statics.0, msg.raw, &mut async_op)
    };
    if hr < 0 || async_op.is_null() {
        return Err(OsCapabilityError::Unavailable);
    }
    let op = ComPtr(async_op);
    let code = await_async_u32(&op, Duration::from_secs(120))?;
    map_windows_hello_verification_result(code)
}
