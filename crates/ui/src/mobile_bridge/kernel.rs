//! Kernel redraw callback, revision query, and approval C-FFI entry points.

use std::ffi::{CString, c_char, c_void};
use std::ptr;
use std::slice;
use std::sync::Arc;

use ironside_core::agent::{ApprovalDecision, ApprovalId};

use super::IronsideAppHandle;

/// Non-blocking redraw wakeup callback invoked from the `ironside-agent-kernel` worker thread.
///
/// Host implementations MUST asynchronously dispatch work onto the platform UI thread (e.g.
/// `DispatchQueue.main.async`, `Handler.post`, or `napi_call_threadsafe_function` non-blocking)
/// and MUST NEVER synchronously block on the UI thread or re-enter any `ironside_app_*` FFI.
pub type IronsideRedrawCallback = extern "C" fn(*mut c_void);

/// Optional destructor called exactly once for `user_data` after the underlying
/// `KernelSubscription` has been dropped and all in-flight redraw callbacks have returned.
pub type IronsideUserDataRelease = extern "C" fn(*mut c_void);

pub(super) struct FfiCallbackGuard {
    user_data: *mut c_void,
    release_fn: Option<IronsideUserDataRelease>,
}

impl FfiCallbackGuard {
    pub(super) fn new(user_data: *mut c_void, release_fn: Option<IronsideUserDataRelease>) -> Self {
        Self {
            user_data,
            release_fn,
        }
    }

    pub(super) fn user_data(&self) -> *mut c_void {
        self.user_data
    }
}

// SAFETY: The FFI registrant guarantees `user_data` is safe to pass across threads to `callback`
// on the kernel worker thread and to destroy via `release_fn` once unsubscribed.
#[allow(unsafe_code)]
unsafe impl Send for FfiCallbackGuard {}
#[allow(unsafe_code)]
unsafe impl Sync for FfiCallbackGuard {}

impl Drop for FfiCallbackGuard {
    fn drop(&mut self) {
        if let Some(release) = self.release_fn.take() {
            release(self.user_data);
        }
    }
}

/// Registers, replaces, or clears (`callback == NULL`) the background redraw callback (`0` on
/// success, `-1` on null handle).
///
/// On `-1`, ownership of `user_data` is NOT taken and `release_fn` is NOT invoked.
/// On `0` with a non-null `callback`, the previous `KernelSubscription` is dropped first so all
/// in-flight calls return before the previous `release_fn` runs; when this callback is later
/// replaced, cleared, or the handle is destroyed, `release_fn(user_data)` runs exactly once.
///
/// # Safety
/// - `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
/// - `callback` must be non-blocking and must not synchronously wait on the UI thread or call any
///   `ironside_app_*` FFI inside the callback body.
/// - `user_data` must remain valid until `release_fn(user_data)` is invoked (or until the callback
///   is cleared / the handle is destroyed when `release_fn` is null).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_set_redraw_callback(
    handle: *mut IronsideAppHandle,
    callback: Option<IronsideRedrawCallback>,
    user_data: *mut c_void,
    release_fn: Option<IronsideUserDataRelease>,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    match callback {
        Some(cb) => {
            let guard = Arc::new(FfiCallbackGuard {
                user_data,
                release_fn,
            });
            handle.controller.set_redraw_callback(move || {
                cb(guard.user_data);
            });
        }
        None => {
            handle.controller.clear_redraw_callback();
        }
    }
    0
}

/// Returns the currently synced kernel revision (`>= 0`), or `-1` on null handle or standalone
/// `Component` mode.
///
/// # Safety
/// `handle` must be null or a valid UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_revision(handle: *const IronsideAppHandle) -> i64 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees `handle` is valid for shared reads on the UI thread.
    let handle = unsafe { &*handle };
    handle
        .controller
        .revision()
        .map(|rev| i64::try_from(rev.value()).unwrap_or(i64::MAX))
        .unwrap_or(-1)
}

/// Returns the number of pending approvals in the currently synced snapshot, or `-1` on null
/// handle.
///
/// # Safety
/// `handle` must be null or a valid UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_pending_approval_count(
    handle: *const IronsideAppHandle,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees `handle` is valid for shared reads on the UI thread.
    let handle = unsafe { &*handle };
    i32::try_from(handle.controller.pending_approvals().len()).unwrap_or(i32::MAX)
}

/// Serializes the currently synced pending approvals as a NUL-terminated UTF-8 JSON array, or
/// returns `NULL` on null handle or serialization failure.
///
/// The caller owns the returned string and MUST release it via [`ironside_string_free`].
///
/// # Safety
/// `handle` must be null or a valid UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_pending_approvals_json(
    handle: *const IronsideAppHandle,
) -> *mut c_char {
    if handle.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees `handle` is valid for shared reads on the UI thread.
    let handle = unsafe { &*handle };
    let approvals = handle.controller.pending_approvals();
    let Ok(json) = serde_json::to_string(&approvals) else {
        return ptr::null_mut();
    };
    let Ok(cstr) = CString::new(json) else {
        return ptr::null_mut();
    };
    cstr.into_raw()
}

