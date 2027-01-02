//! Layer B declarative C-FFI entry points for screen-reader-gated incremental accessibility
//! patches (ADR-0040 §4) and unified 8-domain OS capabilities governance (ADR-0035 / Ticket 09).

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use std::slice;
use std::sync::Arc;

use super::IronsideAppHandle;
use super::kernel::FfiCallbackGuard;

/// Synchronous native OS capability callback invoked with a UTF-8 JSON envelope
/// (`{"domain":"...","op":"...","params":{...}}`) and returning a host-allocated NUL-terminated
/// UTF-8 JSON response string (freed via [`IronsideHostStringFreeFn`]), or `NULL` when unhandled.
pub type IronsideOsCapabilityHandlerFn =
    extern "C" fn(*const u8, usize, *mut c_void) -> *mut c_char;

/// Host-provided destructor releasing non-NULL C strings returned by
/// [`IronsideOsCapabilityHandlerFn`].
pub type IronsideHostStringFreeFn = extern "C" fn(*mut c_char);

/// Registers, replaces, or clears (`handler == NULL`) the synchronous native OS capability host
/// callback for all 8 ADR-0035 domains (`0` on success, `-1` on null handle).
///
/// # Safety
/// - `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
/// - When `handler` is non-null, `user_data` must remain valid until cleared (`handler == NULL`),
///   replaced, or destroyed via [`super::ironside_app_destroy`].
/// - Any non-NULL pointer returned by `handler` must be a valid NUL-terminated UTF-8 C string
///   safely releasable via `free_fn` (when `free_fn` is non-null).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_set_os_capability_handler(
    handle: *mut IronsideAppHandle,
    handler: Option<IronsideOsCapabilityHandlerFn>,
    free_fn: Option<IronsideHostStringFreeFn>,
    user_data: *mut c_void,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    match handler {
        Some(cb) => {
            let guard = Arc::new(FfiCallbackGuard::new(user_data, None));
            handle.controller.set_os_capability_callback(move |req| {
                let bytes = req.as_bytes();
                let ptr = if bytes.is_empty() {
                    ptr::null()
                } else {
                    bytes.as_ptr()
                };
                let raw = cb(ptr, bytes.len(), guard.user_data());
                if raw.is_null() {
                    return None;
                }
                // SAFETY: Host guarantees `raw` is a valid NUL-terminated C string until `free_fn`.
                let resp = unsafe { CStr::from_ptr(raw) }
                    .to_string_lossy()
                    .into_owned();
                if let Some(release_str) = free_fn {
                    release_str(raw);
                }
                Some(resp)
            });
        }
        None => {
            handle.controller.clear_os_capability_callback();
        }
    }
    0
}

/// Enables (`active != 0`) or disables (`active == 0`) screen-reader gating for incremental
/// accessibility updates (`0` on success, `-1` on null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_set_screen_reader_active(
    handle: *mut IronsideAppHandle,
    active: i32,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    handle.controller.set_screen_reader_active(active != 0);
    0
}

/// Exports the minimal incremental `A11yTreeUpdateDto` JSON (including `LiveRegion`
/// announcements) when a screen reader is active and changes exist; returns NULL otherwise.
/// Caller MUST free non-NULL strings via `ironside_string_free`.
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_export_a11y_update_json(
    handle: *mut IronsideAppHandle,
) -> *mut c_char {
    if handle.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    let Some(update) = handle.controller.take_a11y_update() else {
        return ptr::null_mut();
    };
    let Ok(json) = serde_json::to_string(&update) else {
        return ptr::null_mut();
    };
    CString::new(json).map_or(ptr::null_mut(), CString::into_raw)
}

/// Dispatches any of the 8 unified ADR-0035 OS capabilities through `AgentKernel` governance
/// (`0` applied, `1` pending approval, `-1` invalid input/null, `-2` denied/error).
///
/// # Safety
/// - `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
/// - When `json_len > 0`, `json_ptr` must point to `json_len` valid readable bytes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_dispatch_os_capability_json(
    handle: *mut IronsideAppHandle,
    json_ptr: *const u8,
    json_len: usize,
) -> i32 {
    if handle.is_null() || (json_len > 0 && json_ptr.is_null()) {
        return -1;
    }
    let bytes = if json_len == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `json_ptr` points to `json_len` readable bytes.
        unsafe { slice::from_raw_parts(json_ptr, json_len) }
    };
    let Ok(req_str) = std::str::from_utf8(bytes) else {
        return -1;
    };
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    handle.controller.dispatch_os_capability_json(req_str)
}

/// Returns and clears the structured UTF-8 JSON result of the most recent OS capability dispatch,
/// or NULL when none is pending. Caller MUST free non-NULL strings via `ironside_string_free`.
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_take_os_capability_result_json(
    handle: *mut IronsideAppHandle,
) -> *mut c_char {
    if handle.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    let Some(json) = handle.controller.take_os_capability_result_json() else {
        return ptr::null_mut();
    };
    CString::new(json).map_or(ptr::null_mut(), CString::into_raw)
}
