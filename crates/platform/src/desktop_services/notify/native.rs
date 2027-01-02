//! Platform-specific native desktop notification delivery backends (macOS, Linux, Windows).

#[cfg(all(
    not(target_arch = "wasm32"),
    any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
use std::sync::atomic::{AtomicU32, Ordering};

#[cfg(all(
    not(target_arch = "wasm32"),
    any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
use super::NotificationSpec;
#[cfg(all(not(target_arch = "wasm32"), target_os = "macos"))]
use super::resolve_macos_notification_identifier;
#[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
use super::{combine_subtitle_and_body, sanitize_plain_arg};

#[cfg(all(
    not(target_arch = "wasm32"),
    any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
static NEXT_NOTIFICATION_ID: AtomicU32 = AtomicU32::new(1);

#[cfg(all(not(target_arch = "wasm32"), target_os = "macos"))]
#[allow(unsafe_code)]
pub(super) fn send_macos_native(spec: &NotificationSpec) -> Result<u32, String> {
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Duration;

    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::rc::autoreleasepool;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::NSString;

    struct ObjcOwned(*mut AnyObject);
    impl Drop for ObjcOwned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _: () = msg_send![self.0, release];
                }
            }
        }
    }

    autoreleasepool(|_| {
        // `UNUserNotificationCenter::currentNotificationCenter` throws an Objective-C exception
        // when invoked from an unbundled executable without a `.app` bundle + `CFBundleIdentifier`.
        let valid_bundle = unsafe {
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
        };
        if !valid_bundle {
            return Err(
                "native macOS UNUserNotificationCenter requires a bundled .app with CFBundleIdentifier"
                    .to_string(),
            );
        }

        let center_cls = AnyClass::get(c"UNUserNotificationCenter").ok_or_else(|| {
            "UserNotifications framework is not linked in the current macOS process".to_string()
        })?;
        let content_cls = AnyClass::get(c"UNMutableNotificationContent")
            .ok_or_else(|| "UNMutableNotificationContent class unavailable".to_string())?;
        let req_cls = AnyClass::get(c"UNNotificationRequest")
            .ok_or_else(|| "UNNotificationRequest class unavailable".to_string())?;

        let center: *mut AnyObject = unsafe { msg_send![center_cls, currentNotificationCenter] };
        if center.is_null() {
            return Err("UNUserNotificationCenter returned null".to_string());
        }

        // Probe current authorization status with a short bounded wait so we fail fast on explicit
        // user denial and trigger the permission prompt when still undetermined (0 = NotDetermined,
        // 1 = Denied).
        let status_cell = Arc::new((Mutex::new(None::<isize>), Condvar::new()));
        let status_tx = Arc::clone(&status_cell);
        let settings_block = RcBlock::new(move |settings: *mut AnyObject| {
            let status = if settings.is_null() {
                None
            } else {
                Some(unsafe { msg_send![settings, authorizationStatus] })
            };
            let mut guard = status_tx.0.lock().unwrap_or_else(|e| e.into_inner());
            *guard = status;
            status_tx.1.notify_one();
        });
        unsafe {
            let _: () =
                msg_send![center, getNotificationSettingsWithCompletionHandler: &*settings_block];
        }
        let auth_status = {
            let guard = status_cell.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(status) = *guard {
                Some(status)
            } else {
                let (guard, _) = status_cell
                    .1
                    .wait_timeout(guard, Duration::from_millis(150))
                    .unwrap_or_else(|e| e.into_inner());
                *guard
            }
        };
        if auth_status == Some(1) {
            return Err(
                "macOS desktop notifications are denied by system authorization".to_string(),
            );
        }
        if auth_status == Some(0) {
            let auth_block = RcBlock::new(|_granted: Bool, _err: *mut AnyObject| {});
            let options: usize = (1 << 0) | (1 << 1) | (1 << 2); // Badge | Sound | Alert
            unsafe {
                let _: () = msg_send![
                    center,
                    requestAuthorizationWithOptions: options,
                    completionHandler: &*auth_block
                ];
            }
        }

        let id = NEXT_NOTIFICATION_ID.fetch_add(1, Ordering::Relaxed);
        let content = unsafe {
            let alloc: *mut AnyObject = msg_send![content_cls, alloc];
            let init: *mut AnyObject = msg_send![alloc, init];
            ObjcOwned(init)
        };
        if content.0.is_null() {
            return Err("failed to allocate UNMutableNotificationContent".to_string());
        }

        unsafe {
            let title = NSString::from_str(&spec.title);
            let body = NSString::from_str(&spec.body);
            let _: () = msg_send![content.0, setTitle: &*title];
            let _: () = msg_send![content.0, setBody: &*body];
            if let Some(sub) = spec.subtitle.as_deref().filter(|s| !s.is_empty()) {
                let sub_ns = NSString::from_str(sub);
                let _: () = msg_send![content.0, setSubtitle: &*sub_ns];
            }
            if spec.effective_sound()
                && let Some(sound_cls) = AnyClass::get(c"UNNotificationSound")
            {
                let default_sound: *mut AnyObject = msg_send![sound_cls, defaultSound];
                if !default_sound.is_null() {
                    let _: () = msg_send![content.0, setSound: default_sound];
                }
            }
            if let Some(badge) = spec.badge
                && let Some(num_cls) = AnyClass::get(c"NSNumber")
            {
                let badge_num: *mut AnyObject = msg_send![num_cls, numberWithUnsignedInt: badge];
                if !badge_num.is_null() {
                    let _: () = msg_send![content.0, setBadge: badge_num];
                }
            }

            let identifier = resolve_macos_notification_identifier(spec, id);
            let req_id = NSString::from_str(&identifier);
            let nil_trigger: *mut AnyObject = std::ptr::null_mut();
            let req: *mut AnyObject = msg_send![
                req_cls,
                requestWithIdentifier: &*req_id,
                content: content.0,
                trigger: nil_trigger
            ];
            if req.is_null() {
                return Err("failed to create UNNotificationRequest".to_string());
            }
            let nil_handler: *mut AnyObject = std::ptr::null_mut();
            let _: () =
                msg_send![center, addNotificationRequest: req, withCompletionHandler: nil_handler];
        }
        Ok(id)
    })
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "linux"))]
pub(super) fn send_linux_dbus(spec: &NotificationSpec, replaces_id: u32) -> Result<u32, String> {
    use super::super::dbus::{SessionDbusConnection, decode_plain_u32};

    let payload = super::encode_linux_notify_body(spec, replaces_id);
    let mut conn = SessionDbusConnection::connect()?;
    let reply = conn.call(
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
        "Notify",
        "susssasa{sv}i",
        &payload,
    )?;
    Ok(decode_plain_u32(&reply)
        .unwrap_or_else(|| NEXT_NOTIFICATION_ID.fetch_add(1, Ordering::Relaxed)))
}

