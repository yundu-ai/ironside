//! Touch and soft-keyboard/IME C-FFI entry points for [`IronsideAppHandle`].

use std::ffi::c_void;
use std::slice;
use std::sync::Arc;
use std::time::Duration;

use ironside_engine::runtime::Modifiers as KeyModifiers;

use crate::app_controller::HapticFeedbackKind;

use super::kernel::{FfiCallbackGuard, IronsideUserDataRelease};
use super::{IronsideAppHandle, decode_special_key, decode_touch_phase};

/// Platform haptic feedback callback invoked with a [`HapticFeedbackKind`] code (`0..=6`) and the
/// registrant's `user_data`.
pub type IronsideHapticCallback = extern "C" fn(i32, *mut c_void);

/// Injects a single-touch event (`1` state changed, `0` unchanged, `-1` invalid argument or null
/// handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_on_touch(
    handle: *mut IronsideAppHandle,
    phase_code: i32,
    physical_x: f32,
    physical_y: f32,
) -> i32 {
    if handle.is_null() || !physical_x.is_finite() || !physical_y.is_finite() {
        return -1;
    }
    let Some(phase) = decode_touch_phase(phase_code) else {
        return -1;
    };
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.on_touch(phase, physical_x, physical_y))
}

/// Injects committed UTF-8 text input (`1` state changed, `0` unchanged, `-1` invalid argument or
/// non-UTF-8).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
/// When `utf8_len > 0`, `utf8_ptr` must be valid for reads of `utf8_len` bytes for the duration of
/// this call.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_on_key_utf8(
    handle: *mut IronsideAppHandle,
    utf8_ptr: *const u8,
    utf8_len: usize,
) -> i32 {
    if handle.is_null() || (utf8_ptr.is_null() && utf8_len > 0) {
        return -1;
    }
    let bytes = if utf8_len == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `utf8_ptr` is valid for `utf8_len` readable bytes.
        unsafe { slice::from_raw_parts(utf8_ptr, utf8_len) }
    };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return -1;
    };
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.on_text_input(text))
}

/// Alias for [`ironside_app_on_key_utf8`] for soft-keyboard/IME text commitment (`1` changed, `0`
/// unchanged, `-1` invalid argument or non-UTF-8).
///
/// # Safety
/// Same requirements as [`ironside_app_on_key_utf8`].
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_text_input(
    handle: *mut IronsideAppHandle,
    utf8_ptr: *const u8,
    utf8_len: usize,
) -> i32 {
    unsafe { ironside_app_on_key_utf8(handle, utf8_ptr, utf8_len) }
}

/// Injects a special key (`1=Enter, 2=Backspace, 3=Tab, 4=Escape`; returns `1` changed, `0`
/// unchanged, `-1` invalid argument or null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_on_key_special(
    handle: *mut IronsideAppHandle,
    key_code: i32,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let Some(key) = decode_special_key(key_code) else {
        return -1;
    };
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.on_key(key, KeyModifiers::default()))
}

/// Dispatches a soft-keyboard Backspace key (`1` changed, `0` unchanged, `-1` null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_backspace(handle: *mut IronsideAppHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.handle_backspace())
}

/// Dispatches IME composition (preedit) UTF-8 text from iOS/Android/HarmonyOS input methods
/// (`1` changed, `0` unchanged, `-1` invalid argument or non-UTF-8).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
/// When `utf8_len > 0`, `utf8_ptr` must be valid for reads of `utf8_len` bytes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_on_ime_preedit(
    handle: *mut IronsideAppHandle,
    utf8_ptr: *const u8,
    utf8_len: usize,
    cursor_start: i32,
    cursor_end: i32,
) -> i32 {
    if handle.is_null() || (utf8_ptr.is_null() && utf8_len > 0) {
        return -1;
    }
    let bytes = if utf8_len == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `utf8_ptr` is valid for `utf8_len` readable bytes.
        unsafe { slice::from_raw_parts(utf8_ptr, utf8_len) }
    };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return -1;
    };
    let cursor = if cursor_start >= 0 && cursor_end >= cursor_start {
        Some((cursor_start as usize, cursor_end as usize))
    } else {
        None
    };
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.on_ime_preedit(text, cursor))
}

/// Updates safe-area insets in logical pixels (`0` ok, `-1` null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_set_safe_area_insets(
    handle: *mut IronsideAppHandle,
    top: f32,
    right: f32,
    bottom: f32,
    left: f32,
) -> i32 {
    if handle.is_null()
        || !top.is_finite()
        || !right.is_finite()
        || !bottom.is_finite()
        || !left.is_finite()
    {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    handle
        .controller
        .set_safe_area_insets(crate::app_controller::SafeAreaInsets::new(
            top, right, bottom, left,
        ));
    0
}

/// Updates soft-keyboard height in logical pixels and returns the avoidance offset (`-1.0` on null
/// handle or non-finite height).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_set_soft_keyboard_height(
    handle: *mut IronsideAppHandle,
    logical_height: f32,
) -> f32 {
    if handle.is_null() || !logical_height.is_finite() {
        return -1.0;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    handle.controller.set_soft_keyboard_height(logical_height)
}

/// Returns whether the soft keyboard should currently be visible (`1` yes, `0` no, `-1` null).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_soft_keyboard_visible(
    handle: *const IronsideAppHandle,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees valid read access to `handle`.
    let handle = unsafe { &*handle };
    i32::from(handle.controller.soft_keyboard_visible())
}

