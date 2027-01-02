#include "ironside_napi_state.h"

int32_t ironside_napi_map_harmony_touch_type(int32_t touch_type) {
    switch (touch_type) {
        case 0: /* TouchType.Down / OH_NATIVEXCOMPONENT_DOWN */
            return 0;
        case 2: /* TouchType.Move / OH_NATIVEXCOMPONENT_MOVE */
            return 1;
        case 1: /* TouchType.Up / OH_NATIVEXCOMPONENT_UP */
            return 2;
        case 3: /* TouchType.Cancel / OH_NATIVEXCOMPONENT_CANCEL */
            return 3;
        default:
            return -1;
    }
}

void ironside_napi_prime_surface_frame(void) {
    if (g_ironside_ohos_state.app == NULL) {
        return;
    }
    uint32_t pw = g_ironside_ohos_state.surface_width > 0 ? g_ironside_ohos_state.surface_width : 1u;
    uint32_t ph = g_ironside_ohos_state.surface_height > 0 ? g_ironside_ohos_state.surface_height : 1u;
    float scale = g_ironside_ohos_state.scale_factor > 0.01f ? g_ironside_ohos_state.scale_factor : 1.0f;
    (void)ironside_app_resize(g_ironside_ohos_state.app, pw, ph, scale);
    (void)ironside_app_render_frame(g_ironside_ohos_state.app);
}

int32_t ironside_napi_attach_cached_surface_if_ready(void) {
    if (g_ironside_ohos_state.app == NULL || g_ironside_ohos_state.native_window == NULL) {
        return -1;
    }
    uint32_t pw = g_ironside_ohos_state.surface_width > 0 ? g_ironside_ohos_state.surface_width : 1u;
    uint32_t ph = g_ironside_ohos_state.surface_height > 0 ? g_ironside_ohos_state.surface_height : 1u;
    float scale = g_ironside_ohos_state.scale_factor > 0.01f ? g_ironside_ohos_state.scale_factor : 1.0f;
    int32_t state = ironside_app_state(g_ironside_ohos_state.app);
    int32_t rc = (state == 3)
        ? ironside_app_resume_native_surface(
              g_ironside_ohos_state.app,
              g_ironside_ohos_state.native_window,
              pw,
              ph,
              scale
          )
        : ironside_app_attach_native_surface(
              g_ironside_ohos_state.app,
              g_ironside_ohos_state.native_window,
              pw,
              ph,
              scale
          );
    g_ironside_ohos_state.surface_attached = (rc == 0);
    if (rc == 0) {
        g_ironside_ohos_state.applied_surface_width = pw;
        g_ironside_ohos_state.applied_surface_height = ph;
        ironside_napi_prime_surface_frame();
    }
    return rc;
}

/* --- Surface, Input, Viewport & Frame Loop N-API Exports --- */

napi_value ironside_napi_set_display_scale(napi_env env, napi_callback_info info) {
    size_t argc = 1;
    napi_value argv[1] = {NULL};
    double scale = 1.0;
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 1 ||
        napi_get_value_double(env, argv[0], &scale) != napi_ok) {
        return ironside_napi_make_int32(env, -1);
    }
    if (scale > 0.01) {
        g_ironside_ohos_state.scale_factor = (float)scale;
    }
    return ironside_napi_make_int32(env, 0);
}

napi_value ironside_napi_resume_surface(napi_env env, napi_callback_info info) {
    (void)info;
    if (g_ironside_ohos_state.app == NULL || g_ironside_ohos_state.native_window == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    uint32_t pw = g_ironside_ohos_state.surface_width > 0 ? g_ironside_ohos_state.surface_width : 1u;
    uint32_t ph = g_ironside_ohos_state.surface_height > 0 ? g_ironside_ohos_state.surface_height : 1u;
    float scale = g_ironside_ohos_state.scale_factor > 0.01f ? g_ironside_ohos_state.scale_factor : 1.0f;
    int32_t rc = ironside_app_resume_native_surface(
        g_ironside_ohos_state.app,
        g_ironside_ohos_state.native_window,
        pw,
        ph,
        scale
    );
    if (rc == 0) {
        ironside_napi_prime_surface_frame();
    }
    return ironside_napi_make_int32(env, rc);
}

napi_value ironside_napi_on_background(napi_env env, napi_callback_info info) {
    (void)info;
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    return ironside_napi_make_int32(env, ironside_app_on_background(g_ironside_ohos_state.app));
}

napi_value ironside_napi_on_touch(napi_env env, napi_callback_info info) {
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    size_t argc = 3;
    napi_value argv[3] = {NULL};
    int32_t touch_type = 0;
    double x = 0.0;
    double y = 0.0;
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 3 ||
        napi_get_value_int32(env, argv[0], &touch_type) != napi_ok ||
        napi_get_value_double(env, argv[1], &x) != napi_ok ||
        napi_get_value_double(env, argv[2], &y) != napi_ok) {
        return ironside_napi_make_int32(env, -1);
    }
    int32_t phase = ironside_napi_map_harmony_touch_type(touch_type);
    if (phase < 0) {
        return ironside_napi_make_int32(env, 0);
    }
    return ironside_napi_make_int32(
        env,
        ironside_app_on_touch(g_ironside_ohos_state.app, phase, (float)x, (float)y)
    );
}

