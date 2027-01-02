//! Windows Win32 DPAPI + Credential Manager secure storage (zero subprocesses).

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;

use ironside_core::os_capabilities::{
    OsCapabilityError, OsCapabilityResult, SecureStorageEntry, SecureStorageKey,
};

use super::{format_windows_credential_target, map_windows_security_error};

const CRED_TYPE_GENERIC: u32 = 1;
const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
const ERROR_NOT_FOUND: u32 = 1168;

#[repr(C)]
struct FileTime {
    dw_low_date_time: u32,
    dw_high_date_time: u32,
}

#[repr(C)]
struct CredentialW {
    flags: u32,
    type_: u32,
    target_name: *mut u16,
    comment: *mut u16,
    last_written: FileTime,
    credential_blob_size: u32,
    credential_blob: *mut u8,
    persist: u32,
    attribute_count: u32,
    attributes: *mut c_void,
    target_alias: *mut u16,
    user_name: *mut u16,
}

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
    fn CredReadW(
        target_name: *const u16,
        type_: u32,
        flags: u32,
        credential: *mut *mut CredentialW,
    ) -> i32;
    fn CredDeleteW(target_name: *const u16, type_: u32, flags: u32) -> i32;
    fn CredFree(buffer: *mut c_void);
}

#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptProtectData(
        data_in: *const DataBlob,
        data_descr: *const u16,
        optional_entropy: *const DataBlob,
        reserved: *mut c_void,
        prompt_struct: *mut c_void,
        flags: u32,
        data_out: *mut DataBlob,
    ) -> i32;
    fn CryptUnprotectData(
        data_in: *const DataBlob,
        data_descr: *mut *mut u16,
        optional_entropy: *const DataBlob,
        reserved: *mut c_void,
        prompt_struct: *mut c_void,
        flags: u32,
        data_out: *mut DataBlob,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
    fn LocalFree(hmem: *mut c_void) -> *mut c_void;
}

fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn dpapi_protect(plain: &[u8]) -> OsCapabilityResult<Vec<u8>> {
    let mut buf = plain.to_vec();
    let input = DataBlob {
        cb_data: u32::try_from(buf.len()).map_err(|_| OsCapabilityError::InvalidInput)?,
        pb_data: if buf.is_empty() {
            ptr::null_mut()
        } else {
            buf.as_mut_ptr()
        },
    };
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(map_windows_security_error(unsafe { GetLastError() }));
    }
    let protected = if output.pb_data.is_null() || output.cb_data == 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) }.to_vec()
    };
    if !output.pb_data.is_null() {
        unsafe { LocalFree(output.pb_data.cast::<c_void>()) };
    }
    Ok(protected)
}

fn dpapi_unprotect(cipher: &[u8]) -> OsCapabilityResult<Vec<u8>> {
    let mut buf = cipher.to_vec();
    let input = DataBlob {
        cb_data: u32::try_from(buf.len()).map_err(|_| OsCapabilityError::InvalidInput)?,
        pb_data: if buf.is_empty() {
            ptr::null_mut()
        } else {
            buf.as_mut_ptr()
        },
    };
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            ptr::null_mut(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(map_windows_security_error(unsafe { GetLastError() }));
    }
    let plain = if output.pb_data.is_null() || output.cb_data == 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) }.to_vec()
    };
    if !output.pb_data.is_null() {
        unsafe { LocalFree(output.pb_data.cast::<c_void>()) };
    }
    Ok(plain)
}

pub fn get(key: &SecureStorageKey) -> OsCapabilityResult<Option<Vec<u8>>> {
    let target = to_wide_nul(&format_windows_credential_target(key));
    let mut cred_ptr: *mut CredentialW = ptr::null_mut();
    let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred_ptr) };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        if err == ERROR_NOT_FOUND {
            return Ok(None);
        }
        return Err(map_windows_security_error(err));
    }
    if cred_ptr.is_null() {
        return Ok(None);
    }
    let blob = unsafe {
        let cred = &*cred_ptr;
        if cred.credential_blob.is_null() || cred.credential_blob_size == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(cred.credential_blob, cred.credential_blob_size as usize)
                .to_vec()
        }
    };
    unsafe { CredFree(cred_ptr.cast::<c_void>()) };
    dpapi_unprotect(&blob).map(Some)
}

pub fn set(entry: &SecureStorageEntry) -> OsCapabilityResult<()> {
    let mut protected = dpapi_protect(&entry.secret)?;
    let mut target = to_wide_nul(&format_windows_credential_target(&entry.key()));
    let mut user = to_wide_nul(&entry.account);
    let cred = CredentialW {
        flags: 0,
        type_: CRED_TYPE_GENERIC,
        target_name: target.as_mut_ptr(),
        comment: ptr::null_mut(),
        last_written: FileTime {
            dw_low_date_time: 0,
            dw_high_date_time: 0,
        },
        credential_blob_size: u32::try_from(protected.len())
            .map_err(|_| OsCapabilityError::InvalidInput)?,
        credential_blob: if protected.is_empty() {
            ptr::null_mut()
        } else {
            protected.as_mut_ptr()
        },
        persist: CRED_PERSIST_LOCAL_MACHINE,
        attribute_count: 0,
        attributes: ptr::null_mut(),
        target_alias: ptr::null_mut(),
        user_name: user.as_mut_ptr(),
    };
    let ok = unsafe { CredWriteW(&cred, 0) };
    if ok == 0 {
        return Err(map_windows_security_error(unsafe { GetLastError() }));
    }
    Ok(())
}

pub fn delete(key: &SecureStorageKey) -> OsCapabilityResult<bool> {
    let target = to_wide_nul(&format_windows_credential_target(key));
    let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
    if ok != 0 {
        return Ok(true);
    }
    let err = unsafe { GetLastError() };
    if err == ERROR_NOT_FOUND {
        Ok(false)
    } else {
        Err(map_windows_security_error(err))
    }
}
