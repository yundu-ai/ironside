//! macOS native dynamic permission status probing via ObjC runtime and lazy framework loading
//! (zero subprocesses).

#![allow(unsafe_code)]

use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use block2::RcBlock;
use ironside_core::os_capabilities::{OsCapabilityResult, OsPermission, PermissionStatus};
use objc2::msg_send;
use objc2::rc::autoreleasepool;
use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
use objc2_foundation::NSString;

use super::{
    map_apple_av_auth_status, map_apple_location_auth_status, map_apple_notification_auth_status,
    map_apple_photos_auth_status,
};

const RTLD_LAZY: c_int = 0x1;
const RTLD_LOCAL: c_int = 0x4;

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
}

fn load_framework_class(framework_path: &CStr, class_name: &CStr) -> Option<&'static AnyClass> {
    if let Some(cls) = AnyClass::get(class_name) {
        return Some(cls);
    }
    unsafe {
        let _ = dlopen(framework_path.as_ptr(), RTLD_LAZY | RTLD_LOCAL);
    }
    AnyClass::get(class_name)
}

fn has_valid_app_bundle() -> bool {
    unsafe {
        AnyClass::get(c"NSBundle").is_some_and(|cls| {
            let main: *mut AnyObject = msg_send![cls, mainBundle];
            if main.is_null() {
                return false;
            }
            let bid: *mut NSString = msg_send![main, bundleIdentifier];
            let path: *mut NSString = msg_send![main, bundlePath];
            !bid.is_null()
                && !(*bid).to_string().is_empty()
                && !path.is_null()
                && (*path).to_string().ends_with(".app")
        })
    }
}

pub fn query(permission: OsPermission) -> OsCapabilityResult<PermissionStatus> {
    autoreleasepool(|_| match permission {
        OsPermission::Camera => Ok(query_av_media("vide")),
        OsPermission::Microphone => Ok(query_av_media("soun")),
        OsPermission::Photos => Ok(query_photos()),
        OsPermission::Notifications => Ok(query_notifications()),
        OsPermission::LocationWhenInUse => Ok(query_location(false)),
        OsPermission::LocationAlways => Ok(query_location(true)),
        OsPermission::Contacts => Ok(query_contacts()),
        OsPermission::Bluetooth => Ok(query_bluetooth()),
        OsPermission::Files => Ok(PermissionStatus::Granted),
        OsPermission::Biometrics => Ok(PermissionStatus::NotDetermined),
    })
}

fn query_av_media(media_type: &str) -> PermissionStatus {
    let Some(cls) = load_framework_class(
        c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation",
        c"AVCaptureDevice",
    ) else {
        return PermissionStatus::NotDetermined;
    };
    unsafe {
        let ns_media = NSString::from_str(media_type);
        let status: isize = msg_send![cls, authorizationStatusForMediaType: &*ns_media];
        map_apple_av_auth_status(status)
    }
}

fn query_photos() -> PermissionStatus {
    let Some(cls) = load_framework_class(
        c"/System/Library/Frameworks/Photos.framework/Photos",
        c"PHPhotoLibrary",
    ) else {
        return PermissionStatus::NotDetermined;
    };
    unsafe {
        let level_sel = Sel::register(c"authorizationStatusForAccessLevel:");
        let responds: Bool = msg_send![cls, respondsToSelector: level_sel];
        let raw: isize = if responds.as_bool() {
            // PHAccessLevelReadWrite = 2
            msg_send![cls, authorizationStatusForAccessLevel: 2isize]
        } else {
            msg_send![cls, authorizationStatus]
        };
        map_apple_photos_auth_status(raw)
    }
}

fn query_location(always_required: bool) -> PermissionStatus {
    let Some(cls) = load_framework_class(
        c"/System/Library/Frameworks/CoreLocation.framework/CoreLocation",
        c"CLLocationManager",
    ) else {
        return PermissionStatus::NotDetermined;
    };
    unsafe {
        let raw: i32 = msg_send![cls, authorizationStatus];
        map_apple_location_auth_status(raw, always_required)
    }
}

fn query_contacts() -> PermissionStatus {
    let Some(cls) = load_framework_class(
        c"/System/Library/Frameworks/Contacts.framework/Contacts",
        c"CNContactStore",
    ) else {
        return PermissionStatus::NotDetermined;
    };
    unsafe {
        // CNEntityTypeContacts = 0
        let raw: isize = msg_send![cls, authorizationStatusForEntityType: 0isize];
        map_apple_photos_auth_status(raw)
    }
}

fn query_bluetooth() -> PermissionStatus {
    let Some(cls) = load_framework_class(
        c"/System/Library/Frameworks/CoreBluetooth.framework/CoreBluetooth",
        c"CBManager",
    ) else {
        return PermissionStatus::NotDetermined;
    };
    unsafe {
        let raw: isize = msg_send![cls, authorization];
        map_apple_av_auth_status(raw)
    }
}

fn query_notifications() -> PermissionStatus {
    // `UNUserNotificationCenter::currentNotificationCenter` throws an ObjC exception outside
    // a bundled `.app` with `CFBundleIdentifier`.
    if !has_valid_app_bundle() {
        return PermissionStatus::NotDetermined;
    }
    let Some(center_cls) = load_framework_class(
        c"/System/Library/Frameworks/UserNotifications.framework/UserNotifications",
        c"UNUserNotificationCenter",
    ) else {
        return PermissionStatus::NotDetermined;
    };
    let center: *mut AnyObject = unsafe { msg_send![center_cls, currentNotificationCenter] };
    if center.is_null() {
        return PermissionStatus::NotDetermined;
    }

    let slot = Arc::new((Mutex::new(None::<isize>), Condvar::new()));
    let slot_tx = Arc::clone(&slot);
    let block = RcBlock::new(move |settings: *mut AnyObject| {
        let status = if settings.is_null() {
            None
        } else {
            Some(unsafe { msg_send![settings, authorizationStatus] })
        };
        let mut guard = slot_tx.0.lock().unwrap_or_else(|e| e.into_inner());
        *guard = status;
        slot_tx.1.notify_one();
    });
    unsafe {
        let _: () = msg_send![center, getNotificationSettingsWithCompletionHandler: &*block];
    }
    let raw = {
        let guard = slot.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(status) = *guard {
            Some(status)
        } else {
            let (guard, _) = slot
                .1
                .wait_timeout(guard, Duration::from_millis(150))
                .unwrap_or_else(|e| e.into_inner());
            *guard
        }
    };
    raw.map_or(
        PermissionStatus::NotDetermined,
        map_apple_notification_auth_status,
    )
}
