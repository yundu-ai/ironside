//! macOS Security.framework + CoreFoundation Keychain Services (zero subprocesses).

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;

use ironside_core::os_capabilities::{
    OsCapabilityError, OsCapabilityResult, SecureStorageEntry, SecureStorageKey,
};

use super::map_macos_sec_status;

type CFTypeRef = *const c_void;
type CFDictionaryRef = *const c_void;
type CFMutableDictionaryRef = *mut c_void;
type CFStringRef = *const c_void;
type CFDataRef = *const c_void;
type CFAllocatorRef = *const c_void;
type OSStatus = i32;

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const ERR_SEC_SUCCESS: OSStatus = 0;
const ERR_SEC_DUPLICATE_ITEM: OSStatus = -25299;
const ERR_SEC_ITEM_NOT_FOUND: OSStatus = -25300;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFAllocatorDefault: CFAllocatorRef;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFBooleanTrue: CFTypeRef;

    fn CFDictionaryCreateMutable(
        allocator: CFAllocatorRef,
        capacity: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFMutableDictionaryRef;
    fn CFDictionarySetValue(dict: CFMutableDictionaryRef, key: CFTypeRef, value: CFTypeRef);
    fn CFStringCreateWithBytes(
        alloc: CFAllocatorRef,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external_representation: u8,
    ) -> CFStringRef;
    fn CFDataCreate(alloc: CFAllocatorRef, bytes: *const u8, length: isize) -> CFDataRef;
    fn CFDataGetLength(data: CFDataRef) -> isize;
    fn CFDataGetBytePtr(data: CFDataRef) -> *const u8;
    fn CFRelease(cf: CFTypeRef);
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecClass: CFTypeRef;
    static kSecClassGenericPassword: CFTypeRef;
    static kSecAttrService: CFTypeRef;
    static kSecAttrAccount: CFTypeRef;
    static kSecValueData: CFTypeRef;
    static kSecReturnData: CFTypeRef;
    static kSecMatchLimit: CFTypeRef;
    static kSecMatchLimitOne: CFTypeRef;

    fn SecItemAdd(attributes: CFDictionaryRef, result: *mut CFTypeRef) -> OSStatus;
    fn SecItemCopyMatching(query: CFDictionaryRef, result: *mut CFTypeRef) -> OSStatus;
    fn SecItemUpdate(query: CFDictionaryRef, attributes_to_update: CFDictionaryRef) -> OSStatus;
    fn SecItemDelete(query: CFDictionaryRef) -> OSStatus;
}

struct CfOwned(CFTypeRef);

impl Drop for CfOwned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn new_mutable_dict() -> OsCapabilityResult<CfOwned> {
    let dict = unsafe {
        CFDictionaryCreateMutable(
            kCFAllocatorDefault,
            0,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        )
    };
    if dict.is_null() {
        return Err(OsCapabilityError::Internal(
            "CFDictionaryCreateMutable returned null".to_string(),
        ));
    }
    Ok(CfOwned(dict.cast::<c_void>()))
}

fn cf_string(s: &str) -> OsCapabilityResult<CfOwned> {
    let raw = unsafe {
        CFStringCreateWithBytes(
            kCFAllocatorDefault,
            s.as_ptr(),
            s.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            0,
        )
    };
    if raw.is_null() {
        return Err(OsCapabilityError::Internal(
            "CFStringCreateWithBytes returned null".to_string(),
        ));
    }
    Ok(CfOwned(raw))
}

fn cf_data(bytes: &[u8]) -> OsCapabilityResult<CfOwned> {
    let raw = unsafe { CFDataCreate(kCFAllocatorDefault, bytes.as_ptr(), bytes.len() as isize) };
    if raw.is_null() {
        return Err(OsCapabilityError::Internal(
            "CFDataCreate returned null".to_string(),
        ));
    }
    Ok(CfOwned(raw))
}

fn build_base_query(key: &SecureStorageKey) -> OsCapabilityResult<CfOwned> {
    let dict = new_mutable_dict()?;
    let service = cf_string(&key.service)?;
    let account = cf_string(&key.account)?;
    unsafe {
        let mdict = dict.0 as CFMutableDictionaryRef;
        CFDictionarySetValue(mdict, kSecClass, kSecClassGenericPassword);
        CFDictionarySetValue(mdict, kSecAttrService, service.0);
        CFDictionarySetValue(mdict, kSecAttrAccount, account.0);
    }
    Ok(dict)
}

pub fn get(key: &SecureStorageKey) -> OsCapabilityResult<Option<Vec<u8>>> {
    let query = build_base_query(key)?;
    unsafe {
        let mdict = query.0 as CFMutableDictionaryRef;
        CFDictionarySetValue(mdict, kSecReturnData, kCFBooleanTrue);
        CFDictionarySetValue(mdict, kSecMatchLimit, kSecMatchLimitOne);
    }
    let mut out: CFTypeRef = ptr::null();
    let status = unsafe { SecItemCopyMatching(query.0, &mut out) };
    if status == ERR_SEC_ITEM_NOT_FOUND {
        return Ok(None);
    }
    if status != ERR_SEC_SUCCESS {
        return Err(map_macos_sec_status(status));
    }
    if out.is_null() {
        return Ok(None);
    }
    let owned = CfOwned(out);
    let len = unsafe { CFDataGetLength(owned.0) };
    if len <= 0 {
        return Ok(Some(Vec::new()));
    }
    let ptr = unsafe { CFDataGetBytePtr(owned.0) };
    if ptr.is_null() {
        return Ok(Some(Vec::new()));
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
    Ok(Some(slice.to_vec()))
}

pub fn set(entry: &SecureStorageEntry) -> OsCapabilityResult<()> {
    let key = entry.key();
    let attrs = build_base_query(&key)?;
    let data = cf_data(&entry.secret)?;
    unsafe {
        CFDictionarySetValue(attrs.0 as CFMutableDictionaryRef, kSecValueData, data.0);
    }
    let status = unsafe { SecItemAdd(attrs.0, ptr::null_mut()) };
    if status == ERR_SEC_SUCCESS {
        return Ok(());
    }
    if status == ERR_SEC_DUPLICATE_ITEM {
        let query = build_base_query(&key)?;
        let update = new_mutable_dict()?;
        unsafe {
            CFDictionarySetValue(update.0 as CFMutableDictionaryRef, kSecValueData, data.0);
        }
        let upd_status = unsafe { SecItemUpdate(query.0, update.0) };
        return if upd_status == ERR_SEC_SUCCESS {
            Ok(())
        } else {
            Err(map_macos_sec_status(upd_status))
        };
    }
    Err(map_macos_sec_status(status))
}

pub fn delete(key: &SecureStorageKey) -> OsCapabilityResult<bool> {
    let query = build_base_query(key)?;
    let status = unsafe { SecItemDelete(query.0) };
    match status {
        ERR_SEC_SUCCESS => Ok(true),
        ERR_SEC_ITEM_NOT_FOUND => Ok(false),
        other => Err(map_macos_sec_status(other)),
    }
}
