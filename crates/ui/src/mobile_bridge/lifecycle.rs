//! Lifecycle and rendering C-FFI entry points for [`IronsideAppHandle`].

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr;
use std::sync::{Arc, OnceLock, RwLock};

#[cfg(feature = "todo-app")]
use ironside_core::agent::Actor;
#[cfg(not(all(feature = "flagship", feature = "todo-app")))]
use ironside_core::component::VoidComponent;
#[cfg(feature = "todo-app")]
use ironside_kernel::{AgentKernel, KernelHandle};
#[cfg(feature = "todo-app")]
use ironside_widget::semantic_surface::SemanticRenderMetrics;

use crate::app_controller::{AppController, AppLifecycleState};
#[cfg(feature = "flagship")]
use crate::flagship::DaypulseApp;
#[cfg(feature = "todo-app")]
use crate::todo_app::{
    TodoApp, TodoKernelApp, TodoMetrics, todo_default_kernel_config, todo_view_overrides,
};

use super::IronsideAppHandle;

type MobileAppFactory = Arc<dyn Fn() -> AppController + Send + Sync>;

fn mobile_app_factories() -> &'static RwLock<HashMap<String, MobileAppFactory>> {
    static FACTORIES: OnceLock<RwLock<HashMap<String, MobileAppFactory>>> = OnceLock::new();
    FACTORIES.get_or_init(|| RwLock::new(HashMap::new()))
}

fn default_mobile_app_factory() -> &'static RwLock<Option<MobileAppFactory>> {
    static DEFAULT_FACTORY: OnceLock<RwLock<Option<MobileAppFactory>>> = OnceLock::new();
    DEFAULT_FACTORY.get_or_init(|| RwLock::new(None))
}

/// Registers the default unnamed business application factory callable from native
/// mobile/HarmonyOS shells via [`ironside_app_create_default_registered`].
pub fn register_default_mobile_app_factory(
    factory: impl Fn() -> AppController + Send + Sync + 'static,
) {
    if let Ok(mut guard) = default_mobile_app_factory().write() {
        *guard = Some(Arc::new(factory));
    }
}

/// Registers a named business application factory callable from native mobile/HarmonyOS shells
/// via [`ironside_app_create_registered`].
pub fn register_mobile_app_factory(
    name: impl Into<String>,
    factory: impl Fn() -> AppController + Send + Sync + 'static,
) {
    if let Ok(mut guard) = mobile_app_factories().write() {
        guard.insert(name.into(), Arc::new(factory));
    }
}

/// Creates a handle by invoking the default unnamed factory previously registered with
/// [`register_default_mobile_app_factory`]. Returns `NULL` if no default factory is registered.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn ironside_app_create_default_registered() -> *mut IronsideAppHandle {
    let factory = default_mobile_app_factory()
        .read()
        .ok()
        .and_then(|guard| guard.clone());
    match factory {
        Some(f) => IronsideAppHandle::from_controller(f()),
        None => ptr::null_mut(),
    }
}

/// Creates a handle by invoking a factory previously registered with
/// [`register_mobile_app_factory`]. Returns `NULL` if `name_utf8` is invalid or unregistered.
///
/// # Safety
/// `name_utf8` must be valid for reads of `name_len` bytes when `name_len > 0`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_create_registered(
    name_utf8: *const u8,
    name_len: usize,
) -> *mut IronsideAppHandle {
    if name_utf8.is_null() || name_len == 0 {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees `name_utf8` points to `name_len` readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(name_utf8, name_len) };
    let Ok(name) = std::str::from_utf8(bytes) else {
        return ptr::null_mut();
    };
    let factory = mobile_app_factories()
        .read()
        .ok()
        .and_then(|guard| guard.get(name).cloned());
    match factory {
        Some(f) => IronsideAppHandle::from_controller(f()),
        #[cfg(feature = "flagship")]
        None if name == "daypulse" => {
            let mut controller = AppController::new();
            controller.start(DaypulseApp::new());
            IronsideAppHandle::from_controller(controller)
        }
        None => ptr::null_mut(),
    }
}

/// Creates and starts a handle mounting the standalone `TodoApp` (or an empty shell when
/// `todo-app` feature is pruned for slim production builds). Free with [`ironside_app_destroy`].
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn ironside_app_create_todo() -> *mut IronsideAppHandle {
    let mut controller = AppController::new();
    #[cfg(feature = "todo-app")]
    controller.start(TodoApp::with_sample_items().with_metrics(TodoMetrics::desktop()));
    #[cfg(not(feature = "todo-app"))]
    controller.start(VoidComponent);
    IronsideAppHandle::from_controller(controller)
}

