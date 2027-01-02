#include <ace/xcomponent/native_interface_xcomponent.h>
#include <string.h>

#include "ironside_napi_state.h"

/* --- OH_NativeXComponent Surface & Touch Callbacks (sole XComponent header TU) --- */

static void on_surface_created_cb(OH_NativeXComponent *component, void *window) {
    if (component == NULL || window == NULL) {
        return;
    }
    uint64_t width = 0;
    uint64_t height = 0;
    if (OH_NativeXComponent_GetXComponentSize(component, window, &width, &height) ==
        OH_NATIVEXCOMPONENT_RESULT_SUCCESS) {
        g_ironside_ohos_state.surface_width = width > 0 ? (uint32_t)width : 1u;
        g_ironside_ohos_state.surface_height = height > 0 ? (uint32_t)height : 1u;
    }
    if (g_ironside_ohos_state.app != NULL &&
        g_ironside_ohos_state.native_window != NULL &&
        g_ironside_ohos_state.native_window != window) {
        (void)ironside_app_detach_surface(g_ironside_ohos_state.app);
    }
    g_ironside_ohos_state.native_window = window;
    (void)ironside_napi_attach_cached_surface_if_ready();
}

static void on_surface_changed_cb(OH_NativeXComponent *component, void *window) {
    if (component == NULL || window == NULL) {
        return;
    }
    uint64_t width = 0;
    uint64_t height = 0;
    if (OH_NativeXComponent_GetXComponentSize(component, window, &width, &height) ==
        OH_NATIVEXCOMPONENT_RESULT_SUCCESS) {
        g_ironside_ohos_state.surface_width = width > 0 ? (uint32_t)width : 1u;
        g_ironside_ohos_state.surface_height = height > 0 ? (uint32_t)height : 1u;
    }
    g_ironside_ohos_state.native_window = window;
    if (g_ironside_ohos_state.app != NULL) {
        float scale = g_ironside_ohos_state.scale_factor > 0.01f ? g_ironside_ohos_state.scale_factor : 1.0f;
        (void)ironside_app_resize(
            g_ironside_ohos_state.app,
            g_ironside_ohos_state.surface_width,
            g_ironside_ohos_state.surface_height,
            scale
        );
        (void)ironside_app_render_frame(g_ironside_ohos_state.app);
    }
}

static void on_surface_destroyed_cb(OH_NativeXComponent *component, void *window) {
    (void)component;
    (void)window;
    if (g_ironside_ohos_state.app != NULL) {
        (void)ironside_app_on_background(g_ironside_ohos_state.app);
    }
    g_ironside_ohos_state.native_window = NULL;
}

static void dispatch_touch_event_cb(OH_NativeXComponent *component, void *window) {
    if (component == NULL || window == NULL || g_ironside_ohos_state.app == NULL) {
        return;
    }
    OH_NativeXComponent_TouchEvent event;
    memset(&event, 0, sizeof(event));
    if (OH_NativeXComponent_GetTouchEvent(component, window, &event) !=
        OH_NATIVEXCOMPONENT_RESULT_SUCCESS) {
        return;
    }

    int32_t dirty = 0;
    uint64_t ts_ms = event.timeStamp > 0 ? (uint64_t)(event.timeStamp / 1000000LL) : 0u;
    if (event.numPoints <= 1u) {
        int32_t phase = ironside_napi_map_harmony_touch_type((int32_t)event.type);
        if (phase >= 0) {
            if (ironside_app_on_touch_at(g_ironside_ohos_state.app, phase, event.x, event.y, ts_ms) == 1) {
                dirty = 1;
            }
        }
    } else {
        uint32_t count = event.numPoints;
        if (count > OH_MAX_TOUCH_POINTS_NUMBER) {
            count = OH_MAX_TOUCH_POINTS_NUMBER;
        }
        for (uint32_t i = 0; i < count; ++i) {
            const OH_NativeXComponent_TouchPoint *pt = &event.touchPoints[i];
            int32_t phase = ironside_napi_map_harmony_touch_type((int32_t)pt->type);
            if (phase < 0) {
                continue;
            }
            uint64_t pt_ts = pt->timeStamp > 0 ? (uint64_t)(pt->timeStamp / 1000000LL) : ts_ms;
            if (ironside_app_on_multi_touch(
                    g_ironside_ohos_state.app,
                    (uint64_t)pt->id,
                    phase,
                    pt->x,
                    pt->y,
                    pt_ts
                ) == 1) {
                dirty = 1;
            }
        }
    }
    if (dirty) {
        (void)ironside_app_render_frame(g_ironside_ohos_state.app);
        ironside_napi_wake_redraw_js();
    }
}