/// Frees a NUL-terminated UTF-8 string previously returned by Ironside C-FFI (e.g.
/// [`ironside_app_pending_approvals_json`]); null is a safe no-op.
///
/// # Safety
/// `ptr` must be null or a pointer returned by an Ironside string-allocating FFI that has not yet
/// been freed.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        // SAFETY: `ptr` was created via `CString::into_raw` and is freed at most once.
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}

/// Submits an approval decision (`approve != 0` approves, `approve == 0` rejects) as the attached
/// mobile human actor.
///
/// Returns `0` on success, `-1` on null handle / invalid UTF-8 reason / standalone non-kernel
/// handle, or `-2` when the kernel rejects the decision (e.g. unknown or non-pending approval id).
///
/// # Safety
/// - `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
/// - When `reason_len > 0`, `reason_utf8` must be valid for reads of `reason_len` bytes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_decide_approval(
    handle: *mut IronsideAppHandle,
    approval_id: u64,
    approve: i32,
    reason_utf8: *const u8,
    reason_len: usize,
) -> i32 {
    if handle.is_null() || (reason_utf8.is_null() && reason_len > 0) {
        return -1;
    }
    let reason_bytes = if reason_len == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `reason_utf8` is valid for `reason_len` readable bytes.
        unsafe { slice::from_raw_parts(reason_utf8, reason_len) }
    };
    let Ok(reason) = std::str::from_utf8(reason_bytes) else {
        return -1;
    };
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    if handle.controller.kernel_handle().is_none() {
        return -1;
    }
    let decision = if approve != 0 {
        ApprovalDecision::Approve {
            reason: (!reason.is_empty()).then(|| reason.to_string()),
        }
    } else {
        ApprovalDecision::Reject {
            reason: if reason.is_empty() {
                "rejected on mobile".to_string()
            } else {
                reason.to_string()
            },
        }
    };
    match handle
        .controller
        .decide_approval(ApprovalId::new(approval_id), decision)
    {
        Ok(_) => 0,
        Err(_) => -2,
    }
}

/// Exports the current accessibility tree snapshot as a NUL-terminated UTF-8 JSON object
/// (`A11ySnapshotDto`), or returns `NULL` on error. Caller MUST free via [`ironside_string_free`].
///
/// # Safety
/// `handle` must be null or a valid UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_export_a11y_snapshot_json(
    handle: *const IronsideAppHandle,
) -> *mut c_char {
    if handle.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees shared UI-thread read access to `handle`.
    let handle = unsafe { &*handle };
    let Some(snap) = handle.controller.export_a11y_snapshot() else {
        return ptr::null_mut();
    };
    let Ok(json) = serde_json::to_string(&snap) else {
        return ptr::null_mut();
    };
    let Ok(cstr) = CString::new(json) else {
        return ptr::null_mut();
    };
    cstr.into_raw()
}

/// Dispatches an accessibility action encoded as a UTF-8 JSON [`ironside_core::a11y::A11yActionRequestDto`]
/// (`0` ok, `-1` invalid arg/JSON, `-2` dispatch error).
///
/// # Safety
/// `handle` must be null or a valid UI-thread [`IronsideAppHandle`] pointer; `json_ptr` must be
/// valid for `json_len` readable bytes when `json_len > 0`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_dispatch_a11y_action_json(
    handle: *mut IronsideAppHandle,
    json_ptr: *const u8,
    json_len: usize,
) -> i32 {
    if handle.is_null() || json_ptr.is_null() || json_len == 0 {
        return -1;
    }
    // SAFETY: Caller guarantees `json_ptr` is readable for `json_len` bytes.
    let bytes = unsafe { slice::from_raw_parts(json_ptr, json_len) };
    let Ok(req) = serde_json::from_slice::<ironside_core::a11y::A11yActionRequestDto>(bytes) else {
        return -1;
    };
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    match handle.controller.dispatch_a11y_action(req) {
        Ok(_) => 0,
        Err(_) => -2,
    }
}

/// Exports a headless UI debug snapshot (`UiDebugSnapshot` + `TreeDoctor` findings when compiled
/// with `--features debug`, or compact viewport/widget/focus JSON otherwise) as a NUL-terminated
/// UTF-8 JSON string, or `NULL` on null/uninitialized handle. Caller MUST free via
/// [`ironside_string_free`].
///
/// # Safety
/// `handle` must be null or a valid UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_debug_snapshot_json(
    handle: *const IronsideAppHandle,
) -> *mut c_char {
    if handle.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees shared UI-thread read access to `handle`.
    let handle = unsafe { &*handle };
    let Some(app) = handle.controller.app() else {
        return ptr::null_mut();
    };
    let json = app.debug_snapshot_json();
    let Ok(cstr) = CString::new(json) else {
        return ptr::null_mut();
    };
    cstr.into_raw()
}
