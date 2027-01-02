#ifndef IRONSIDE_BRIDGE_H
#define IRONSIDE_BRIDGE_H

#include <stddef.h>
#include <stdint.h>

/*
 * Header-only C bounds-safety macro (ADR-0030 / adopt-c-bounds-safety).
 *
 * - Under Apple Clang `-fbounds-safety` (or toolchains advertising `bounds_safety`
 *   / `bounds_attributes` / `bounds_safety_attributes`), includes `<ptrcheck.h>`,
 *   assumes `__single` by default for ABI-visible pointers, and expands
 *   `IRONSIDE_COUNTED_BY(n)` to `__attribute__((__counted_by__(n)))`.
 * - Under standard ISO C11 (Android NDK / HarmonyOS NDK / GCC / plain Clang),
 *   `IRONSIDE_COUNTED_BY(n)` expands to empty and passes `-std=c11 -Wall -Wextra -Werror`.
 */
#if defined(__has_include)
#  if __has_include(<ptrcheck.h>)
#    include <ptrcheck.h>
#  endif
#endif

#if defined(__has_feature) && ( \
    __has_feature(bounds_safety) || \
    __has_feature(bounds_attributes) || \
    __has_feature(bounds_safety_attributes))
#  if defined(__ptrcheck_abi_assume_single)
__ptrcheck_abi_assume_single()
#  endif
#  define IRONSIDE_COUNTED_BY(n) __attribute__((__counted_by__(n)))
#else
#  define IRONSIDE_COUNTED_BY(n)
#endif

