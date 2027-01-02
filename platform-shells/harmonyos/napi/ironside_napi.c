#include <stdlib.h>

#include "ironside_napi_state.h"

IronsideOhosState g_ironside_ohos_state = {
    .app = NULL,
    .native_window = NULL,
    .surface_width = 0,
    .surface_height = 0,
    .scale_factor = 1.0f,
    .redraw_tsfn = NULL,
    .surface_attached = false,
    .applied_surface_width = 0,
    .applied_surface_height = 0,
    .node_attach_rc = -99,
#if IRONSIDE_OHOS_ARKUI_CAPI
    .node_content = NULL,
    .container_node = NULL,
    .xcomponent_node = NULL,
    .node_api = NULL,
    .node_embedded = false,
    .node_added = false,
    .node_surface_active = false,
    .node_surface_created_count = 0,
    .node_surface_changed_count = 0,
    .node_surface_destroyed_count = 0,
    .node_focus_events = 0,
    .node_blur_events = 0,
    .node_error_count = 0,
#endif
};

int32_t ironside_napi_arkui_capi_compiled(void) {
    return IRONSIDE_OHOS_ARKUI_CAPI;
}

int32_t ironside_napi_runtime_api_version(void) {
#if IRONSIDE_OHOS_DEVICEINFO_NDK
    return (int32_t)OH_GetSdkApiVersion();
#else
    return 0;
#endif
}

int32_t ironside_napi_arkui_version_supported(int32_t api_version) {
#if IRONSIDE_OHOS_ARKUI_CAPI
    return api_version >= IRONSIDE_OHOS_ARKUI_MIN_API ? 1 : 0;
#else
    (void)api_version;
    return 0;
#endif
}

napi_value ironside_napi_make_int32(napi_env env, int32_t value) {
    napi_value out = NULL;
    (void)napi_create_int32(env, value, &out);
    return out;
}

napi_value ironside_napi_make_int64(napi_env env, int64_t value) {
    napi_value out = NULL;
    (void)napi_create_int64(env, value, &out);
    return out;
}

napi_value ironside_napi_make_double(napi_env env, double value) {
    napi_value out = NULL;
    (void)napi_create_double(env, value, &out);
    return out;
}

napi_value ironside_napi_make_undefined(napi_env env) {
    napi_value out = NULL;
    (void)napi_get_undefined(env, &out);
    return out;
}

IronsideAppHandle *ironside_napi_app_handle(void) {
    return g_ironside_ohos_state.app;
}

void ironside_napi_wake_redraw_js(void) {
    if (g_ironside_ohos_state.redraw_tsfn != NULL) {
        (void)napi_call_threadsafe_function(
            g_ironside_ohos_state.redraw_tsfn,
            NULL,
            napi_tsfn_nonblocking
        );
    }
}

char *ironside_napi_read_utf8_arg(napi_env env, napi_value val, size_t *out_len) {
    *out_len = 0;
    size_t required = 0;
    if (napi_get_value_string_utf8(env, val, NULL, 0, &required) != napi_ok) {
        return NULL;
    }
    char *buf = (char *)malloc(required + 1);
    if (buf == NULL) {
        return NULL;
    }
    size_t copied = 0;
    if (napi_get_value_string_utf8(env, val, buf, required + 1, &copied) != napi_ok) {
        free(buf);
        return NULL;
    }
    buf[copied] = '\0';
    *out_len = copied;
    return buf;
}

/* --- Threadsafe Callbacks (Deadlock-Free Worker -> ArkUI Main Thread) --- */

static void call_js_redraw_cb(napi_env env, napi_value js_cb, void *context, void *data) {
    (void)context;
    (void)data;
    if (env == NULL || js_cb == NULL) {
        return;
    }
    napi_value undefined = ironside_napi_make_undefined(env);
    napi_value result = NULL;
    (void)napi_call_function(env, undefined, js_cb, 0, NULL, &result);
}

static void call_js_haptic_cb(napi_env env, napi_value js_cb, void *context, void *data) {
    (void)context;
    if (env == NULL || js_cb == NULL) {
        return;
    }
    int32_t kind_code = (int32_t)(intptr_t)data;
    napi_value undefined = ironside_napi_make_undefined(env);
    napi_value arg = ironside_napi_make_int32(env, kind_code);
    napi_value result = NULL;
    (void)napi_call_function(env, undefined, js_cb, 1, &arg, &result);
}

static void ironside_napi_on_redraw(void *user_data) {
    napi_threadsafe_function tsfn = (napi_threadsafe_function)user_data;
    if (tsfn != NULL) {
        (void)napi_call_threadsafe_function(tsfn, NULL, napi_tsfn_nonblocking);
    }
}