static OH_NativeXComponent_Callback g_xcomponent_callbacks = {
    .OnSurfaceCreated = on_surface_created_cb,
    .OnSurfaceChanged = on_surface_changed_cb,
    .OnSurfaceDestroyed = on_surface_destroyed_cb,
    .DispatchTouchEvent = dispatch_touch_event_cb,
};

void ironside_napi_bind_xcomponent_exports(napi_env env, napi_value exports) {
    napi_value export_instance = NULL;
    if (napi_get_named_property(env, exports, OH_NATIVE_XCOMPONENT_OBJ, &export_instance) ==
            napi_ok &&
        export_instance != NULL) {
        OH_NativeXComponent *native_xcomponent = NULL;
        if (napi_unwrap(env, export_instance, (void **)&native_xcomponent) == napi_ok &&
            native_xcomponent != NULL) {
            (void)OH_NativeXComponent_RegisterCallback(native_xcomponent, &g_xcomponent_callbacks);
        }
    }
}

/* --- ArkUI C-API Node Embedding Lifecycle (NodeContent + XComponent node, API 19+) --- */
#if IRONSIDE_OHOS_ARKUI_CAPI

static OH_ArkUI_SurfaceHolder *g_surface_holder = NULL;
static OH_ArkUI_SurfaceCallback *g_surface_callback = NULL;

bool ironside_napi_has_surface_holder(void) {
    return g_surface_holder != NULL;
}

bool ironside_napi_has_surface_callback(void) {
    return g_surface_callback != NULL;
}

static void on_native_node_event(ArkUI_NodeEvent *event);

static void on_node_surface_created(OH_ArkUI_SurfaceHolder *surface_holder) {
    if (surface_holder == NULL) {
        g_ironside_ohos_state.node_error_count++;
        return;
    }
    g_ironside_ohos_state.node_surface_created_count++;
    OHNativeWindow *window = OH_ArkUI_XComponent_GetNativeWindow(surface_holder);
    if (window == NULL) {
        g_ironside_ohos_state.node_error_count++;
        return;
    }
    ArkUI_IntSize layout_size = {0, 0};
    if (g_ironside_ohos_state.xcomponent_node != NULL &&
        OH_ArkUI_NodeUtils_GetLayoutSize(g_ironside_ohos_state.xcomponent_node, &layout_size) == 0) {
        if (layout_size.width > 0) {
            g_ironside_ohos_state.surface_width = (uint32_t)layout_size.width;
        }
        if (layout_size.height > 0) {
            g_ironside_ohos_state.surface_height = (uint32_t)layout_size.height;
        }
    }
    void *window_ptr = (void *)window;
    if (g_ironside_ohos_state.app != NULL &&
        g_ironside_ohos_state.native_window != NULL &&
        g_ironside_ohos_state.native_window != window_ptr) {
        (void)ironside_app_detach_surface(g_ironside_ohos_state.app);
    }
    g_ironside_ohos_state.native_window = window_ptr;
    g_ironside_ohos_state.node_surface_active = true;
    g_ironside_ohos_state.surface_attached = false;
    g_ironside_ohos_state.applied_surface_width = 0;
    g_ironside_ohos_state.applied_surface_height = 0;
    ironside_napi_wake_redraw_js();
}

static void on_node_surface_changed(
    OH_ArkUI_SurfaceHolder *surface_holder,
    uint64_t width,
    uint64_t height
) {
    if (surface_holder == NULL) {
        return;
    }
    g_ironside_ohos_state.node_surface_changed_count++;
    if (width == 0 && height == 0 && g_ironside_ohos_state.xcomponent_node != NULL) {
        ArkUI_IntSize layout_size = {0, 0};
        if (OH_ArkUI_NodeUtils_GetLayoutSize(g_ironside_ohos_state.xcomponent_node, &layout_size) == 0) {
            if (layout_size.width > 0) {
                width = (uint64_t)layout_size.width;
            }
            if (layout_size.height > 0) {
                height = (uint64_t)layout_size.height;
            }
        }
    }
    if (width > 0) {
        g_ironside_ohos_state.surface_width = (uint32_t)width;
    }
    if (height > 0) {
        g_ironside_ohos_state.surface_height = (uint32_t)height;
    }
    OHNativeWindow *window = OH_ArkUI_XComponent_GetNativeWindow(surface_holder);
    if (window != NULL) {
        void *window_ptr = (void *)window;
        if (g_ironside_ohos_state.native_window != window_ptr) {
            g_ironside_ohos_state.surface_attached = false;
            g_ironside_ohos_state.applied_surface_width = 0;
            g_ironside_ohos_state.applied_surface_height = 0;
        }
        g_ironside_ohos_state.native_window = window_ptr;
    }
    if (g_ironside_ohos_state.app != NULL &&
        g_ironside_ohos_state.node_surface_active &&
        g_ironside_ohos_state.native_window != NULL) {
        ironside_napi_wake_redraw_js();
    }
}

