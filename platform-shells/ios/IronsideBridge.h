#ifndef IRONSIDE_BRIDGE_H
#define IRONSIDE_BRIDGE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct IronsideAppHandle IronsideAppHandle;

/* TouchPhase: 0=Down, 1=Move, 2=Up, 3=Cancel */
/* SpecialKey: 1=Enter, 2=Backspace, 3=Tab, 4=Escape */
/* LifecycleState: -1=Null, 0=Uninitialized, 1=StartedNoSurface, 2=Active, 3=Paused */

IronsideAppHandle *ironside_app_create_todo(void);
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
int32_t ironside_app_on_key_special(IronsideAppHandle *handle, int32_t key_code);
int32_t ironside_app_render_frame(IronsideAppHandle *handle);
int32_t ironside_app_detach_surface(IronsideAppHandle *handle);
int32_t ironside_app_resume_headless(
    IronsideAppHandle *handle,
    uint32_t physical_width,
    uint32_t physical_height,
    float scale_factor
);
void ironside_app_destroy(IronsideAppHandle *handle);

#ifdef __cplusplus
}
#endif

#endif /* IRONSIDE_BRIDGE_H */
