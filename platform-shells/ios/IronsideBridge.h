#ifndef IRONSIDE_BRIDGE_H
#define IRONSIDE_BRIDGE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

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
 * Optional destructor for `user_data`. Guaranteed to be called at most once
 * (and exactly once once registered with return code 0) AFTER the underlying
 * `KernelSubscription` has been dropped and all in-flight redraw callbacks
 * have returned.
 */
typedef void (*IronsideUserDataRelease)(void *user_data);

/* TouchPhase: 0=Down, 1=Move, 2=Up, 3=Cancel */
/* SpecialKey: 1=Enter, 2=Backspace, 3=Tab, 4=Escape */
/* LifecycleState: -1=Null, 0=Uninitialized, 1=StartedNoSurface, 2=Active, 3=Paused */

/* --- Lifecycle & Surface --- */

IronsideAppHandle *ironside_app_create_todo(void);
IronsideAppHandle *ironside_app_create_todo_kernel(void);
int32_t ironside_app_state(const IronsideAppHandle *handle);
int32_t ironside_app_attach_headless(
    IronsideAppHandle *handle,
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
void ironside_app_destroy(IronsideAppHandle *handle);

/* --- Touch & Soft Keyboard / IME Input --- */

int32_t ironside_app_on_touch(
    IronsideAppHandle *handle,
    int32_t phase_code,
    float physical_x,
    float physical_y
);
int32_t ironside_app_on_key_utf8(
    IronsideAppHandle *handle,
    const uint8_t *utf8_ptr,
    size_t utf8_len
);
int32_t ironside_app_text_input(
    IronsideAppHandle *handle,
    const uint8_t *utf8_ptr,
    size_t utf8_len
);
int32_t ironside_app_on_key_special(IronsideAppHandle *handle, int32_t key_code);
int32_t ironside_app_backspace(IronsideAppHandle *handle);
int32_t ironside_app_submit(IronsideAppHandle *handle);

/* --- Agent Kernel Wakeup & Approval Governance --- */

/*
 * Pass callback=NULL (with user_data=NULL, release_fn=NULL) to unregister and
 * silently release any previously registered callback context.
 * Returns 0 on success, -1 on null handle (ownership is NOT taken on -1).
 */
int32_t ironside_app_set_redraw_callback(
    IronsideAppHandle *handle,
    IronsideRedrawCallback callback,
    void *user_data,
    IronsideUserDataRelease release_fn
);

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
    const uint8_t *reason_utf8,
    size_t reason_len
);

/* Frees a string returned by Ironside FFI (NULL is a safe no-op). */
void ironside_string_free(char *ptr);

#ifdef __cplusplus
}
#endif

#endif