static void on_node_surface_destroyed(OH_ArkUI_SurfaceHolder *surface_holder) {
    (void)surface_holder;
    g_ironside_ohos_state.node_surface_destroyed_count++;
    g_ironside_ohos_state.node_surface_active = false;
    g_ironside_ohos_state.surface_attached = false;
    g_ironside_ohos_state.applied_surface_width = 0;
    g_ironside_ohos_state.applied_surface_height = 0;
    if (g_ironside_ohos_state.app != NULL) {
        (void)ironside_app_on_background(g_ironside_ohos_state.app);
    }
    g_ironside_ohos_state.native_window = NULL;
}

static void on_native_node_event(ArkUI_NodeEvent *event) {
    if (event == NULL) {
        return;
    }
    ArkUI_NodeEventType event_type = OH_ArkUI_NodeEvent_GetEventType(event);
    if (event_type == NODE_ON_FOCUS) {
        g_ironside_ohos_state.node_focus_events++;
    } else if (event_type == NODE_ON_BLUR) {
        g_ironside_ohos_state.node_blur_events++;
    }
}

static void on_node_content_event(ArkUI_NodeContentEvent *event) {
    if (event == NULL) {
        return;
    }
    ArkUI_NodeContentEventType event_type = OH_ArkUI_NodeContentEvent_GetEventType(event);
    ArkUI_NodeContentHandle handle = OH_ArkUI_NodeContentEvent_GetNodeContentHandle(event);
    if (handle == NULL || g_ironside_ohos_state.container_node == NULL) {
        return;
    }
    if (event_type == NODE_CONTENT_EVENT_ON_ATTACH_TO_WINDOW) {
        if (!g_ironside_ohos_state.node_added &&
            OH_ArkUI_NodeContent_AddNode(handle, g_ironside_ohos_state.container_node) == 0) {
            g_ironside_ohos_state.node_added = true;
        } else if (!g_ironside_ohos_state.node_added) {
            g_ironside_ohos_state.node_error_count++;
        }
    } else if (event_type == NODE_CONTENT_EVENT_ON_DETACH_FROM_WINDOW) {
        if (g_ironside_ohos_state.node_added) {
            (void)OH_ArkUI_NodeContent_RemoveNode(handle, g_ironside_ohos_state.container_node);
            g_ironside_ohos_state.node_added = false;
        }
    }
}

