//! Layer B declarative control-plane C-FFI entry points for Native Control Binding and
//! iOS/mobile System Capabilities (ADR-0030, ADR-0041, ADR-0050, ADR-0054).

use std::ffi::{CString, c_char};
use std::ptr;
use std::slice;

use ironside_core::agent::Actor;
use ironside_core::native_control::{
    NativeControlEvent, NativeControlEventEnvelope, UnmountedControl,
};
use ironside_core::semantic::SemanticKey;
use ironside_core::types::WidgetId;

use super::IronsideAppHandle;
use super::ime::edit::try_dispatch_ime_control_event;

const MOBILE_NATIVE_LEASE_TTL_TICKS: u64 = 60;

fn lookup_semantic_key(handle: &IronsideAppHandle, wid: WidgetId) -> Option<String> {
    handle
        .controller
        .app()
        .and_then(|app| app.runtime().widget_tree())
        .and_then(|tree| tree.get(wid))
        .and_then(|widget| widget.semantics())
        .map(|sem| sem.key.as_str().to_string())
}

fn release_leases_for_unmounted(handle: &IronsideAppHandle, unmounted: &[UnmountedControl]) {
    if unmounted.is_empty() {
        return;
    }
    let Some(kernel) = handle.controller.kernel_handle() else {
        return;
    };
    let active_leases = kernel.snapshot().wait().active_leases;
    if active_leases.is_empty() {
        return;
    }
    for ctrl in unmounted {
        let Some(ref key_str) = ctrl.semantic_key else {
            continue;
        };
        for lease in &active_leases {
            if lease.target.as_str() == key_str.as_str() {
                let _ = kernel
                    .release_edit_lease(lease.target.clone(), lease.holder.clone())
                    .wait();
            }
        }
    }
}

fn sync_native_control_lease(handle: &IronsideAppHandle, event: &NativeControlEvent) {
    let Some(kernel) = handle.controller.kernel_handle() else {
        return;
    };
    let actor = Actor::human("mobile-user").with_session("mobile");
    match event {
        NativeControlEvent::Focused { widget_id } => {
            if let Some(key_str) = lookup_semantic_key(handle, *widget_id)
                && let Ok(key) = SemanticKey::new(key_str)
            {
                let _ = kernel
                    .acquire_edit_lease(key, actor, MOBILE_NATIVE_LEASE_TTL_TICKS)
                    .wait();
            }
        }
        NativeControlEvent::Blurred { widget_id } => {
            if let Some(key_str) = lookup_semantic_key(handle, *widget_id) {
                let active_leases = kernel.snapshot().wait().active_leases;
                for lease in active_leases {
                    if lease.target.as_str() == key_str.as_str() {
                        let _ = kernel.release_edit_lease(lease.target, lease.holder).wait();
                    }
                }
            }
        }
        _ => {}
    }
}

/// Invalidates all active native-control and IME mount instances on background transition and
/// deterministically releases any active `EditLease` entries owned by unmounted controls.
pub(super) fn invalidate_guards_on_background(handle: &IronsideAppHandle) {
    let unmounted = handle.control_guard.borrow_mut().invalidate_all();
    release_leases_for_unmounted(handle, &unmounted);
    handle.ime_guard.borrow_mut().invalidate_session();
}

/// Exports all live `.native()` control descriptors as a heap-allocated NUL-terminated UTF-8
/// JSON array, or NULL on error. Caller MUST free via `ironside_string_free`.
///
/// Populates authoritative monotonic `mount_instance_id`, `sync_revision`, and acknowledged
/// `event_sequence` on every snapshot, and releases `EditLease` entries for unmounted controls.
///
/// # Safety
/// `handle` must be null or a valid, UI-thread-affine [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_export_native_controls_json(
    handle: *const IronsideAppHandle,
) -> *mut c_char {
    if handle.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees valid read access on the UI thread.
    let handle = unsafe { &*handle };
    let mut snapshots = handle.controller.collect_native_controls();
    let unmounted = handle
        .control_guard
        .borrow_mut()
        .reconcile_snapshots(&mut snapshots, |wid| lookup_semantic_key(handle, wid));
    release_leases_for_unmounted(handle, &unmounted);

    let Ok(json) = serde_json::to_string(&snapshots) else {
        return ptr::null_mut();
    };
    match CString::new(json) {
        Ok(cstr) => cstr.into_raw(),
        Err(_) => ptr::null_mut(),
    }
}

/// Dispatches an inbound `NativeControlEvent` (or guarded `ime_*` editing command) JSON string
/// emitted by a platform host (`1` handled, `0` ignored/rejected by sequence guard, `-1` invalid
/// argument or non-UTF-8).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
/// When `json_len > 0`, `json_ptr` must be valid for reads of `json_len` bytes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_dispatch_native_control_event_json(
    handle: *mut IronsideAppHandle,
    json_ptr: *const u8,
    json_len: usize,
) -> i32 {
    if handle.is_null() || (json_ptr.is_null() && json_len > 0) {
        return -1;
    }
    let bytes = if json_len == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `json_ptr` is readable for `json_len` bytes.
        unsafe { slice::from_raw_parts(json_ptr, json_len) }
    };
    let Ok(json) = std::str::from_utf8(bytes) else {
        return -1;
    };
    // SAFETY: Caller guarantees exclusive UI-thread access.
    let handle = unsafe { &mut *handle };

    if let Some(rc) = try_dispatch_ime_control_event(handle, json) {
        return rc;
    }

    let Ok(envelope) = serde_json::from_str::<NativeControlEventEnvelope>(json) else {
        return 0;
    };
    if !handle
        .control_guard
        .borrow_mut()
        .validate_inbound(&envelope)
        .is_accepted()
    {
        return 0;
    }

    sync_native_control_lease(handle, &envelope.event);
    i32::from(handle.controller.dispatch_native_control_event_json(json))
}

/// Updates OS Dynamic Type text scale multiplier (`1` changed, `0` unchanged, `-1` invalid).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_set_dynamic_type_scale(
    handle: *mut IronsideAppHandle,
    scale: f32,
) -> i32 {
    if handle.is_null() || !scale.is_finite() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.set_dynamic_type_scale(scale))
}

/// Updates OS Reduce Motion accessibility preference (`1` changed, `0` unchanged, `-1` null).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_set_reduce_motion(
    handle: *mut IronsideAppHandle,
    enabled: i32,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.set_reduce_motion(enabled != 0))
}

/// Notifies the engine of an OS low-memory warning (`1` handled, `0` noop, `-1` null).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_on_memory_warning(handle: *mut IronsideAppHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.on_memory_warning())
}

/// Returns the engine's preferred status-bar style (`1 = DarkContent`, `2 = LightContent`,
/// `-1` on null handle).
///
/// # Safety
/// `handle` must be null or a valid, UI-thread-affine [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_preferred_status_bar_style(
    handle: *const IronsideAppHandle,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees valid read access on the UI thread.
    let handle = unsafe { &*handle };
    handle.controller.preferred_status_bar_style()
}