/// Delivers a native Win32 Action Center / balloon Toast via `Shell_NotifyIconW(NIM_ADD, NIF_INFO)`.
///
/// The unique `uID` entry is retained across the visible notification window and removed
/// asynchronously via `NIM_DELETE` on a single lazily spawned background cleanup thread (avoiding
/// immediate retraction right after `NIM_ADD`). Note that `NIF_INFO` delivers title/body into
/// Windows Action Center without interactive WinRT XML action buttons.
#[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
#[allow(unsafe_code)]
pub(super) fn send_windows_native(
    spec: &NotificationSpec,
    replaces_id: u32,
) -> Result<u32, String> {
    use windows_sys::Win32::UI::Shell::{
        NIF_INFO, NIIF_INFO, NIIF_NOSOUND, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };

    let id = if replaces_id > 0 {
        let mut old: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        old.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        old.uID = replaces_id;
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &old) };
        replaces_id
    } else {
        NEXT_NOTIFICATION_ID.fetch_add(1, Ordering::Relaxed)
    };
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.uID = id;
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = if spec.effective_sound() {
        NIIF_INFO
    } else {
        NIIF_INFO | NIIF_NOSOUND
    };

    let title = sanitize_plain_arg(&spec.title);
    let body = combine_subtitle_and_body(spec.subtitle.as_deref(), &sanitize_plain_arg(&spec.body));
    write_utf16_fixed(&title, &mut data.szInfoTitle);
    write_utf16_fixed(&body, &mut data.szInfo);

    let added = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
    if added == 0 {
        return Err("Win32 Shell_NotifyIconW failed to present native notification".to_string());
    }
    schedule_windows_notify_cleanup(id);
    Ok(id)
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
#[allow(unsafe_code)]
fn schedule_windows_notify_cleanup(id: u32) {
    use std::collections::VecDeque;
    use std::sync::{Condvar, Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::Shell::{NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};

    const DISPLAY_RETENTION: Duration = Duration::from_secs(10);
    struct CleanupQueue {
        state: Mutex<(VecDeque<(Instant, u32)>, bool)>,
        cv: Condvar,
    }
    static QUEUE: OnceLock<CleanupQueue> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| CleanupQueue {
        state: Mutex::new((VecDeque::new(), false)),
        cv: Condvar::new(),
    });

    let should_spawn = {
        let mut guard = queue.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.0.push_back((Instant::now() + DISPLAY_RETENTION, id));
        queue.cv.notify_one();
        !std::mem::replace(&mut guard.1, true)
    };
    if !should_spawn {
        return;
    }

    let spawned = std::thread::Builder::new()
        .name("ironside-win-notify-cleanup".into())
        .spawn(move || {
            loop {
                let due_id = {
                    let mut guard = queue.state.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        let Some(&(due, next_id)) = guard.0.front() else {
                            guard.1 = false;
                            return;
                        };
                        let now = Instant::now();
                        if now >= due {
                            guard.0.pop_front();
                            break next_id;
                        }
                        let (next, _) = queue
                            .cv
                            .wait_timeout(guard, due.saturating_duration_since(now))
                            .unwrap_or_else(|e| e.into_inner());
                        guard = next;
                    }
                };
                let mut cleanup: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
                cleanup.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                cleanup.uID = due_id;
                let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &cleanup) };
            }
        });
    if spawned.is_err() {
        queue.state.lock().unwrap_or_else(|e| e.into_inner()).1 = false;
    }
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
fn write_utf16_fixed(input: &str, dest: &mut [u16]) {
    if dest.is_empty() {
        return;
    }
    let max = dest.len() - 1;
    let mut idx = 0usize;
    for unit in input.encode_utf16() {
        if idx >= max {
            break;
        }
        dest[idx] = unit;
        idx += 1;
    }
    dest[idx] = 0;
}