void ironside_napi_teardown_arkui_node(void) {
    if (!g_ironside_ohos_state.node_embedded &&
        g_ironside_ohos_state.xcomponent_node == NULL &&
        g_surface_holder == NULL &&
        g_ironside_ohos_state.node_content == NULL) {
        return;
    }
    if (g_ironside_ohos_state.node_content != NULL) {
        (void)OH_ArkUI_NodeContent_RegisterCallback(g_ironside_ohos_state.node_content, NULL);
    }
    if (g_ironside_ohos_state.xcomponent_node != NULL && g_ironside_ohos_state.node_api != NULL) {
        (void)g_ironside_ohos_state.node_api->removeNodeEventReceiver(
            g_ironside_ohos_state.xcomponent_node,
            on_native_node_event
        );
        g_ironside_ohos_state.node_api->unregisterNodeEvent(
            g_ironside_ohos_state.xcomponent_node,
            NODE_ON_FOCUS
        );
        g_ironside_ohos_state.node_api->unregisterNodeEvent(
            g_ironside_ohos_state.xcomponent_node,
            NODE_ON_BLUR
        );
    }
    if (g_surface_holder != NULL && g_surface_callback != NULL) {
        (void)OH_ArkUI_SurfaceHolder_RemoveSurfaceCallback(g_surface_holder, g_surface_callback);
    }
    if (g_ironside_ohos_state.node_added &&
        g_ironside_ohos_state.node_content != NULL &&
        g_ironside_ohos_state.container_node != NULL) {
        (void)OH_ArkUI_NodeContent_RemoveNode(
            g_ironside_ohos_state.node_content,
            g_ironside_ohos_state.container_node
        );
        g_ironside_ohos_state.node_added = false;
    }
    if (g_surface_callback != NULL) {
        OH_ArkUI_SurfaceCallback_Dispose(g_surface_callback);
        g_surface_callback = NULL;
    }
    if (g_surface_holder != NULL) {
        OH_ArkUI_SurfaceHolder_Dispose(g_surface_holder);
        g_surface_holder = NULL;
    }
    if (g_ironside_ohos_state.container_node != NULL) {
        if (g_ironside_ohos_state.node_api != NULL) {
            g_ironside_ohos_state.node_api->disposeNode(g_ironside_ohos_state.container_node);
        }
        g_ironside_ohos_state.container_node = NULL;
    }
    g_ironside_ohos_state.xcomponent_node = NULL;
    if (g_ironside_ohos_state.app != NULL && g_ironside_ohos_state.native_window != NULL) {
        (void)ironside_app_on_background(g_ironside_ohos_state.app);
    }
    g_ironside_ohos_state.native_window = NULL;
    g_ironside_ohos_state.node_content = NULL;
    g_ironside_ohos_state.node_embedded = false;
    g_ironside_ohos_state.node_surface_active = false;
    g_ironside_ohos_state.surface_attached = false;
    g_ironside_ohos_state.applied_surface_width = 0;
    g_ironside_ohos_state.applied_surface_height = 0;
    g_ironside_ohos_state.surface_width = 0;
    g_ironside_ohos_state.surface_height = 0;
    g_ironside_ohos_state.node_surface_created_count = 0;
    g_ironside_ohos_state.node_surface_changed_count = 0;
    g_ironside_ohos_state.node_surface_destroyed_count = 0;
    g_ironside_ohos_state.node_focus_events = 0;
    g_ironside_ohos_state.node_blur_events = 0;
    g_ironside_ohos_state.node_error_count = 0;
}