/// Dispatches a soft-keyboard Enter/Submit key (`1` changed, `0` unchanged, `-1` null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_submit(handle: *mut IronsideAppHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.handle_submit())
}

/// Injects a timestamped single-touch event supporting drag-scroll and inertia (`1` changed,
/// `0` unchanged, `-1` invalid args).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_on_touch_at(
    handle: *mut IronsideAppHandle,
    phase_code: i32,
    physical_x: f32,
    physical_y: f32,
    timestamp_ms: u64,
) -> i32 {
    if handle.is_null() || !physical_x.is_finite() || !physical_y.is_finite() {
        return -1;
    }
    let Some(phase) = decode_touch_phase(phase_code) else {
        return -1;
    };
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.on_touch_at(
        phase,
        physical_x,
        physical_y,
        Duration::from_millis(timestamp_ms),
    ))
}

/// Injects a multi-touch pointer event (`pointer_id`, `phase_code`, physical coordinates, timestamp
/// in milliseconds) driving pinch/rotate/pan/swipe gesture recognition (`1` changed, `0` unchanged,
/// `-1` invalid args).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_on_multi_touch(
    handle: *mut IronsideAppHandle,
    pointer_id: u64,
    phase_code: i32,
    physical_x: f32,
    physical_y: f32,
    timestamp_ms: u64,
) -> i32 {
    if handle.is_null() || !physical_x.is_finite() || !physical_y.is_finite() {
        return -1;
    }
    let Some(phase) = decode_touch_phase(phase_code) else {
        return -1;
    };
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.on_multi_touch(
        pointer_id,
        phase,
        physical_x,
        physical_y,
        Duration::from_millis(timestamp_ms),
    ))
}

/// Advances the Sans-I/O runtime clock, gesture timers, and inertial scrolling (`1` changed,
/// `0` unchanged, `-1` null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_advance_time(
    handle: *mut IronsideAppHandle,
    now_ms: u64,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(
        handle
            .controller
            .advance_time(Duration::from_millis(now_ms)),
    )
}

/// Returns the next wakeup deadline in milliseconds since clock epoch, or `-1` when idle or null.
///
/// # Safety
/// `handle` must be null or a valid UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_next_deadline_ms(handle: *const IronsideAppHandle) -> i64 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees shared UI-thread read access to `handle`.
    let handle = unsafe { &*handle };
    handle
        .controller
        .next_deadline()
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(-1)
}

/// Syncs mobile OS dark/light mode (`is_dark != 0` = Dark, `0` = Light; returns `1` changed,
/// `0` unchanged, `-1` null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_set_system_color_scheme(
    handle: *mut IronsideAppHandle,
    is_dark: i32,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.set_system_color_scheme(is_dark != 0))
}

/// Returns the current screen orientation (`0=Portrait, 1=Landscape, -1=null handle`).
///
/// # Safety
/// `handle` must be null or a valid UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_orientation(handle: *const IronsideAppHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees shared UI-thread read access to `handle`.
    let handle = unsafe { &*handle };
    handle.controller.orientation().to_code()
}

/// Returns the current vertical elastic overscroll offset in logical pixels (`0.0` on null handle).
///
/// # Safety
/// `handle` must be null or a valid UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_overscroll_y(handle: *const IronsideAppHandle) -> f32 {
    if handle.is_null() {
        return 0.0;
    }
    // SAFETY: Caller guarantees shared UI-thread read access to `handle`.
    let handle = unsafe { &*handle };
    handle.controller.overscroll_offset().1
}

/// Triggers platform haptic feedback (`kind_code`: `0=Light, 1=Medium, 2=Heavy, 3=Selection,
/// 4=Success, 5=Warning, 6=Error`). Returns `1` if dispatched to a registered callback, `0` when
/// no callback is registered, or `-1` on null handle / unknown `kind_code`.
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_trigger_haptic(
    handle: *mut IronsideAppHandle,
    kind_code: i32,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let Some(kind) = HapticFeedbackKind::from_code(kind_code) else {
        return -1;
    };
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.trigger_haptic(kind))
}

/// Registers, replaces, or clears (`callback == NULL`) the platform haptic callback (`0` on
/// success, `-1` on null handle).
///
/// On `-1`, ownership of `user_data` is NOT taken and `release_fn` is NOT invoked.
/// On `0` with a non-null `callback`, any previously registered callback is dropped first (running
/// its `release_fn` exactly once), and the newly registered `release_fn(user_data)` runs exactly
/// once when later replaced, cleared, or when the handle is destroyed.
///
/// # Safety
/// - `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
/// - `user_data` must remain valid until `release_fn(user_data)` runs (or until cleared/destroyed).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_set_haptic_callback(
    handle: *mut IronsideAppHandle,
    callback: Option<IronsideHapticCallback>,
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
            let guard = Arc::new(FfiCallbackGuard::new(user_data, release_fn));
            handle.controller.set_haptic_callback(move |kind| {
                cb(kind.to_code(), guard.user_data());
            });
        }
        None => {
            handle.controller.clear_haptic_callback();
        }
    }
    0
}
