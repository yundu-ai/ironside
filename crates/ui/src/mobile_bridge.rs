//! POC-5 #03 & #04：iOS（C-FFI）、Android（JNI 动作码映射）与 HarmonyOS（N-API 触摸映射）桥接层。

use std::slice;

use ironside_engine::runtime::{Key, Modifiers as KeyModifiers};

use crate::app_controller::{AppController, AppLifecycleState, TouchPhase};
use crate::todo_app::{TodoApp, TodoMetrics};

/// 对外暴露给 iOS Swift / C 宿主的透明不透明句柄。
pub struct IronsideAppHandle {
    controller: AppController,
}

/// 将通用整数触摸阶段码（`0=Down, 1=Move, 2=Up, 3=Cancel`）解码为 [`TouchPhase`]。
pub fn decode_touch_phase(code: i32) -> Option<TouchPhase> {
    match code {
        0 => Some(TouchPhase::Down),
        1 => Some(TouchPhase::Move),
        2 => Some(TouchPhase::Up),
        3 => Some(TouchPhase::Cancel),
        _ => None,
    }
}

/// 将 Android `MotionEvent` 动作码（`ACTION_DOWN=0, ACTION_UP=1, ACTION_MOVE=2, ACTION_CANCEL=3`）
/// 映射为平台无关 [`TouchPhase`]。
pub fn map_android_motion_action(action: i32) -> Option<TouchPhase> {
    match action & 0xff {
        0 => Some(TouchPhase::Down),
        1 => Some(TouchPhase::Up),
        2 => Some(TouchPhase::Move),
        3 => Some(TouchPhase::Cancel),
        _ => None,
    }
}

/// 将 HarmonyOS ArkUI `TouchType`（`Down=0, Up=1, Move=2, Cancel=3`）映射为平台无关 [`TouchPhase`]。
pub fn map_harmony_touch_type(touch_type: i32) -> Option<TouchPhase> {
    match touch_type {
        0 => Some(TouchPhase::Down),
        1 => Some(TouchPhase::Up),
        2 => Some(TouchPhase::Move),
        3 => Some(TouchPhase::Cancel),
        _ => None,
    }
}

/// 解码特殊功能键码（`1=Enter, 2=Backspace, 3=Tab, 4=Escape`）。
pub fn decode_special_key(code: i32) -> Option<Key> {
    match code {
        1 => Some(Key::Enter),
        2 => Some(Key::Backspace),
        3 => Some(Key::Tab),
        4 => Some(Key::Escape),
        _ => None,
    }
}

/// 创建并启动挂载共享 `TodoApp` 的控制器句柄（供 iOS / C-FFI 调用）。
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn ironside_app_create_todo() -> *mut IronsideAppHandle {
    let mut controller = AppController::new();
    controller.start(TodoApp::with_sample_items().with_metrics(TodoMetrics::desktop()));
    Box::into_raw(Box::new(IronsideAppHandle { controller }))
}

/// 查询控制器当前状态码（`-1=空指针, 0=Uninitialized, 1=StartedNoSurface, 2=Active, 3=Paused`）。
///
/// # Safety
/// `handle` 须为空指针或由 [`ironside_app_create_todo`] 创建且尚未销毁的有效指针。
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_state(handle: *const IronsideAppHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let handle = unsafe { &*handle };
    match handle.controller.state() {
        AppLifecycleState::Uninitialized => 0,
        AppLifecycleState::StartedNoSurface => 1,
        AppLifecycleState::Active => 2,
        AppLifecycleState::Paused => 3,
    }
}

/// 绑定无头画布（返回 `0` 成功，非 `0` 失败）。
///
/// # Safety
/// `handle` 须为空指针或有效的独占 `IronsideAppHandle` 指针。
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
    let handle = unsafe { &mut *handle };
    match handle
        .controller
        .attach_headless_surface(physical_width, physical_height, scale_factor)
    {
        Ok(()) => 0,
        Err(_) => -2,
    }
}

/// 通知尺寸或倍率变化（返回 `0` 成功，`-1` 空指针）。
///
/// # Safety
/// `handle` 须为空指针或有效的独占 `IronsideAppHandle` 指针。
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
    let handle = unsafe { &mut *handle };
    handle
        .controller
        .resize(physical_width, physical_height, scale_factor);
    0
}

/// 注入单指触摸事件（返回 `1` 引发状态变更、`0` 无变更、`-1` 非法参数/空指针）。
///
/// # Safety
/// `handle` 须为空指针或有效的独占 `IronsideAppHandle` 指针。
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
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.on_touch(phase, physical_x, physical_y))
}

/// 注入 UTF-8 字符输入（返回 `1` 引发变更、`0` 无变更、`-1` 非法参数）。
///
/// # Safety
/// `handle` 须为空指针或有效指针；当 `utf8_len > 0` 时 `utf8_ptr` 须指向至少 `utf8_len` 字节可读内存。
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
        unsafe { slice::from_raw_parts(utf8_ptr, utf8_len) }
    };
    let Ok(text) = std::str::from_utf8(bytes) else {
        return -1;
    };
    let handle = unsafe { &mut *handle };
    i32::from(
        handle
            .controller
            .on_key(Key::Character(text.to_string()), KeyModifiers::default()),
    )
}

/// 注入特殊按键（`1=Enter, 2=Backspace, 3=Tab, 4=Escape`）。
///
/// # Safety
/// `handle` 须为空指针或有效的独占 `IronsideAppHandle` 指针。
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
    let handle = unsafe { &mut *handle };
    i32::from(handle.controller.on_key(key, KeyModifiers::default()))
}

/// 请求渲染一帧（返回 `1` 渲染了一帧、`0` 无需渲染/暂停、`-1` 空指针、`-2` 渲染错误）。
///
/// # Safety
/// `handle` 须为空指针或有效的独占 `IronsideAppHandle` 指针。
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_render_frame(handle: *mut IronsideAppHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let handle = unsafe { &mut *handle };
    match handle.controller.render_frame() {
        Ok(Some(_)) => 1,
        Ok(None) => 0,
        Err(_) => -2,
    }
}

/// 切后台释放画布并进入 `Paused`。
///
/// # Safety
/// `handle` 须为空指针或有效的独占 `IronsideAppHandle` 指针。
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_detach_surface(handle: *mut IronsideAppHandle) -> i32 {
    if handle.is_null() {
        return -1;
    }
    let handle = unsafe { &mut *handle };
    handle.controller.detach_surface();
    0
}

/// 切前台恢复无头画布。
///
/// # Safety
/// `handle` 须为空指针或有效的独占 `IronsideAppHandle` 指针。
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_resume_headless(
    handle: *mut IronsideAppHandle,
    physical_width: u32,
    physical_height: u32,
    scale_factor: f32,
) -> i32 {
    unsafe { ironside_app_attach_headless(handle, physical_width, physical_height, scale_factor) }
}

/// 销毁控制器句柄并释放全部内存（允许传入空指针安全 no-op）。
///
/// # Safety
/// `handle` 须为空指针或由 [`ironside_app_create_todo`] 创建且仅销毁一次的指针。
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ironside_app_destroy(handle: *mut IronsideAppHandle) {
    if !handle.is_null() {
        unsafe {
            drop(Box::from_raw(handle));
        }
    }
}