napi_value ironside_napi_attach_arkui_node(napi_env env, napi_callback_info info) {
#if IRONSIDE_OHOS_DEVICEINFO_NDK
    if (ironside_napi_arkui_version_supported(ironside_napi_runtime_api_version()) == 0) {
        g_ironside_ohos_state.node_attach_rc = -9;
        return ironside_napi_make_int32(env, -9);
    }
#endif
    size_t argc = 1;
    napi_value argv[1] = {NULL};
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 1) {
        return ironside_napi_make_int32(env, -1);
    }
    if (g_ironside_ohos_state.xcomponent_node != NULL ||
        g_ironside_ohos_state.node_content != NULL) {
        ironside_napi_teardown_arkui_node();
    }
    ArkUI_NodeContentHandle content = NULL;
    if (OH_ArkUI_GetNodeContentFromNapiValue(env, argv[0], &content) != 0 || content == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    void *native_node_api = OH_ArkUI_QueryModuleInterfaceByName(
        ARKUI_NATIVE_NODE,
        "ArkUI_NativeNodeAPI_1"
    );
    if (native_node_api == NULL) {
        return ironside_napi_make_int32(env, -2);
    }
    ArkUI_NativeNodeAPI_1 *api = (ArkUI_NativeNodeAPI_1 *)native_node_api;
    ArkUI_NodeHandle container = api->createNode(ARKUI_NODE_COLUMN);
    if (container == NULL) {
        return ironside_napi_make_int32(env, -3);
    }
    ArkUI_NodeHandle node = api->createNode(ARKUI_NODE_XCOMPONENT);
    if (node == NULL) {
        api->disposeNode(container);
        return ironside_napi_make_int32(env, -3);
    }
    g_ironside_ohos_state.node_api = api;
    g_ironside_ohos_state.node_content = content;
    g_ironside_ohos_state.container_node = container;
    g_ironside_ohos_state.xcomponent_node = node;

    (void)ironside_napi_set_node_f32_attr(api, container, NODE_WIDTH_PERCENT, 1.0f);
    (void)ironside_napi_set_node_f32_attr(api, container, NODE_HEIGHT_PERCENT, 1.0f);
    (void)ironside_napi_set_node_i32_attr(api, container, NODE_CLIP, 1);
    (void)ironside_napi_set_node_string_attr(api, node, NODE_ID, "ironside_arkui_node");
    (void)ironside_napi_set_node_string_attr(api, node, NODE_XCOMPONENT_ID, "ironside_arkui_xcomponent");
    (void)ironside_napi_set_node_f32_attr(api, node, NODE_WIDTH_PERCENT, 1.0f);
    (void)ironside_napi_set_node_f32_attr(api, node, NODE_HEIGHT_PERCENT, 1.0f);
    (void)ironside_napi_set_node_i32_attr(api, node, NODE_CLIP, 1);
    (void)ironside_napi_set_node_i32_attr(api, node, NODE_FOCUSABLE, 1);
    (void)ironside_napi_set_node_i32_attr(api, node, NODE_FOCUS_ON_TOUCH, 1);
    (void)ironside_napi_set_node_string_attr(api, node, NODE_ACCESSIBILITY_TEXT, "Ironside ArkUI Node");
    (void)ironside_napi_set_node_string_attr(api, node, NODE_ACCESSIBILITY_DESCRIPTION, "Ironside surface");
    (void)ironside_napi_set_node_i32_attr(api, node, NODE_ACCESSIBILITY_MODE, ARKUI_ACCESSIBILITY_MODE_DISABLED);

    if (api->registerNodeEvent(node, NODE_ON_FOCUS, 0, NULL) != 0) {
        g_ironside_ohos_state.node_error_count++;
    }
    if (api->registerNodeEvent(node, NODE_ON_BLUR, 0, NULL) != 0) {
        g_ironside_ohos_state.node_error_count++;
    }
    (void)api->addNodeEventReceiver(node, on_native_node_event);

    OH_ArkUI_SurfaceHolder *holder = OH_ArkUI_SurfaceHolder_Create(node);
    if (holder == NULL) {
        g_ironside_ohos_state.node_error_count++;
        ironside_napi_teardown_arkui_node();
        return ironside_napi_make_int32(env, -4);
    }
    g_surface_holder = holder;
    OH_ArkUI_SurfaceCallback *callback = OH_ArkUI_SurfaceCallback_Create();
    if (callback == NULL) {
        g_ironside_ohos_state.node_error_count++;
        ironside_napi_teardown_arkui_node();
        return ironside_napi_make_int32(env, -5);
    }
    g_surface_callback = callback;
    OH_ArkUI_SurfaceCallback_SetSurfaceCreatedEvent(callback, on_node_surface_created);
    OH_ArkUI_SurfaceCallback_SetSurfaceChangedEvent(callback, on_node_surface_changed);
    OH_ArkUI_SurfaceCallback_SetSurfaceDestroyedEvent(callback, on_node_surface_destroyed);
    if (OH_ArkUI_SurfaceHolder_AddSurfaceCallback(holder, callback) != 0) {
        g_ironside_ohos_state.node_error_count++;
        ironside_napi_teardown_arkui_node();
        return ironside_napi_make_int32(env, -6);
    }
    if (api->addChild(container, node) != 0) {
        g_ironside_ohos_state.node_error_count++;
        ironside_napi_teardown_arkui_node();
        return ironside_napi_make_int32(env, -7);
    }
    if (OH_ArkUI_NodeContent_RegisterCallback(content, on_node_content_event) != 0) {
        g_ironside_ohos_state.node_error_count++;
        ironside_napi_teardown_arkui_node();
        return ironside_napi_make_int32(env, -8);
    }
    /* Defer AddNode to NODE_CONTENT_EVENT_ON_ATTACH_TO_WINDOW (official NDK contract). */
    g_ironside_ohos_state.node_embedded = true;
    return ironside_napi_make_int32(env, 0);
}

napi_value ironside_napi_detach_arkui_node(napi_env env, napi_callback_info info) {
    (void)info;
    ironside_napi_teardown_arkui_node();
    return ironside_napi_make_int32(env, 0);
}
#else
void ironside_napi_teardown_arkui_node(void) {}

napi_value ironside_napi_attach_arkui_node(napi_env env, napi_callback_info info) {
    (void)info;
    g_ironside_ohos_state.node_attach_rc = -10;
    return ironside_napi_make_int32(env, -10);
}

napi_value ironside_napi_detach_arkui_node(napi_env env, napi_callback_info info) {
    (void)info;
    return ironside_napi_make_int32(env, 0);
}
#endif /* IRONSIDE_OHOS_ARKUI_CAPI */
