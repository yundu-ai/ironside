//! macOS `UNUserNotificationCenter` notification cancellation (zero subprocesses).

#![allow(unsafe_code)]

use ironside_core::os_capabilities::{OsCapabilityError, OsCapabilityResult};
use objc2::msg_send;
use objc2::rc::autoreleasepool;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::NSString;

use super::parse_numeric_notification_id;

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

pub fn cancel(
    id: &str,
    resolved_os_id: Option<u32>,
    aliases: &[String],
) -> OsCapabilityResult<bool> {
    autoreleasepool(|_| {
        if !has_valid_app_bundle() {
            return Err(OsCapabilityError::Unavailable);
        }
        let center_cls =
            AnyClass::get(c"UNUserNotificationCenter").ok_or(OsCapabilityError::Unavailable)?;
        let array_cls = AnyClass::get(c"NSMutableArray").ok_or(OsCapabilityError::Unavailable)?;

        unsafe {
            let center: *mut AnyObject = msg_send![center_cls, currentNotificationCenter];
            if center.is_null() {
                return Err(OsCapabilityError::Unavailable);
            }
            let ids: *mut AnyObject = msg_send![array_cls, array];
            if ids.is_null() {
                return Err(OsCapabilityError::Unavailable);
            }
            let mut seen = Vec::new();
            let mut push_id = |candidate: &str| {
                if !candidate.is_empty() && !seen.iter().any(|existing| existing == candidate) {
                    seen.push(candidate.to_string());
                    let ns = NSString::from_str(candidate);
                    let _: () = msg_send![ids, addObject: &*ns];
                }
            };
            push_id(id);
            for alias in aliases {
                push_id(alias);
            }
            if let Some(num) = resolved_os_id.or_else(|| parse_numeric_notification_id(id)) {
                push_id(&format!("ironside-notify-{num}"));
            }
            let _: () = msg_send![center, removeDeliveredNotificationsWithIdentifiers: ids];
            let _: () = msg_send![center, removePendingNotificationRequestsWithIdentifiers: ids];
            Ok(true)
        }
    })
}
