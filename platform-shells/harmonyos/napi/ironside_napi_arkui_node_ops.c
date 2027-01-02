#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ironside_napi_state.h"

/* --- ArkUI C-API Node Attribute Helpers, Runtime Operations & Diagnostics --- */
#if IRONSIDE_OHOS_ARKUI_CAPI

int32_t ironside_napi_set_node_f32_attr(
    ArkUI_NativeNodeAPI_1 *api,
    ArkUI_NodeHandle node,
    ArkUI_NodeAttributeType attribute,
    float value
) {
    ArkUI_NumberValue number;
    memset(&number, 0, sizeof(number));
    number.f32 = value;
    ArkUI_AttributeItem item = {.value = &number, .size = 1, .string = NULL, .object = NULL};
    return api->setAttribute(node, attribute, &item);
}

int32_t ironside_napi_set_node_i32_attr(
    ArkUI_NativeNodeAPI_1 *api,
    ArkUI_NodeHandle node,
    ArkUI_NodeAttributeType attribute,
    int32_t value
) {
    ArkUI_NumberValue number;
    memset(&number, 0, sizeof(number));
    number.i32 = value;
    ArkUI_AttributeItem item = {.value = &number, .size = 1, .string = NULL, .object = NULL};
    return api->setAttribute(node, attribute, &item);
}

int32_t ironside_napi_set_node_string_attr(
    ArkUI_NativeNodeAPI_1 *api,
    ArkUI_NodeHandle node,
    ArkUI_NodeAttributeType attribute,
    const char *value
) {
    ArkUI_AttributeItem item = {.value = NULL, .size = 0, .string = value, .object = NULL};
    return api->setAttribute(node, attribute, &item);
}

int32_t ironside_napi_read_node_i32_attr(
    ArkUI_NativeNodeAPI_1 *api,
    ArkUI_NodeHandle node,
    ArkUI_NodeAttributeType attribute,
    int32_t *out_value
) {
    if (api == NULL || node == NULL || out_value == NULL) {
        return -1;
    }
    const ArkUI_AttributeItem *item = api->getAttribute(node, attribute);
    if (item == NULL || item->value == NULL || item->size < 1) {
        return -1;
    }
    *out_value = item->value[0].i32;
    return 0;
}

napi_value ironside_napi_update_arkui_node_size(napi_env env, napi_callback_info info) {
    if (g_ironside_ohos_state.xcomponent_node == NULL || g_ironside_ohos_state.node_api == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    size_t argc = 2;
    napi_value argv[2] = {NULL};
    double width_vp = 0.0;
    double height_vp = 0.0;
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 2 ||
        napi_get_value_double(env, argv[0], &width_vp) != napi_ok ||
        napi_get_value_double(env, argv[1], &height_vp) != napi_ok) {
        return ironside_napi_make_int32(env, -1);
    }
    if (width_vp <= 0.0 || height_vp <= 0.0) {
        return ironside_napi_make_int32(env, -1);
    }
    int32_t width_rc = ironside_napi_set_node_f32_attr(
        g_ironside_ohos_state.node_api,
        g_ironside_ohos_state.xcomponent_node,
        NODE_WIDTH,
        (float)width_vp
    );
    int32_t height_rc = ironside_napi_set_node_f32_attr(
        g_ironside_ohos_state.node_api,
        g_ironside_ohos_state.xcomponent_node,
        NODE_HEIGHT,
        (float)height_vp
    );
    return ironside_napi_make_int32(env, (width_rc == 0 && height_rc == 0) ? 0 : -1);
}

