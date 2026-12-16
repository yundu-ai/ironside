//! Touch and soft-keyboard/IME C-FFI entry points for [`IronsideAppHandle`].

use std::slice;

use ironside_engine::runtime::Modifiers as KeyModifiers;

use super::{IronsideAppHandle, decode_special_key, decode_touch_phase};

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
    if handle.is_null() {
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