#ifdef __cplusplus
extern "C" {
#endif

/*
 * ============================================================================
 * Ironside Tiered Cross-Language ABI Contract (ADR-0030)
 * ============================================================================
 *
 * - Layer A (Frozen 120Hz Zero-Allocation Hot-Path C-ABI):
 *     ~15 core high-frequency scalar / raw-surface-pointer primitives (surface
 *     mount/resume, resize, sync/render, clock advance, deadline query, touch &
 *     multi-touch, safe-area insets, soft-keyboard height/visibility, orientation,
 *     overscroll, background/destroy, plus platform callback & string-free hooks).
 *     Zero JSON, zero heap allocation per frame, nanosecond bridge overhead.
 *
 * - Layer B (Declarative Control Plane — Rust Single Source of Truth):
 *     Business app factories, bidirectional IME snapshots & text context,
 *     Accessibility tree snapshots/updates & action dispatch, Agent Kernel
 *     Approvals & revision queries, Debug snapshots, System visual preferences,
 *     haptics trigger, and runtime font registration.
 *     Authoritative schema: `crates/ui/src/mobile_bridge/abi_schema.rs`
 *     Code generator: `cargo run -p ironside-xtask -- bindgen [--check]`
 *     Do NOT hand-write new Layer B JNI / N-API C glue or JSON DTO parsers.
 * ============================================================================
 */

typedef struct IronsideAppHandle IronsideAppHandle;

/*
 * Thread-safe redraw wakeup callback invoked from the `ironside-agent-kernel`
 * worker thread whenever a new Revision or PendingApproval arrives.
 *
 * DEADLOCK RULE:
 * - Implementations MUST asynchronously dispatch work to the platform UI thread
 *   (e.g. `DispatchQueue.main.async`, `Handler.post`, or
 *   `napi_call_threadsafe_function(..., napi_tsfn_nonblocking)`).
 * - Implementations MUST NEVER synchronously block waiting on the UI thread or
 *   re-enter any `ironside_app_*` FFI inside the callback body.
 */
typedef void (*IronsideRedrawCallback)(void *user_data);

/*
 * Platform haptic feedback callback invoked with a HapticFeedbackKind code:
 * 0=Light, 1=Medium, 2=Heavy, 3=Selection, 4=Success, 5=Warning, 6=Error.
 */
typedef void (*IronsideHapticCallback)(int32_t kind_code, void *user_data);

/*
 * Optional destructor for `user_data`. Guaranteed to be called at most once
 * (and exactly once once registered with return code 0) AFTER the underlying
 * `KernelSubscription` has been dropped and all in-flight redraw callbacks
 * have returned.
 */
typedef void (*IronsideUserDataRelease)(void *user_data);

/*
 * Synchronous native OS capability callback invoked with a UTF-8 JSON envelope
 * (`{"domain":"...","op":"...","params":{...}}`) and returning a host-allocated
 * NUL-terminated UTF-8 JSON response string (released via `IronsideHostStringFreeFn`),
 * or NULL when unhandled (ADR-0035).
 */
typedef char *(*IronsideOsCapabilityHandlerFn)(
    const uint8_t *IRONSIDE_COUNTED_BY(request_json_len) request_json_ptr,
    size_t request_json_len,
    void *user_data
);

/* Frees a non-NULL C string returned by `IronsideOsCapabilityHandlerFn`. */
typedef void (*IronsideHostStringFreeFn)(char *ptr);

/* TouchPhase: 0=Down, 1=Move, 2=Up, 3=Cancel */
/* SpecialKey: 1=Enter, 2=Backspace, 3=Tab, 4=Escape */
/* LifecycleState: -1=Null, 0=Uninitialized, 1=StartedNoSurface, 2=Active, 3=Paused */
/* ScreenOrientation: -1=Null, 0=Portrait, 1=Landscape */
/* HapticFeedbackKind: 0=Light, 1=Medium, 2=Heavy, 3=Selection, 4=Success, 5=Warning, 6=Error */

/* ============================================================================
 * LAYER A — Frozen 120Hz Zero-Allocation Hot-Path C-ABI
 * ============================================================================ */

/* --- Layer A.1: Surface Mount, Frame Pacing & Lifecycle Hot Path --- */

int32_t ironside_app_state(const IronsideAppHandle *handle);
int32_t ironside_app_attach_headless(
    IronsideAppHandle *handle,
    uint32_t physical_width,
    uint32_t physical_height,
    float scale_factor
);
int32_t ironside_app_attach_native_surface(
    IronsideAppHandle *handle,
    void *native_surface_ptr,
    uint32_t physical_width,
    uint32_t physical_height,
    float scale_factor
);
int32_t ironside_app_resize(
    IronsideAppHandle *handle,
    uint32_t physical_width,
    uint32_t physical_height,
    float scale_factor
);
int32_t ironside_app_sync_if_dirty(IronsideAppHandle *handle);
int32_t ironside_app_sync_kernel(IronsideAppHandle *handle);
int32_t ironside_app_render_frame(IronsideAppHandle *handle);
int32_t ironside_app_detach_surface(IronsideAppHandle *handle);
int32_t ironside_app_on_background(IronsideAppHandle *handle);
int32_t ironside_app_resume_headless(
    IronsideAppHandle *handle,
    uint32_t physical_width,
    uint32_t physical_height,
    float scale_factor
);
int32_t ironside_app_resume_native_surface(
    IronsideAppHandle *handle,
    void *native_surface_ptr,
    uint32_t physical_width,
    uint32_t physical_height,
    float scale_factor
);
void ironside_app_destroy(IronsideAppHandle *handle);

/* --- Layer A.2: High-Frequency Touch, Clock, Safe Area & Viewport Hot Path --- */

int32_t ironside_app_on_touch(
    IronsideAppHandle *handle,
    int32_t phase_code,
    float physical_x,
    float physical_y
);
int32_t ironside_app_on_touch_at(
    IronsideAppHandle *handle,
    int32_t phase_code,
    float physical_x,
    float physical_y,
    uint64_t timestamp_ms
);
int32_t ironside_app_on_multi_touch(
    IronsideAppHandle *handle,
    uint64_t pointer_id,
    int32_t phase_code,
    float physical_x,
    float physical_y,
    uint64_t timestamp_ms
);
int32_t ironside_app_advance_time(IronsideAppHandle *handle, uint64_t now_ms);
int64_t ironside_app_next_deadline_ms(const IronsideAppHandle *handle);
int32_t ironside_app_set_safe_area_insets(
    IronsideAppHandle *handle,
    float top,
    float right,
    float bottom,
    float left
);
float ironside_app_set_soft_keyboard_height(
    IronsideAppHandle *handle,
    float logical_height
);
int32_t ironside_app_soft_keyboard_visible(const IronsideAppHandle *handle);
int32_t ironside_app_orientation(const IronsideAppHandle *handle);
float ironside_app_overscroll_y(const IronsideAppHandle *handle);

/* --- Layer A.3: Native Callback Registration & Heap String Release Primitives --- */

int32_t ironside_app_set_redraw_callback(
    IronsideAppHandle *handle,
    IronsideRedrawCallback callback,
    void *user_data,
    IronsideUserDataRelease release_fn
);
int32_t ironside_app_set_haptic_callback(
    IronsideAppHandle *handle,
    IronsideHapticCallback callback,
    void *user_data,
    IronsideUserDataRelease release_fn
);
int32_t ironside_app_set_os_capability_handler(
    IronsideAppHandle *handle,
    IronsideOsCapabilityHandlerFn handler,
    IronsideHostStringFreeFn free_fn,
    void *user_data
);

/* Frees a NUL-terminated UTF-8 string returned by Ironside FFI (NULL is a safe no-op). */
void ironside_string_free(char *ptr);

/* ============================================================================
 * LAYER B — Declarative Control Plane (Generated Swift / Kotlin / ArkTS Bindings)
 * ============================================================================ */

/* --- Layer B.1: Generic Business Application Factories --- */

IronsideAppHandle *ironside_app_create_todo(void);
IronsideAppHandle *ironside_app_create_todo_kernel(void);
IronsideAppHandle *ironside_app_create_default_registered(void);
IronsideAppHandle *ironside_app_create_registered(
    const uint8_t *IRONSIDE_COUNTED_BY(name_len) name_utf8,
    size_t name_len
);

/* --- Layer B.2: Bidirectional IME Geometry, Text Context & Editing --- */

int32_t ironside_app_on_ime_preedit(
    IronsideAppHandle *handle,
    const uint8_t *IRONSIDE_COUNTED_BY(utf8_len) utf8_ptr,
    size_t utf8_len,
    int32_t cursor_start,
    int32_t cursor_end
);
int32_t ironside_app_on_key_utf8(
    IronsideAppHandle *handle,
    const uint8_t *IRONSIDE_COUNTED_BY(utf8_len) utf8_ptr,
    size_t utf8_len
);
int32_t ironside_app_text_input(
    IronsideAppHandle *handle,
    const uint8_t *IRONSIDE_COUNTED_BY(utf8_len) utf8_ptr,
    size_t utf8_len
);
int32_t ironside_app_on_key_special(IronsideAppHandle *handle, int32_t key_code);
int32_t ironside_app_backspace(IronsideAppHandle *handle);
int32_t ironside_app_submit(IronsideAppHandle *handle);

/*
 * Queries the focused editable widget's caret rectangle in logical viewport
 * coordinates (including ancestor scroll, safe-area insets, and soft-keyboard
 * avoidance). Returns 1 when focused on an editable control, 0 when not
 * focused on an editable control (out pointers zeroed), or -1 on NULL args.
 */
int32_t ironside_app_ime_caret_rect(
    const IronsideAppHandle *handle,
    float *out_x,
    float *out_y,
    float *out_width,
    float *out_height
);

/*
 * Exports the focused editable widget's read-only IME geometry and surrounding
 * text context as a NUL-terminated UTF-8 JSON object (`ImeTextContextDto`), or
 * NULL when unfocused / error. Caller MUST free via `ironside_string_free`.
 */
char *ironside_app_ime_text_context_json(
    const IronsideAppHandle *handle,
    size_t max_before_chars,
    size_t max_after_chars
);

/* --- Layer B.3: Accessibility Snapshot & Action Dispatch --- */

/*
 * Exports the current accessibility snapshot (`A11ySnapshotDto`) as JSON, or NULL.
 * Caller MUST free via `ironside_string_free`.
 */
char *ironside_app_export_a11y_snapshot_json(const IronsideAppHandle *handle);

/*
 * Dispatches an accessibility action JSON payload (`A11yActionRequestDto`).
 * Returns 0 on success, -1 on invalid args/JSON, -2 on dispatch error.
 */
int32_t ironside_app_dispatch_a11y_action_json(
    IronsideAppHandle *handle,
    const uint8_t *IRONSIDE_COUNTED_BY(json_len) json_ptr,
    size_t json_len
);

/* --- Layer B.4: Agent Kernel Approvals & Revision Governance --- */

/* Returns synced Revision (>= 0), or -1 on null handle / non-kernel mode. */
int64_t ironside_app_revision(const IronsideAppHandle *handle);

/* Returns pending approval count (>= 0), or -1 on null handle. */
int32_t ironside_app_pending_approval_count(const IronsideAppHandle *handle);

/*
 * Returns a heap-allocated NUL-terminated UTF-8 JSON array of ApprovalRecord,
 * or NULL on null handle / error. Caller MUST free via `ironside_string_free`.
 */
char *ironside_app_pending_approvals_json(const IronsideAppHandle *handle);

/*
 * Submits an approval decision (approve != 0 approves, approve == 0 rejects).
 * Returns 0 on success, -1 on invalid args / UTF-8 / non-kernel handle, or -2
 * when the kernel rejects the decision (unknown / non-pending id).
 */
int32_t ironside_app_decide_approval(
    IronsideAppHandle *handle,
    uint64_t approval_id,
    int32_t approve,
    const uint8_t *IRONSIDE_COUNTED_BY(reason_len) reason_utf8,
    size_t reason_len
);

/* --- Layer B.5: Debug Snapshot, System Visual Preferences & Hardware Control --- */

/*
 * Exports a headless UI debug snapshot JSON (`UiDebugSnapshot` + `TreeDoctor` findings
 * when built with `--features debug`). Caller MUST free via `ironside_string_free`.
 */
char *ironside_app_debug_snapshot_json(const IronsideAppHandle *handle);

/* Syncs OS dark/light preference (is_dark != 0 => Dark, 0 => Light). */
int32_t ironside_app_set_system_color_scheme(IronsideAppHandle *handle, int32_t is_dark);

/* Triggers platform haptic feedback by HapticFeedbackKind code (0..=6). */
int32_t ironside_app_trigger_haptic(IronsideAppHandle *handle, int32_t kind_code);

/* Registers TTF/OTF/TTC font bytes into the global shared font registry (0 ok, -1 invalid). */
int32_t ironside_register_font_bytes(
    const uint8_t *IRONSIDE_COUNTED_BY(len) bytes_ptr,
    size_t len
);

/* --- Layer B.6: Unified 6-Control Native Binding & System Capabilities (ADR-0041) --- */

char *ironside_app_export_native_controls_json(const IronsideAppHandle *handle);
int32_t ironside_app_dispatch_native_control_event_json(
    IronsideAppHandle *handle,
    const uint8_t *IRONSIDE_COUNTED_BY(json_len) json_ptr,
    size_t json_len
);
int32_t ironside_app_set_dynamic_type_scale(IronsideAppHandle *handle, float scale);
int32_t ironside_app_set_reduce_motion(IronsideAppHandle *handle, int32_t enabled);
int32_t ironside_app_on_memory_warning(IronsideAppHandle *handle);
int32_t ironside_app_preferred_status_bar_style(const IronsideAppHandle *handle);

/* --- Layer B.7: Incremental Screen-Reader A11y & Unified 8-Domain OS Capabilities (ADR-0035/0040) --- */

int32_t ironside_app_set_screen_reader_active(IronsideAppHandle *handle, int32_t active);
char *ironside_app_export_a11y_update_json(IronsideAppHandle *handle);
int32_t ironside_app_dispatch_os_capability_json(
    IronsideAppHandle *handle,
    const uint8_t *IRONSIDE_COUNTED_BY(json_len) json_ptr,
    size_t json_len
);
char *ironside_app_take_os_capability_result_json(IronsideAppHandle *handle);

#ifdef __cplusplus
}
#endif

#endif
