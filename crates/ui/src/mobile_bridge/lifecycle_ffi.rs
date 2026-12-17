//! Lifecycle and rendering C-FFI entry points for [`IronsideAppHandle`].

use std::ptr;

use ironside_core::agent::Actor;
use ironside_kernel::{AgentKernel, KernelHandle};
use ironside_widget::semantic_surface::SemanticRenderMetrics;

use crate::app_controller::{AppController, AppLifecycleState};
use crate::todo_app::{
    TodoApp, TodoKernelApp, TodoMetrics, todo_default_kernel_config, todo_view_overrides,
};

use super::IronsideAppHandle;

/// Creates and starts a handle mounting the standalone `TodoApp`. Free with [`ironside_app_destroy`].
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn ironside_app_create_todo() -> *mut IronsideAppHandle {
    let mut controller = AppController::new();
    controller.start(TodoApp::with_sample_items().with_metrics(TodoMetrics::desktop()));
    IronsideAppHandle::from_controller(controller)
}

/// Creates and starts a handle attached to an in-process `AgentKernel<TodoKernelApp>` using
/// mobile touch metrics (`SemanticRenderMetrics::mobile()`). Free with [`ironside_app_destroy`].
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn ironside_app_create_todo_kernel() -> *mut IronsideAppHandle {
    let Ok(kernel) = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        todo_default_kernel_config(),
    ) else {
        return ptr::null_mut();
    };
    let handle = KernelHandle::spawn(kernel);
    let mut controller = AppController::new();
    controller.start_with_kernel(
        handle,
        Actor::human("mobile-user").with_session("mobile"),
        SemanticRenderMetrics::mobile(),
        todo_view_overrides(),
    );
    IronsideAppHandle::from_controller(controller)
}

/// Returns the lifecycle state code
/// (`-1=null, 0=Uninitialized, 1=StartedNoSurface, 2=Active, 3=Paused`).
///
/// # Safety
/// `handle` must be null or a valid pointer created by [`ironside_app_create_todo`],
/// [`ironside_app_create_todo_kernel`], or [`IronsideAppHandle::from_controller`] that has not
/// been destroyed.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_state(handle: *const IronsideAppHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees `handle` is valid for shared reads on the UI thread.
    let handle = unsafe { &*handle };
    match handle.controller.state() {
        AppLifecycleState::Uninitialized => 0,
        AppLifecycleState::StartedNoSurface => 1,
        AppLifecycleState::Active => 2,
        AppLifecycleState::Paused => 3,
    }
}

/// Attaches a headless GPU surface (`0` on success, `-1` on null handle, `-2` on error).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_attach_headless(
    handle: *mut IronsideAppHandle,
    physical_width: u32,
    physical_height: u32,
    scale_factor: f32,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    match handle
        .controller
        .attach_headless_surface(physical_width, physical_height, scale_factor)
    {
        Ok(()) => 0,
        Err(_) => -2,
    }
}

/// Updates physical dimensions and scale factor (`0` on success, `-1` on null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_resize(
    handle: *mut IronsideAppHandle,
    physical_width: u32,
    physical_height: u32,
    scale_factor: f32,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    handle
        .controller
        .resize(physical_width, physical_height, scale_factor);
    0
}

/// Pulls dirty kernel updates into the UI projection (`1` synced changes, `0` clean or non-kernel,
/// `-1` null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_sync_if_dirty(handle: *mut IronsideAppHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.sync_if_dirty())
}

/// Alias for [`ironside_app_sync_if_dirty`] (`1` synced changes, `0` clean, `-1` null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_sync_kernel(handle: *mut IronsideAppHandle) -> i32 {
    unsafe { ironside_app_sync_if_dirty(handle) }
}

/// Syncs dirty kernel updates and renders a frame (`1` rendered, `0` skipped or paused, `-1` null
/// handle, `-2` render error).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_render_frame(handle: *mut IronsideAppHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    match handle.controller.render_frame() {
        Ok(Some(_)) => 1,
        Ok(None) => 0,
        Err(_) => -2,
    }
}

/// Clears focus, releases active `EditLease` entries, drops the GPU surface, and enters `Paused`
/// (`0` on success, `-1` on null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_detach_surface(handle: *mut IronsideAppHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    handle.controller.detach_surface();
    0
}

/// Semantic alias for [`ironside_app_detach_surface`] invoked on host background transitions (`0`
/// on success, `-1` on null handle).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_on_background(handle: *mut IronsideAppHandle) -> i32 {
    unsafe { ironside_app_detach_surface(handle) }
}

/// Recreates the headless surface after backgrounding and force-syncs the latest kernel revision
/// (`0` on success, `-1` on null handle, `-2` on error).
///
/// # Safety
/// `handle` must be null or a valid, exclusively owned UI-thread [`IronsideAppHandle`] pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_resume_headless(
    handle: *mut IronsideAppHandle,
    physical_width: u32,
    physical_height: u32,
    scale_factor: f32,
) -> i32 {
    if handle.is_null() {
        return -1;
    }
    // SAFETY: Caller guarantees exclusive UI-thread access to `handle`.
    let handle = unsafe { &mut *handle };
    match handle
        .controller
        .resume_headless_surface(physical_width, physical_height, scale_factor)
    {
        Ok(()) => 0,
        Err(_) => -2,
    }
}

/// Destroys a handle after silently unsubscribing redraw callbacks, releasing active `EditLease`
/// entries, and invoking any registered `release_fn(user_data)`; null is a safe no-op.
///
/// # Safety
/// `handle` must be null or a pointer created by [`ironside_app_create_todo`],
/// [`ironside_app_create_todo_kernel`], or [`IronsideAppHandle::from_controller`] destroyed at most
/// once on the UI thread.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_destroy(handle: *mut IronsideAppHandle) {
    if !handle.is_null() {
        // SAFETY: Caller transfers exclusive ownership of the Box-allocated handle.
        unsafe {
            drop(Box::from_raw(handle));
        }
    }
}