napi_value ironside_napi_on_touch_at(napi_env env, napi_callback_info info) {
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    size_t argc = 4;
    napi_value argv[4] = {NULL};
    int32_t touch_type = 0;
    double x = 0.0;
    double y = 0.0;
    int64_t ts_ms = 0;
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 4 ||
        napi_get_value_int32(env, argv[0], &touch_type) != napi_ok ||
        napi_get_value_double(env, argv[1], &x) != napi_ok ||
        napi_get_value_double(env, argv[2], &y) != napi_ok ||
        napi_get_value_int64(env, argv[3], &ts_ms) != napi_ok) {
        return ironside_napi_make_int32(env, -1);
    }
    int32_t phase = ironside_napi_map_harmony_touch_type(touch_type);
    if (phase < 0) {
        return ironside_napi_make_int32(env, 0);
    }
    uint64_t ts = ts_ms > 0 ? (uint64_t)ts_ms : 0u;
    return ironside_napi_make_int32(
        env,
        ironside_app_on_touch_at(g_ironside_ohos_state.app, phase, (float)x, (float)y, ts)
    );
}

napi_value ironside_napi_on_multi_touch(napi_env env, napi_callback_info info) {
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    size_t argc = 5;
    napi_value argv[5] = {NULL};
    int64_t pointer_id = 0;
    int32_t touch_type = 0;
    double x = 0.0;
    double y = 0.0;
    int64_t ts_ms = 0;
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 5 ||
        napi_get_value_int64(env, argv[0], &pointer_id) != napi_ok ||
        napi_get_value_int32(env, argv[1], &touch_type) != napi_ok ||
        napi_get_value_double(env, argv[2], &x) != napi_ok ||
        napi_get_value_double(env, argv[3], &y) != napi_ok ||
        napi_get_value_int64(env, argv[4], &ts_ms) != napi_ok) {
        return ironside_napi_make_int32(env, -1);
    }
    int32_t phase = ironside_napi_map_harmony_touch_type(touch_type);
    if (phase < 0) {
        return ironside_napi_make_int32(env, 0);
    }
    uint64_t pid = pointer_id >= 0 ? (uint64_t)pointer_id : 0u;
    uint64_t ts = ts_ms > 0 ? (uint64_t)ts_ms : 0u;
    return ironside_napi_make_int32(
        env,
        ironside_app_on_multi_touch(g_ironside_ohos_state.app, pid, phase, (float)x, (float)y, ts)
    );
}

napi_value ironside_napi_set_safe_area_insets(napi_env env, napi_callback_info info) {
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    size_t argc = 4;
    napi_value argv[4] = {NULL};
    double top = 0.0;
    double right = 0.0;
    double bottom = 0.0;
    double left = 0.0;
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 4 ||
        napi_get_value_double(env, argv[0], &top) != napi_ok ||
        napi_get_value_double(env, argv[1], &right) != napi_ok ||
        napi_get_value_double(env, argv[2], &bottom) != napi_ok ||
        napi_get_value_double(env, argv[3], &left) != napi_ok) {
        return ironside_napi_make_int32(env, -1);
    }
    return ironside_napi_make_int32(
        env,
        ironside_app_set_safe_area_insets(
            g_ironside_ohos_state.app,
            (float)top,
            (float)right,
            (float)bottom,
            (float)left
        )
    );
}

napi_value ironside_napi_set_soft_keyboard_height(napi_env env, napi_callback_info info) {
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_double(env, -1.0);
    }
    size_t argc = 1;
    napi_value argv[1] = {NULL};
    double logical_height = 0.0;
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 1 ||
        napi_get_value_double(env, argv[0], &logical_height) != napi_ok) {
        return ironside_napi_make_double(env, -1.0);
    }
    float offset = ironside_app_set_soft_keyboard_height(g_ironside_ohos_state.app, (float)logical_height);
    return ironside_napi_make_double(env, (double)offset);
}

napi_value ironside_napi_soft_keyboard_visible(napi_env env, napi_callback_info info) {
    (void)info;
    napi_value out = NULL;
    bool visible = g_ironside_ohos_state.app != NULL &&
        ironside_app_soft_keyboard_visible(g_ironside_ohos_state.app) == 1;
    (void)napi_get_boolean(env, visible, &out);
    return out;
}

napi_value ironside_napi_advance_time(napi_env env, napi_callback_info info) {
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    size_t argc = 1;
    napi_value argv[1] = {NULL};
    int64_t now_ms = 0;
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 1 ||
        napi_get_value_int64(env, argv[0], &now_ms) != napi_ok) {
        return ironside_napi_make_int32(env, -1);
    }
    uint64_t ts = now_ms > 0 ? (uint64_t)now_ms : 0u;
    return ironside_napi_make_int32(env, ironside_app_advance_time(g_ironside_ohos_state.app, ts));
}

napi_value ironside_napi_next_deadline_ms(napi_env env, napi_callback_info info) {
    (void)info;
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int64(env, -1);
    }
    return ironside_napi_make_int64(env, ironside_app_next_deadline_ms(g_ironside_ohos_state.app));
}

napi_value ironside_napi_orientation(napi_env env, napi_callback_info info) {
    (void)info;
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    return ironside_napi_make_int32(env, ironside_app_orientation(g_ironside_ohos_state.app));
}

napi_value ironside_napi_overscroll_y(napi_env env, napi_callback_info info) {
    (void)info;
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_double(env, 0.0);
    }
    return ironside_napi_make_double(env, (double)ironside_app_overscroll_y(g_ironside_ohos_state.app));
}

napi_value ironside_napi_sync_and_render(napi_env env, napi_callback_info info) {
    (void)info;
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    (void)ironside_app_sync_kernel(g_ironside_ohos_state.app);
    return ironside_napi_make_int32(env, ironside_app_render_frame(g_ironside_ohos_state.app));
}
