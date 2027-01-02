//! Mobile host bridges: C-FFI entry points for iOS/C/JNI/N-API callers, plus Android and HarmonyOS
//! touch action mappers.

pub mod abi_schema;
mod ime;
mod input;
mod kernel;
mod lifecycle;
mod native_controls;
mod os_a11y;
#[cfg(feature = "preview-client")]
pub mod preview_client;
#[cfg(test)]
mod tests;

use std::cell::RefCell;

use ironside_core::native_control::{InputSequenceGuard, NativeControlGuard};
use ironside_engine::runtime::Key;
use ironside_kernel::KernelHandle;

use crate::app_controller::{AppController, TouchPhase};

pub use ime::{ironside_app_ime_caret_rect, ironside_app_ime_text_context_json};
pub use native_controls::{
    ironside_app_dispatch_native_control_event_json, ironside_app_export_native_controls_json,
    ironside_app_on_memory_warning, ironside_app_preferred_status_bar_style,
    ironside_app_set_dynamic_type_scale, ironside_app_set_reduce_motion,
};
pub use os_a11y::{
    IronsideHostStringFreeFn, IronsideOsCapabilityHandlerFn,
    ironside_app_dispatch_os_capability_json, ironside_app_export_a11y_update_json,
    ironside_app_set_os_capability_handler, ironside_app_set_screen_reader_active,
    ironside_app_take_os_capability_result_json,
};

pub use input::{
    IronsideHapticCallback, ironside_app_advance_time, ironside_app_backspace,
    ironside_app_next_deadline_ms, ironside_app_on_ime_preedit, ironside_app_on_key_special,
    ironside_app_on_key_utf8, ironside_app_on_multi_touch, ironside_app_on_touch,
    ironside_app_on_touch_at, ironside_app_orientation, ironside_app_overscroll_y,
    ironside_app_set_haptic_callback, ironside_app_set_safe_area_insets,
    ironside_app_set_soft_keyboard_height, ironside_app_set_system_color_scheme,
    ironside_app_soft_keyboard_visible, ironside_app_submit, ironside_app_text_input,
    ironside_app_trigger_haptic,
};
pub use kernel::{
    IronsideRedrawCallback, IronsideUserDataRelease, ironside_app_debug_snapshot_json,
    ironside_app_decide_approval, ironside_app_dispatch_a11y_action_json,
    ironside_app_export_a11y_snapshot_json, ironside_app_pending_approval_count,
    ironside_app_pending_approvals_json, ironside_app_revision, ironside_app_set_redraw_callback,
    ironside_string_free,
};
pub use lifecycle::{
    ironside_app_attach_headless, ironside_app_attach_native_surface,
    ironside_app_create_default_registered, ironside_app_create_registered,
    ironside_app_create_todo, ironside_app_create_todo_kernel, ironside_app_destroy,
    ironside_app_detach_surface, ironside_app_on_background, ironside_app_render_frame,
    ironside_app_resize, ironside_app_resume_headless, ironside_app_resume_native_surface,
    ironside_app_state, ironside_app_sync_if_dirty, ironside_app_sync_kernel,
    ironside_register_font_bytes, register_default_mobile_app_factory, register_mobile_app_factory,
};

/// Opaque UI-thread-affine handle exposed to iOS/Swift, Android JNI, HarmonyOS N-API, and C hosts.
pub struct IronsideAppHandle {
    controller: AppController,
    control_guard: RefCell<NativeControlGuard>,
    ime_guard: RefCell<InputSequenceGuard>,
}

impl IronsideAppHandle {
    /// Wraps a preconfigured [`AppController`] into a heap-allocated FFI handle.
    ///
    /// The returned pointer must eventually be released via [`ironside_app_destroy`].
    pub fn from_controller(controller: AppController) -> *mut Self {
        Box::into_raw(Box::new(Self {
            controller,
            control_guard: RefCell::new(NativeControlGuard::new()),
            ime_guard: RefCell::new(InputSequenceGuard::new()),
        }))
    }

    /// Returns a clone of the attached [`KernelHandle`], if this handle runs in Agent Kernel mode.
    pub fn kernel_handle(&self) -> Option<KernelHandle> {
        self.controller.kernel_handle().cloned()
    }

    pub fn controller(&self) -> &AppController {
        &self.controller
    }

    pub fn controller_mut(&mut self) -> &mut AppController {
        &mut self.controller
    }
}

/// Decodes a generic touch phase code (`0=Down, 1=Move, 2=Up, 3=Cancel`) into [`TouchPhase`].
pub fn decode_touch_phase(code: i32) -> Option<TouchPhase> {
    match code {
        0 => Some(TouchPhase::Down),
        1 => Some(TouchPhase::Move),
        2 => Some(TouchPhase::Up),
        3 => Some(TouchPhase::Cancel),
        _ => None,
    }
}

/// Maps an Android `MotionEvent` masked action
/// (`ACTION_DOWN=0, ACTION_UP=1, ACTION_MOVE=2, ACTION_CANCEL=3`) to [`TouchPhase`].
#[cfg(not(any(target_os = "ios", target_env = "ohos")))]
pub fn map_android_motion_action(action: i32) -> Option<TouchPhase> {
    match action & 0xff {
        0 => Some(TouchPhase::Down),
        1 => Some(TouchPhase::Up),
        2 => Some(TouchPhase::Move),
        3 => Some(TouchPhase::Cancel),
        _ => None,
    }
}

/// Maps a HarmonyOS ArkUI `TouchType` (`Down=0, Up=1, Move=2, Cancel=3`) to [`TouchPhase`].
#[cfg(not(any(target_os = "ios", target_os = "android")))]
pub fn map_harmony_touch_type(touch_type: i32) -> Option<TouchPhase> {
    match touch_type {
        0 => Some(TouchPhase::Down),
        1 => Some(TouchPhase::Up),
        2 => Some(TouchPhase::Move),
        3 => Some(TouchPhase::Cancel),
        _ => None,
    }
}

/// Decodes a special key code (`1=Enter, 2=Backspace, 3=Tab, 4=Escape`) into [`Key`].
pub fn decode_special_key(code: i32) -> Option<Key> {
    match code {
        1 => Some(Key::Enter),
        2 => Some(Key::Backspace),
        3 => Some(Key::Tab),
        4 => Some(Key::Escape),
        _ => None,
    }
}