static void ironside_napi_on_haptic(int32_t kind_code, void *user_data) {
    napi_threadsafe_function tsfn = (napi_threadsafe_function)user_data;
    if (tsfn != NULL) {
        (void)napi_call_threadsafe_function(
            tsfn,
            (void *)(intptr_t)kind_code,
            napi_tsfn_nonblocking
        );
    }
}

/*
 * Exact-once destructor invoked by Rust after `KernelSubscription` drops and all in-flight
 * callbacks return. Releases the N-API threadsafe function cleanly.
 */
static void ironside_napi_release_tsfn(void *user_data) {
    napi_threadsafe_function tsfn = (napi_threadsafe_function)user_data;
    if (tsfn != NULL) {
        (void)napi_release_threadsafe_function(tsfn, napi_tsfn_release);
    }
}

/* --- App Handle Lifecycle & Callback N-API Exports --- */

napi_value ironside_napi_install_app_handle(napi_env env, IronsideAppHandle *app) {
    if (app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    if (g_ironside_ohos_state.app != NULL) {
        ironside_napi_release_os_capability_handler(env);
        ironside_app_destroy(g_ironside_ohos_state.app);
        g_ironside_ohos_state.app = NULL;
    }
    g_ironside_ohos_state.app = app;
    (void)ironside_napi_attach_cached_surface_if_ready();
    return ironside_napi_make_int32(env, 0);
}

static napi_value napi_register_redraw_callback(napi_env env, napi_callback_info info) {
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    size_t argc = 1;
    napi_value argv[1] = {NULL};
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 1) {
        return ironside_napi_make_int32(env, -1);
    }
    napi_value resource_name = NULL;
    (void)napi_create_string_utf8(env, "IronsideRedrawWakeup", NAPI_AUTO_LENGTH, &resource_name);

    napi_threadsafe_function tsfn = NULL;
    if (napi_create_threadsafe_function(
            env,
            argv[0],
            NULL,
            resource_name,
            0,
            1,
            NULL,
            NULL,
            NULL,
            call_js_redraw_cb,
            &tsfn
        ) != napi_ok ||
        tsfn == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    int32_t rc = ironside_app_set_redraw_callback(
        g_ironside_ohos_state.app,
        ironside_napi_on_redraw,
        (void *)tsfn,
        ironside_napi_release_tsfn
    );
    if (rc != 0) {
        (void)napi_release_threadsafe_function(tsfn, napi_tsfn_release);
    } else {
        g_ironside_ohos_state.redraw_tsfn = tsfn;
    }
    return ironside_napi_make_int32(env, rc);
}

static napi_value napi_clear_redraw_callback(napi_env env, napi_callback_info info) {
    (void)info;
    g_ironside_ohos_state.redraw_tsfn = NULL;
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    return ironside_napi_make_int32(
        env,
        ironside_app_set_redraw_callback(g_ironside_ohos_state.app, NULL, NULL, NULL)
    );
}

static napi_value napi_register_haptic_callback(napi_env env, napi_callback_info info) {
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    size_t argc = 1;
    napi_value argv[1] = {NULL};
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 1) {
        return ironside_napi_make_int32(env, -1);
    }
    napi_value resource_name = NULL;
    (void)napi_create_string_utf8(env, "IronsideHapticFeedback", NAPI_AUTO_LENGTH, &resource_name);

    napi_threadsafe_function tsfn = NULL;
    if (napi_create_threadsafe_function(
            env,
            argv[0],
            NULL,
            resource_name,
            0,
            1,
            NULL,
            NULL,
            NULL,
            call_js_haptic_cb,
            &tsfn
        ) != napi_ok ||
        tsfn == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    int32_t rc = ironside_app_set_haptic_callback(
        g_ironside_ohos_state.app,
        ironside_napi_on_haptic,
        (void *)tsfn,
        ironside_napi_release_tsfn
    );
    if (rc != 0) {
        (void)napi_release_threadsafe_function(tsfn, napi_tsfn_release);
    }
    return ironside_napi_make_int32(env, rc);
}

static napi_value napi_clear_haptic_callback(napi_env env, napi_callback_info info) {
    (void)info;
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    return ironside_napi_make_int32(
        env,
        ironside_app_set_haptic_callback(g_ironside_ohos_state.app, NULL, NULL, NULL)
    );
}

static napi_value napi_destroy(napi_env env, napi_callback_info info) {
    (void)info;
    ironside_napi_teardown_arkui_node();
    ironside_napi_release_os_capability_handler(env);
    if (g_ironside_ohos_state.app != NULL) {
        ironside_app_destroy(g_ironside_ohos_state.app);
        g_ironside_ohos_state.app = NULL;
    }
    g_ironside_ohos_state.native_window = NULL;
    return ironside_napi_make_undefined(env);
}

static napi_value ironside_napi_init(napi_env env, napi_value exports) {
    /* Bind XComponent surface & touch callbacks when loaded as XComponent libraryname. */
    ironside_napi_bind_xcomponent_exports(env, exports);

    const napi_property_descriptor props[] = {
        {"registerOsCapabilityHandler", NULL, ironside_napi_register_os_capability_handler, NULL, NULL, NULL, napi_default, NULL},
        {"clearOsCapabilityHandler", NULL, ironside_napi_clear_os_capability_handler, NULL, NULL, NULL, napi_default, NULL},
        {"registerRedrawCallback", NULL, napi_register_redraw_callback, NULL, NULL, NULL, napi_default, NULL},
        {"clearRedrawCallback", NULL, napi_clear_redraw_callback, NULL, NULL, NULL, napi_default, NULL},
        {"registerHapticCallback", NULL, napi_register_haptic_callback, NULL, NULL, NULL, napi_default, NULL},
        {"clearHapticCallback", NULL, napi_clear_haptic_callback, NULL, NULL, NULL, napi_default, NULL},
        {"setDisplayScale", NULL, ironside_napi_set_display_scale, NULL, NULL, NULL, napi_default, NULL},
        {"resumeSurface", NULL, ironside_napi_resume_surface, NULL, NULL, NULL, napi_default, NULL},
        {"onBackground", NULL, ironside_napi_on_background, NULL, NULL, NULL, napi_default, NULL},
        {"onTouch", NULL, ironside_napi_on_touch, NULL, NULL, NULL, napi_default, NULL},
        {"onTouchAt", NULL, ironside_napi_on_touch_at, NULL, NULL, NULL, napi_default, NULL},
        {"onMultiTouch", NULL, ironside_napi_on_multi_touch, NULL, NULL, NULL, napi_default, NULL},
        {"setSafeAreaInsets", NULL, ironside_napi_set_safe_area_insets, NULL, NULL, NULL, napi_default, NULL},
        {"setSoftKeyboardHeight", NULL, ironside_napi_set_soft_keyboard_height, NULL, NULL, NULL, napi_default, NULL},
        {"softKeyboardVisible", NULL, ironside_napi_soft_keyboard_visible, NULL, NULL, NULL, napi_default, NULL},
        {"advanceTime", NULL, ironside_napi_advance_time, NULL, NULL, NULL, napi_default, NULL},
        {"nextDeadlineMs", NULL, ironside_napi_next_deadline_ms, NULL, NULL, NULL, napi_default, NULL},
        {"orientation", NULL, ironside_napi_orientation, NULL, NULL, NULL, napi_default, NULL},
        {"overscrollY", NULL, ironside_napi_overscroll_y, NULL, NULL, NULL, napi_default, NULL},
        {"syncAndRender", NULL, ironside_napi_sync_and_render, NULL, NULL, NULL, napi_default, NULL},
        {"destroy", NULL, napi_destroy, NULL, NULL, NULL, napi_default, NULL},
        {"attachArkUiNode", NULL, ironside_napi_attach_arkui_node, NULL, NULL, NULL, napi_default, NULL},
        {"detachArkUiNode", NULL, ironside_napi_detach_arkui_node, NULL, NULL, NULL, napi_default, NULL},
        {"updateArkUiNodeSize", NULL, ironside_napi_update_arkui_node_size, NULL, NULL, NULL, napi_default, NULL},
        {"setArkUiNodeAccessibilityText", NULL, ironside_napi_set_arkui_node_accessibility_text, NULL, NULL, NULL, napi_default, NULL},
        {"syncArkUiNodeSurface", NULL, ironside_napi_sync_arkui_node_surface, NULL, NULL, NULL, napi_default, NULL},
        {"arkUiNodeSurfaceReady", NULL, ironside_napi_arkui_node_surface_ready, NULL, NULL, NULL, napi_default, NULL},
        {"arkUiNodeFocusEvents", NULL, ironside_napi_arkui_node_focus_events, NULL, NULL, NULL, napi_default, NULL},
        {"arkUiNodeStatus", NULL, ironside_napi_arkui_node_status, NULL, NULL, NULL, napi_default, NULL},
    };
    (void)napi_define_properties(env, exports, sizeof(props) / sizeof(props[0]), props);
    ironside_napi_register_control_plane(env, exports);
    return exports;
}

static napi_module g_ironside_module = {
    .nm_version = 1,
    .nm_flags = 0,
    .nm_filename = NULL,
    .nm_register_func = ironside_napi_init,
    .nm_modname = "ironside_napi",
    .nm_priv = NULL,
    .reserved = {0},
};

__attribute__((constructor)) static void register_ironside_napi_module(void) {
    napi_module_register(&g_ironside_module);
}