/// Creates and starts a handle attached to an in-process `AgentKernel<TodoKernelApp>` using
/// mobile touch metrics (`SemanticRenderMetrics::mobile()`). Falls back to an empty shell when
/// `todo-app` feature is pruned. Free with [`ironside_app_destroy`].
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn ironside_app_create_todo_kernel() -> *mut IronsideAppHandle {
    #[cfg(feature = "todo-app")]
    {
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
    #[cfg(not(feature = "todo-app"))]
    {
        let mut controller = AppController::new();
        controller.start(VoidComponent);
        IronsideAppHandle::from_controller(controller)
    }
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

fn valid_surface_params(physical_width: u32, physical_height: u32, scale_factor: f32) -> bool {
    physical_width > 0 && physical_height > 0 && scale_factor.is_finite() && scale_factor > 0.0
}

/// Attaches a headless GPU surface (`0` on success, `-1` on null handle or invalid dimensions/scale,
/// `-2` on error).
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
    if handle.is_null() || !valid_surface_params(physical_width, physical_height, scale_factor) {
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

/// Updates physical dimensions and scale factor (`0` on success, `-1` on null handle or invalid
/// dimensions/scale).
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
    if handle.is_null() || !valid_surface_params(physical_width, physical_height, scale_factor) {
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
    super::native_controls::invalidate_guards_on_background(handle);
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
    if handle.is_null() || !valid_surface_params(physical_width, physical_height, scale_factor) {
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

#[allow(unsafe_code)]
fn build_native_surface_target(
    native_surface_ptr: *mut c_void,
) -> Result<ironside_render_gpu::SurfaceTargetUnsafe, i32> {
    if native_surface_ptr.is_null() {
        return Err(-1);
    }
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    {
        Ok(ironside_render_gpu::SurfaceTargetUnsafe::CoreAnimationLayer(native_surface_ptr))
    }
    #[cfg(target_os = "android")]
    {
        use ironside_platform::raw_window_handle::{
            AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
        };
        let nn = ptr::NonNull::new(native_surface_ptr).ok_or(-1)?;
        Ok(ironside_render_gpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: RawDisplayHandle::Android(AndroidDisplayHandle::new()),
            raw_window_handle: RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(nn)),
        })
    }
    #[cfg(target_env = "ohos")]
    {
        use ironside_platform::raw_window_handle::{
            OhosDisplayHandle, OhosNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
        };
        let nn = ptr::NonNull::new(native_surface_ptr).ok_or(-1)?;
        Ok(ironside_render_gpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: RawDisplayHandle::Ohos(OhosDisplayHandle::new()),
            raw_window_handle: RawWindowHandle::OhosNdk(OhosNdkWindowHandle::new(nn)),
        })
    }
    #[cfg(not(any(
        target_os = "ios",
        target_os = "macos",
        target_os = "android",
        target_env = "ohos"
    )))]
    {
        let _ = native_surface_ptr;
        Err(-3)
    }
}

/// Attaches a real native surface (`CAMetalLayer*` on Apple, `ANativeWindow*` on Android, or
/// `OHNativeWindow*` on HarmonyOS) to the GPU renderer (`0` ok, `-1` null arg, `-2` GPU error,
/// `-3` unsupported platform).
///
/// # Safety
/// `handle` must be a valid UI-thread handle, and `native_surface_ptr` must remain valid until
/// [`ironside_app_detach_surface`] or [`ironside_app_destroy`].
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_attach_native_surface(
    handle: *mut IronsideAppHandle,
    native_surface_ptr: *mut c_void,
    physical_width: u32,
    physical_height: u32,
    scale_factor: f32,
) -> i32 {
    if handle.is_null() || !valid_surface_params(physical_width, physical_height, scale_factor) {
        return -1;
    }
    let target = match build_native_surface_target(native_surface_ptr) {
        Ok(t) => t,
        Err(code) => return code,
    };
    // SAFETY: Caller guarantees exclusive UI-thread access and native handle lifetime.
    let handle = unsafe { &mut *handle };
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        handle.controller.attach_surface_unsafe(
            target,
            physical_width,
            physical_height,
            scale_factor,
        )
    }));
    match res {
        Ok(Ok(())) => 0,
        Ok(Err(_)) | Err(_) => -2,
    }
}

/// Reattaches a real native surface after backgrounding (`0` ok, `-1` null arg, `-2` GPU error,
/// `-3` unsupported platform).
///
/// # Safety
/// Same lifetime contract as [`ironside_app_attach_native_surface`].
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_resume_native_surface(
    handle: *mut IronsideAppHandle,
    native_surface_ptr: *mut c_void,
    physical_width: u32,
    physical_height: u32,
    scale_factor: f32,
) -> i32 {
    unsafe {
        ironside_app_attach_native_surface(
            handle,
            native_surface_ptr,
            physical_width,
            physical_height,
            scale_factor,
        )
    }
}

/// Registers raw TTF/OTF/TTC font bytes into the global shared font registry so both text
/// measurement and GPU glyph rasterization pick up platform fonts (e.g. iOS CoreText PingFang).
/// Returns `0` on success or `-1` on null/empty input.
///
/// # Safety
/// - When `len > 0`, `bytes_ptr` must point to `len` readable bytes for the duration of the call.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_register_font_bytes(bytes_ptr: *const u8, len: usize) -> i32 {
    if bytes_ptr.is_null() || len == 0 {
        return -1;
    }
    // SAFETY: Caller guarantees `bytes_ptr` points to `len` valid bytes.
    let data = unsafe { std::slice::from_raw_parts(bytes_ptr, len) }.to_vec();
    ironside_render_gpu::SharedFontRegistry::global().register_font_bytes(data);
    0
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