napi_value ironside_napi_set_arkui_node_accessibility_text(
    napi_env env,
    napi_callback_info info
) {
    if (g_ironside_ohos_state.xcomponent_node == NULL || g_ironside_ohos_state.node_api == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    size_t argc = 1;
    napi_value argv[1] = {NULL};
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 1) {
        return ironside_napi_make_int32(env, -1);
    }
    size_t text_len = 0;
    char *text = ironside_napi_read_utf8_arg(env, argv[0], &text_len);
    if (text == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    int32_t rc = ironside_napi_set_node_string_attr(
        g_ironside_ohos_state.node_api,
        g_ironside_ohos_state.xcomponent_node,
        NODE_ACCESSIBILITY_TEXT,
        text_len > 0 ? text : "Ironside Surface"
    );
    free(text);
    return ironside_napi_make_int32(env, rc == 0 ? 0 : -1);
}

napi_value ironside_napi_sync_arkui_node_surface(napi_env env, napi_callback_info info) {
    (void)info;
    if (g_ironside_ohos_state.app == NULL ||
        !g_ironside_ohos_state.node_surface_active ||
        g_ironside_ohos_state.native_window == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    if (g_ironside_ohos_state.surface_width == 0 || g_ironside_ohos_state.surface_height == 0) {
        if (g_ironside_ohos_state.xcomponent_node != NULL) {
            ArkUI_IntSize layout_size = {0, 0};
            if (OH_ArkUI_NodeUtils_GetLayoutSize(
                    g_ironside_ohos_state.xcomponent_node,
                    &layout_size
                ) == 0) {
                if (layout_size.width > 0) {
                    g_ironside_ohos_state.surface_width = (uint32_t)layout_size.width;
                }
                if (layout_size.height > 0) {
                    g_ironside_ohos_state.surface_height = (uint32_t)layout_size.height;
                }
            }
        }
    }
    if (g_ironside_ohos_state.surface_width == 0 || g_ironside_ohos_state.surface_height == 0) {
        return ironside_napi_make_int32(env, -2);
    }
    if (!g_ironside_ohos_state.surface_attached) {
        g_ironside_ohos_state.node_attach_rc = ironside_napi_attach_cached_surface_if_ready();
        return ironside_napi_make_int32(
            env,
            g_ironside_ohos_state.node_attach_rc == 0 ? 0 : g_ironside_ohos_state.node_attach_rc
        );
    }
    if (g_ironside_ohos_state.applied_surface_width != g_ironside_ohos_state.surface_width ||
        g_ironside_ohos_state.applied_surface_height != g_ironside_ohos_state.surface_height) {
        float scale = g_ironside_ohos_state.scale_factor > 0.01f ? g_ironside_ohos_state.scale_factor : 1.0f;
        (void)ironside_app_resize(
            g_ironside_ohos_state.app,
            g_ironside_ohos_state.surface_width,
            g_ironside_ohos_state.surface_height,
            scale
        );
        g_ironside_ohos_state.applied_surface_width = g_ironside_ohos_state.surface_width;
        g_ironside_ohos_state.applied_surface_height = g_ironside_ohos_state.surface_height;
        (void)ironside_app_render_frame(g_ironside_ohos_state.app);
        return ironside_napi_make_int32(env, 1);
    }
    return ironside_napi_make_int32(env, 0);
}

napi_value ironside_napi_arkui_node_surface_ready(napi_env env, napi_callback_info info) {
    (void)info;
    bool ready = g_ironside_ohos_state.node_embedded &&
        g_ironside_ohos_state.node_surface_active &&
        g_ironside_ohos_state.native_window != NULL &&
        g_ironside_ohos_state.node_surface_created_count > 0;
    return ironside_napi_make_int32(env, ready ? 1 : 0);
}

napi_value ironside_napi_arkui_node_focus_events(napi_env env, napi_callback_info info) {
    (void)info;
    return ironside_napi_make_int32(env, (int32_t)g_ironside_ohos_state.node_focus_events);
}

napi_value ironside_napi_arkui_node_status(napi_env env, napi_callback_info info) {
    (void)info;
    int32_t clip = -1;
    int32_t focusable = -1;
    int32_t focus_on_touch = -1;
    if (g_ironside_ohos_state.node_api != NULL && g_ironside_ohos_state.xcomponent_node != NULL) {
        (void)ironside_napi_read_node_i32_attr(
            g_ironside_ohos_state.node_api,
            g_ironside_ohos_state.xcomponent_node,
            NODE_CLIP,
            &clip
        );
        (void)ironside_napi_read_node_i32_attr(
            g_ironside_ohos_state.node_api,
            g_ironside_ohos_state.xcomponent_node,
            NODE_FOCUSABLE,
            &focusable
        );
        (void)ironside_napi_read_node_i32_attr(
            g_ironside_ohos_state.node_api,
            g_ironside_ohos_state.xcomponent_node,
            NODE_FOCUS_ON_TOUCH,
            &focus_on_touch
        );
    }
    ArkUI_IntSize layout_size = {0, 0};
    if (g_ironside_ohos_state.xcomponent_node != NULL) {
        (void)OH_ArkUI_NodeUtils_GetLayoutSize(g_ironside_ohos_state.xcomponent_node, &layout_size);
    }
    char buffer[512];
    (void)snprintf(
        buffer,
        sizeof(buffer),
        "node=%d;holder=%d;callback=%d;added=%d;surface_active=%d;attach_rc=%d;"
        "created=%u;changed=%u;destroyed=%u;window=%d;width=%u;height=%u;"
        "layout=%dx%d;clip=%d;focusable=%d;focus_on_touch=%d;"
        "focus_events=%u;blur_events=%u;errors=%u;capi=1;api=%d;min_api=%d",
        g_ironside_ohos_state.node_embedded ? 1 : 0,
        ironside_napi_has_surface_holder() ? 1 : 0,
        ironside_napi_has_surface_callback() ? 1 : 0,
        g_ironside_ohos_state.node_added ? 1 : 0,
        g_ironside_ohos_state.node_surface_active ? 1 : 0,
        (int)g_ironside_ohos_state.node_attach_rc,
        (unsigned)g_ironside_ohos_state.node_surface_created_count,
        (unsigned)g_ironside_ohos_state.node_surface_changed_count,
        (unsigned)g_ironside_ohos_state.node_surface_destroyed_count,
        g_ironside_ohos_state.native_window != NULL ? 1 : 0,
        (unsigned)g_ironside_ohos_state.surface_width,
        (unsigned)g_ironside_ohos_state.surface_height,
        (int)layout_size.width,
        (int)layout_size.height,
        (int)clip,
        (int)focusable,
        (int)focus_on_touch,
        (unsigned)g_ironside_ohos_state.node_focus_events,
        (unsigned)g_ironside_ohos_state.node_blur_events,
        (unsigned)g_ironside_ohos_state.node_error_count,
        (int)ironside_napi_runtime_api_version(),
        (int)IRONSIDE_OHOS_ARKUI_MIN_API
    );
    napi_value out = NULL;
    if (napi_create_string_utf8(env, buffer, NAPI_AUTO_LENGTH, &out) != napi_ok) {
        return ironside_napi_make_undefined(env);
    }
    return out;
}
#else
napi_value ironside_napi_update_arkui_node_size(napi_env env, napi_callback_info info) {
    (void)info;
    return ironside_napi_make_int32(env, -10);
}

napi_value ironside_napi_set_arkui_node_accessibility_text(
    napi_env env,
    napi_callback_info info
) {
    (void)info;
    return ironside_napi_make_int32(env, -10);
}

napi_value ironside_napi_sync_arkui_node_surface(napi_env env, napi_callback_info info) {
    (void)info;
    return ironside_napi_make_int32(env, -10);
}

napi_value ironside_napi_arkui_node_surface_ready(napi_env env, napi_callback_info info) {
    (void)info;
    return ironside_napi_make_int32(env, 0);
}

napi_value ironside_napi_arkui_node_focus_events(napi_env env, napi_callback_info info) {
    (void)info;
    return ironside_napi_make_int32(env, 0);
}

napi_value ironside_napi_arkui_node_status(napi_env env, napi_callback_info info) {
    (void)info;
    char buffer[384];
    (void)snprintf(
        buffer,
        sizeof(buffer),
        "node=0;holder=0;callback=0;added=0;surface_active=0;attach_rc=%d;"
        "created=0;changed=0;destroyed=0;window=%d;width=%u;height=%u;"
        "layout=0x0;clip=-1;focusable=-1;focus_on_touch=-1;"
        "focus_events=0;blur_events=0;errors=0;capi=0;api=%d;min_api=%d",
        (int)g_ironside_ohos_state.node_attach_rc,
        g_ironside_ohos_state.native_window != NULL ? 1 : 0,
        (unsigned)g_ironside_ohos_state.surface_width,
        (unsigned)g_ironside_ohos_state.surface_height,
        (int)ironside_napi_runtime_api_version(),
        (int)IRONSIDE_OHOS_ARKUI_MIN_API
    );
    napi_value out = NULL;
    if (napi_create_string_utf8(env, buffer, NAPI_AUTO_LENGTH, &out) != napi_ok) {
        return ironside_napi_make_undefined(env);
    }
    return out;
}
#endif /* IRONSIDE_OHOS_ARKUI_CAPI */
