//! macOS zero-subprocess deep-link opening (`NSWorkspace::openURL:`) and LaunchServices URL
//! scheme registration (`CoreServices` `LSSetDefaultHandlerForURLScheme`).

#![allow(unsafe_code)]

use std::ffi::c_void;

use ironside_core::os_capabilities::{OsCapabilityError, OsCapabilityResult};
use objc2::msg_send;
use objc2::rc::autoreleasepool;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_foundation::NSString;

use crate::desktop_services::UrlSchemeRegistration;

type CFTypeRef = *const c_void;
type CFAllocatorRef = *const c_void;
type CFStringRef = *const c_void;
type OSStatus = i32;

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFAllocatorDefault: CFAllocatorRef;
    fn CFStringCreateWithBytes(
        alloc: CFAllocatorRef,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external_representation: u8,
    ) -> CFStringRef;
    fn CFRelease(cf: CFTypeRef);
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn LSSetDefaultHandlerForURLScheme(
        in_url_scheme: CFStringRef,
        in_handler_bundle_id: CFStringRef,
    ) -> OSStatus;
}

struct CfOwned(CFTypeRef);

impl Drop for CfOwned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn cf_str(s: &str) -> Option<CfOwned> {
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
        None
    } else {
        Some(CfOwned(raw))
    }
}

fn main_bundle_id() -> Option<String> {
    autoreleasepool(|_| unsafe {
        let cls = AnyClass::get(c"NSBundle")?;
        let main: *mut AnyObject = msg_send![cls, mainBundle];
        if main.is_null() {
            return None;
        }
        let bid: *mut NSString = msg_send![main, bundleIdentifier];
        let path: *mut NSString = msg_send![main, bundlePath];
        if bid.is_null() || path.is_null() {
            return None;
        }
        let bid_str = (*bid).to_string();
        let path_str = (*path).to_string();
        if !bid_str.is_empty() && path_str.ends_with(".app") {
            Some(bid_str)
        } else {
            None
        }
    })
}

pub fn open_url(url: &str) -> OsCapabilityResult<bool> {
    autoreleasepool(|_| unsafe {
        let Some(ws_cls) = AnyClass::get(c"NSWorkspace") else {
            return Err(OsCapabilityError::Unavailable);
        };
        let Some(url_cls) = AnyClass::get(c"NSURL") else {
            return Err(OsCapabilityError::Unavailable);
        };
        let ws: *mut AnyObject = msg_send![ws_cls, sharedWorkspace];
        if ws.is_null() {
            return Err(OsCapabilityError::Unavailable);
        }
        let ns_str = NSString::from_str(url);
        let ns_url: *mut AnyObject = msg_send![url_cls, URLWithString: &*ns_str];
        if ns_url.is_null() {
            return Err(OsCapabilityError::InvalidInput);
        }
        let ok: Bool = msg_send![ws, openURL: ns_url];
        Ok(ok.as_bool())
    })
}

pub fn register_scheme(reg: &UrlSchemeRegistration) -> OsCapabilityResult<()> {
    let plist = reg.to_macos_info_plist_fragment();
    if plist.is_empty() {
        return Err(OsCapabilityError::InvalidInput);
    }

    // Bind LaunchServices handler when running inside a real bundled `.app`; unbundled test/CLI
    // binaries retain static Info.plist validation without mutating user LaunchServices DB.
    if let Some(live_bundle_id) = main_bundle_id() {
        let target_bundle = if reg.bundle_id.trim().is_empty() {
            live_bundle_id
        } else {
            reg.bundle_id.clone()
        };
        if let (Some(cf_scheme), Some(cf_bid)) = (cf_str(&reg.scheme), cf_str(&target_bundle)) {
            let status = unsafe { LSSetDefaultHandlerForURLScheme(cf_scheme.0, cf_bid.0) };
            if status != 0 {
                return Err(OsCapabilityError::Internal(format!(
                    "LSSetDefaultHandlerForURLScheme failed OSStatus={status}"
                )));
            }
        }
    }
    Ok(())
}
