//! Mobile host bridges: C-FFI entry points for iOS/C/JNI/N-API callers, plus Android and HarmonyOS
//! touch action mappers.

mod input_ffi;
mod kernel_ffi;
mod lifecycle_ffi;
#[cfg(test)]
mod tests;

use ironside_engine::runtime::Key;
use ironside_kernel::KernelHandle;

use crate::app_controller::{AppController, TouchPhase};

pub use input_ffi::{
    ironside_app_backspace, ironside_app_on_key_special, ironside_app_on_key_utf8,
    ironside_app_on_touch, ironside_app_submit, ironside_app_text_input,
};
pub use kernel_ffi::{
    IronsideRedrawCallback, IronsideUserDataRelease, ironside_app_decide_approval,
    ironside_app_pending_approval_count, ironside_app_pending_approvals_json,
    ironside_app_revision, ironside_app_set_redraw_callback, ironside_string_free,
};
pub use lifecycle_ffi::{
    ironside_app_attach_headless, ironside_app_create_todo, ironside_app_create_todo_kernel,
    ironside_app_destroy, ironside_app_detach_surface, ironside_app_on_background,
    ironside_app_render_frame, ironside_app_resize, ironside_app_resume_headless,
    ironside_app_state, ironside_app_sync_if_dirty, ironside_app_sync_kernel,
};

/// Opaque UI-thread-affine handle exposed to iOS/Swift, Android JNI, HarmonyOS N-API, and C hosts.
pub struct IronsideAppHandle {
    controller: AppController,
}

impl IronsideAppHandle {
    /// Wraps a preconfigured [`AppController`] into a heap-allocated FFI handle.
    ///
    /// The returned pointer must eventually be released via [`ironside_app_destroy`].
    pub fn from_controller(controller: AppController) -> *mut Self {
        Box::into_raw(Box::new(Self { controller }))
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
