#ifndef IRONSIDE_NAPI_STATE_H
#define IRONSIDE_NAPI_STATE_H

/* Explicit 0/1 compile-time capability gates (ADR-0054). */
#ifndef IRONSIDE_OHOS_ARKUI_CAPI
#if defined(__has_include)
#if __has_include(<arkui/native_interface.h>) && \
    __has_include(<arkui/native_node.h>) && \
    __has_include(<arkui/native_node_napi.h>)
#define IRONSIDE_OHOS_ARKUI_CAPI 1
#else
#define IRONSIDE_OHOS_ARKUI_CAPI 0
#endif
#else
#define IRONSIDE_OHOS_ARKUI_CAPI 0
#endif
#endif

#if (IRONSIDE_OHOS_ARKUI_CAPI != 0) && (IRONSIDE_OHOS_ARKUI_CAPI != 1)
#error "IRONSIDE_OHOS_ARKUI_CAPI must be explicitly 0 or 1"
#endif

#ifndef IRONSIDE_OHOS_DEVICEINFO_NDK
#if defined(__has_include)
#if __has_include(<deviceinfo.h>)
#define IRONSIDE_OHOS_DEVICEINFO_NDK 1
#else
#define IRONSIDE_OHOS_DEVICEINFO_NDK 0
#endif
#else
#define IRONSIDE_OHOS_DEVICEINFO_NDK 0
#endif
#endif

#if (IRONSIDE_OHOS_DEVICEINFO_NDK != 0) && (IRONSIDE_OHOS_DEVICEINFO_NDK != 1)
#error "IRONSIDE_OHOS_DEVICEINFO_NDK must be explicitly 0 or 1"
#endif

#if IRONSIDE_OHOS_DEVICEINFO_NDK
#include <deviceinfo.h>
#endif
#if IRONSIDE_OHOS_ARKUI_CAPI
/* OHOS API 23+ <arkui/native_node.h> references OH_PixelmapNative in strict C11. */
#if defined(__has_include)
#if __has_include(<multimedia/image_framework/image/pixelmap_native.h>)
#include <multimedia/image_framework/image/pixelmap_native.h>
#endif
#else
#include <multimedia/image_framework/image/pixelmap_native.h>
#endif
#include <arkui/native_interface.h>
#include <arkui/native_node.h>
#include <arkui/native_node_napi.h>
#endif
#include <napi/native_api.h>
#include <stdbool.h>
#include <stdint.h>

#include "IronsideBridge.h"
#include "ironside_napi_internal.h"

/*
 * Note: <ace/xcomponent/native_interface_xcomponent.h> in the OpenHarmony NDK defines
 * non-static `const uint32_t` globals (`OH_XCOMPONENT_ID_LEN_MAX`, `OH_MAX_TOUCH_POINTS_NUMBER`).
 * To avoid duplicate symbols in pure C11 multi-TU builds, ONLY `ironside_napi_arkui_node.c`
 * includes `<ace/xcomponent/native_interface_xcomponent.h>`.
 */
typedef struct IronsideOhosState {
    IronsideAppHandle *app;
    void *native_window;
    uint32_t surface_width;
    uint32_t surface_height;
    float scale_factor;
    napi_threadsafe_function redraw_tsfn;
    bool surface_attached;
    uint32_t applied_surface_width;
    uint32_t applied_surface_height;
    int32_t node_attach_rc;
#if IRONSIDE_OHOS_ARKUI_CAPI
    ArkUI_NodeContentHandle node_content;
    ArkUI_NodeHandle container_node;
    ArkUI_NodeHandle xcomponent_node;
    ArkUI_NativeNodeAPI_1 *node_api;
    bool node_embedded;
    bool node_added;
    bool node_surface_active;
    uint32_t node_surface_created_count;
    uint32_t node_surface_changed_count;
    uint32_t node_surface_destroyed_count;
    uint32_t node_focus_events;
    uint32_t node_blur_events;
    uint32_t node_error_count;
#endif
} IronsideOhosState;

extern IronsideOhosState g_ironside_ohos_state;

/* Shared internal helpers across N-API translation units. */
napi_value ironside_napi_make_undefined(napi_env env);
void ironside_napi_wake_redraw_js(void);
int32_t ironside_napi_map_harmony_touch_type(int32_t touch_type);
void ironside_napi_prime_surface_frame(void);
int32_t ironside_napi_attach_cached_surface_if_ready(void);
void ironside_napi_bind_xcomponent_exports(napi_env env, napi_value exports);
void ironside_napi_teardown_arkui_node(void);
void ironside_napi_release_os_capability_handler(napi_env env);

#if IRONSIDE_OHOS_ARKUI_CAPI
bool ironside_napi_has_surface_holder(void);
bool ironside_napi_has_surface_callback(void);
int32_t ironside_napi_set_node_f32_attr(
    ArkUI_NativeNodeAPI_1 *api,
    ArkUI_NodeHandle node,
    ArkUI_NodeAttributeType attribute,
    float value
);
int32_t ironside_napi_set_node_i32_attr(
    ArkUI_NativeNodeAPI_1 *api,
    ArkUI_NodeHandle node,
    ArkUI_NodeAttributeType attribute,
    int32_t value
);
int32_t ironside_napi_set_node_string_attr(
    ArkUI_NativeNodeAPI_1 *api,
    ArkUI_NodeHandle node,
    ArkUI_NodeAttributeType attribute,
    const char *value
);
int32_t ironside_napi_read_node_i32_attr(
    ArkUI_NativeNodeAPI_1 *api,
    ArkUI_NodeHandle node,
    ArkUI_NodeAttributeType attribute,
    int32_t *out_value
);
#endif

/* OS capability host callback N-API exports (`ironside_napi_os_cap.c`). */
napi_value ironside_napi_register_os_capability_handler(napi_env env, napi_callback_info info);
napi_value ironside_napi_clear_os_capability_handler(napi_env env, napi_callback_info info);

/* Surface / input / frame-loop N-API exports (`ironside_napi_surface.c`). */
napi_value ironside_napi_set_display_scale(napi_env env, napi_callback_info info);
napi_value ironside_napi_resume_surface(napi_env env, napi_callback_info info);
napi_value ironside_napi_on_background(napi_env env, napi_callback_info info);
napi_value ironside_napi_on_touch(napi_env env, napi_callback_info info);
napi_value ironside_napi_on_touch_at(napi_env env, napi_callback_info info);
napi_value ironside_napi_on_multi_touch(napi_env env, napi_callback_info info);
napi_value ironside_napi_set_safe_area_insets(napi_env env, napi_callback_info info);
napi_value ironside_napi_set_soft_keyboard_height(napi_env env, napi_callback_info info);
napi_value ironside_napi_soft_keyboard_visible(napi_env env, napi_callback_info info);
napi_value ironside_napi_advance_time(napi_env env, napi_callback_info info);
napi_value ironside_napi_next_deadline_ms(napi_env env, napi_callback_info info);
napi_value ironside_napi_orientation(napi_env env, napi_callback_info info);
napi_value ironside_napi_overscroll_y(napi_env env, napi_callback_info info);
napi_value ironside_napi_sync_and_render(napi_env env, napi_callback_info info);

/* ArkUI C-API node embedding N-API exports (`ironside_napi_arkui_node*.c`). */
napi_value ironside_napi_attach_arkui_node(napi_env env, napi_callback_info info);
napi_value ironside_napi_detach_arkui_node(napi_env env, napi_callback_info info);
napi_value ironside_napi_update_arkui_node_size(napi_env env, napi_callback_info info);
napi_value ironside_napi_set_arkui_node_accessibility_text(napi_env env, napi_callback_info info);
napi_value ironside_napi_sync_arkui_node_surface(napi_env env, napi_callback_info info);
napi_value ironside_napi_arkui_node_surface_ready(napi_env env, napi_callback_info info);
napi_value ironside_napi_arkui_node_focus_events(napi_env env, napi_callback_info info);
napi_value ironside_napi_arkui_node_status(napi_env env, napi_callback_info info);

#endif /* IRONSIDE_NAPI_STATE_H */
