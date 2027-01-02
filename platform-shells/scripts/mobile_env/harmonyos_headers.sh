# Offline HarmonyOS N-API & ArkUI C-API stub headers.

write_harmonyos_stub_headers() {
  local tmp_dir="$1"

  cat > "$tmp_dir/ohos_inc/napi/native_api.h" <<'EOF'
#ifndef IRONSIDE_STUB_NAPI_NATIVE_API_H
#define IRONSIDE_STUB_NAPI_NATIVE_API_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define NAPI_AUTO_LENGTH ((size_t)-1)

typedef struct napi_env__ *napi_env;
typedef struct napi_value__ *napi_value;
typedef struct napi_ref__ *napi_ref;
typedef struct napi_handle_scope__ *napi_handle_scope;
typedef struct napi_callback_info__ *napi_callback_info;
typedef struct napi_threadsafe_function__ *napi_threadsafe_function;

typedef enum {
    napi_undefined = 0,
    napi_null = 1,
    napi_boolean = 2,
    napi_number = 3,
    napi_string = 4,
    napi_symbol = 5,
    napi_object = 6,
    napi_function = 7,
    napi_external = 8
} napi_valuetype;

typedef enum {
    napi_ok = 0,
    napi_invalid_arg = 1
} napi_status;

typedef enum {
    napi_default = 0
} napi_property_attributes;

typedef enum {
    napi_tsfn_nonblocking = 0,
    napi_tsfn_blocking = 1
} napi_threadsafe_function_call_mode;

typedef enum {
    napi_tsfn_release = 0,
    napi_tsfn_abort = 1
} napi_threadsafe_function_release_mode;

typedef napi_value (*napi_callback)(napi_env env, napi_callback_info info);
typedef void (*napi_finalize)(napi_env env, void *finalize_data, void *finalize_hint);
typedef void (*napi_threadsafe_function_call_js)(napi_env env, napi_value js_callback, void *context, void *data);

typedef struct {
    const char *utf8name;
    napi_value name;
    napi_callback method;
    napi_callback getter;
    napi_callback setter;
    napi_value value;
    napi_property_attributes attributes;
    void *data;
} napi_property_descriptor;

typedef napi_value (*napi_addon_register_func)(napi_env env, napi_value exports);

typedef struct napi_module {
    int nm_version;
    unsigned int nm_flags;
    const char *nm_filename;
    napi_addon_register_func nm_register_func;
    const char *nm_modname;
    void *nm_priv;
    void *reserved[4];
} napi_module;

napi_status napi_create_int32(napi_env env, int32_t value, napi_value *result);
napi_status napi_create_int64(napi_env env, int64_t value, napi_value *result);
napi_status napi_create_double(napi_env env, double value, napi_value *result);
napi_status napi_create_string_utf8(napi_env env, const char *str, size_t length, napi_value *result);
napi_status napi_create_object(napi_env env, napi_value *result);
napi_status napi_get_undefined(napi_env env, napi_value *result);
napi_status napi_get_null(napi_env env, napi_value *result);
napi_status napi_get_boolean(napi_env env, bool value, napi_value *result);
napi_status napi_get_value_int32(napi_env env, napi_value value, int32_t *result);
napi_status napi_get_value_int64(napi_env env, napi_value value, int64_t *result);
napi_status napi_get_value_double(napi_env env, napi_value value, double *result);
napi_status napi_get_value_bool(napi_env env, napi_value value, bool *result);
napi_status napi_get_value_string_utf8(napi_env env, napi_value value, char *buf, size_t bufsize, size_t *result);
napi_status napi_get_arraybuffer_info(napi_env env, napi_value arraybuffer, void **data, size_t *byte_length);
napi_status napi_get_cb_info(napi_env env, napi_callback_info cbinfo, size_t *argc, napi_value *argv, napi_value *this_arg, void **data);
napi_status napi_call_function(napi_env env, napi_value recv, napi_value func, size_t argc, const napi_value *argv, napi_value *result);
napi_status napi_create_threadsafe_function(
    napi_env env,
    napi_value func,
    napi_value async_resource,
    napi_value async_resource_name,
    size_t max_queue_size,
    size_t initial_thread_count,
    void *thread_finalize_data,
    napi_finalize thread_finalize_cb,
    void *context,
    napi_threadsafe_function_call_js call_js_cb,
    napi_threadsafe_function *result
);
napi_status napi_call_threadsafe_function(napi_threadsafe_function func, void *data, napi_threadsafe_function_call_mode is_blocking);
napi_status napi_release_threadsafe_function(napi_threadsafe_function func, napi_threadsafe_function_release_mode mode);
napi_status napi_get_named_property(napi_env env, napi_value object, const char *utf8name, napi_value *result);
napi_status napi_set_named_property(napi_env env, napi_value object, const char *utf8name, napi_value value);
napi_status napi_unwrap(napi_env env, napi_value js_object, void **result);
napi_status napi_define_properties(napi_env env, napi_value object, size_t property_count, const napi_property_descriptor *properties);
napi_status napi_create_reference(napi_env env, napi_value value, uint32_t initial_refcount, napi_ref *result);
napi_status napi_delete_reference(napi_env env, napi_ref ref);
napi_status napi_get_reference_value(napi_env env, napi_ref ref, napi_value *result);
napi_status napi_open_handle_scope(napi_env env, napi_handle_scope *result);
napi_status napi_close_handle_scope(napi_env env, napi_handle_scope scope);
napi_status napi_typeof(napi_env env, napi_value value, napi_valuetype *result);
napi_status napi_is_exception_pending(napi_env env, bool *result);
napi_status napi_get_and_clear_last_exception(napi_env env, napi_value *result);
void napi_module_register(napi_module *mod);
#endif
EOF

  cat > "$tmp_dir/ohos_inc/ace/xcomponent/native_interface_xcomponent.h" <<'EOF'
#ifndef IRONSIDE_STUB_OH_NATIVE_XCOMPONENT_H
#define IRONSIDE_STUB_OH_NATIVE_XCOMPONENT_H
#include <stdbool.h>
#include <stdint.h>

#define OH_NATIVE_XCOMPONENT_OBJ "__NATIVE_XCOMPONENT_OBJ__"
#define OH_MAX_TOUCH_POINTS_NUMBER 10

enum {
    OH_NATIVEXCOMPONENT_RESULT_SUCCESS = 0
};

typedef struct OH_NativeXComponent OH_NativeXComponent;

typedef struct OH_NativeXComponent_TouchPoint {
    int32_t id;
    float screenX;
    float screenY;
    float x;
    float y;
    int32_t type;
    double size;
    float force;
    int64_t timeStamp;
    bool isPressed;
} OH_NativeXComponent_TouchPoint;

typedef struct OH_NativeXComponent_TouchEvent {
    int32_t id;
    float screenX;
    float screenY;
    float x;
    float y;
    int32_t type;
    double size;
    float force;
    int64_t deviceId;
    int64_t timeStamp;
    OH_NativeXComponent_TouchPoint touchPoints[OH_MAX_TOUCH_POINTS_NUMBER];
    uint32_t numPoints;
} OH_NativeXComponent_TouchEvent;

typedef struct OH_NativeXComponent_Callback {
    void (*OnSurfaceCreated)(OH_NativeXComponent *component, void *window);
    void (*OnSurfaceChanged)(OH_NativeXComponent *component, void *window);
    void (*OnSurfaceDestroyed)(OH_NativeXComponent *component, void *window);
    void (*DispatchTouchEvent)(OH_NativeXComponent *component, void *window);
} OH_NativeXComponent_Callback;

int32_t OH_NativeXComponent_GetXComponentSize(OH_NativeXComponent *component, const void *window, uint64_t *width, uint64_t *height);
int32_t OH_NativeXComponent_GetXComponentOffset(OH_NativeXComponent *component, const void *window, double *x, double *y);
int32_t OH_NativeXComponent_GetTouchEvent(OH_NativeXComponent *component, const void *window, OH_NativeXComponent_TouchEvent *touchEvent);
int32_t OH_NativeXComponent_RegisterCallback(OH_NativeXComponent *component, OH_NativeXComponent_Callback *callback);
#endif
EOF

  cat > "$tmp_dir/ohos_arkui_inc/deviceinfo.h" <<'EOF'
#ifndef IRONSIDE_STUB_DEVICEINFO_H
#define IRONSIDE_STUB_DEVICEINFO_H
int OH_GetSdkApiVersion(void);
#endif
EOF

  cat > "$tmp_dir/ohos_arkui_inc/multimedia/image_framework/image/pixelmap_native.h" <<'EOF'
#ifndef IRONSIDE_STUB_OH_PIXELMAP_NATIVE_H
#define IRONSIDE_STUB_OH_PIXELMAP_NATIVE_H
typedef struct OH_PixelmapNative OH_PixelmapNative;
#endif
EOF

  cat > "$tmp_dir/ohos_arkui_inc/arkui/native_interface.h" <<'EOF'
#ifndef IRONSIDE_STUB_ARKUI_NATIVE_INTERFACE_H
#define IRONSIDE_STUB_ARKUI_NATIVE_INTERFACE_H
#include <stdint.h>

typedef enum {
    ARKUI_NATIVE_NODE = 0
} ArkUI_NativeAPIVariantKind;

void *OH_ArkUI_QueryModuleInterfaceByName(ArkUI_NativeAPIVariantKind type, const char *structName);
#endif
EOF

  cat > "$tmp_dir/ohos_arkui_inc/arkui/native_node.h" <<'EOF'
#ifndef IRONSIDE_STUB_ARKUI_NATIVE_NODE_H
#define IRONSIDE_STUB_ARKUI_NATIVE_NODE_H
#include <stdint.h>

typedef struct ArkUI_NodeContent *ArkUI_NodeContentHandle;
typedef struct ArkUI_Node *ArkUI_NodeHandle;
typedef struct ArkUI_NodeEvent ArkUI_NodeEvent;
typedef struct ArkUI_NodeContentEvent ArkUI_NodeContentEvent;
typedef void (*ArkUI_NodeContentCallback)(ArkUI_NodeContentEvent *event);

typedef union {
    float f32;
    int32_t i32;
    uint32_t u32;
} ArkUI_NumberValue;

typedef struct {
    const ArkUI_NumberValue *value;
    int32_t size;
    const char *string;
    void *object;
} ArkUI_AttributeItem;

typedef struct {
    int32_t width;
    int32_t height;
} ArkUI_IntSize;

typedef enum {
    ARKUI_NODE_COLUMN = 1,
    ARKUI_NODE_XCOMPONENT = 2
} ArkUI_NodeType;

typedef enum {
    NODE_WIDTH = 0,
    NODE_HEIGHT,
    NODE_WIDTH_PERCENT,
    NODE_HEIGHT_PERCENT,
    NODE_CLIP,
    NODE_ID,
    NODE_XCOMPONENT_ID,
    NODE_FOCUSABLE,
    NODE_FOCUS_ON_TOUCH,
    NODE_ACCESSIBILITY_TEXT,
    NODE_ACCESSIBILITY_DESCRIPTION,
    NODE_ACCESSIBILITY_MODE
} ArkUI_NodeAttributeType;

typedef enum {
    ARKUI_ACCESSIBILITY_MODE_AUTO = 0,
    ARKUI_ACCESSIBILITY_MODE_ENABLED = 1,
    ARKUI_ACCESSIBILITY_MODE_DISABLED = 2,
    ARKUI_ACCESSIBILITY_MODE_DISABLED_FOR_DESCENDANTS = 3
} ArkUI_AccessibilityMode;

typedef enum {
    NODE_ON_FOCUS = 1,
    NODE_ON_BLUR = 2,
    NODE_ON_SIZE_CHANGE = 30
} ArkUI_NodeEventType;

typedef enum {
    NODE_CONTENT_EVENT_ON_ATTACH_TO_WINDOW = 0,
    NODE_CONTENT_EVENT_ON_DETACH_FROM_WINDOW = 1
} ArkUI_NodeContentEventType;

typedef struct {
    ArkUI_NodeHandle (*createNode)(ArkUI_NodeType type);
    void (*disposeNode)(ArkUI_NodeHandle node);
    int32_t (*addChild)(ArkUI_NodeHandle parent, ArkUI_NodeHandle child);
    int32_t (*setAttribute)(ArkUI_NodeHandle node, ArkUI_NodeAttributeType attribute, const ArkUI_AttributeItem *item);
    const ArkUI_AttributeItem *(*getAttribute)(ArkUI_NodeHandle node, ArkUI_NodeAttributeType attribute);
    int32_t (*registerNodeEvent)(ArkUI_NodeHandle node, ArkUI_NodeEventType eventType, int32_t targetId, void *userData);
    void (*unregisterNodeEvent)(ArkUI_NodeHandle node, ArkUI_NodeEventType eventType);
    int32_t (*addNodeEventReceiver)(ArkUI_NodeHandle node, void (*eventReceiver)(ArkUI_NodeEvent *event));
    int32_t (*removeNodeEventReceiver)(ArkUI_NodeHandle node, void (*eventReceiver)(ArkUI_NodeEvent *event));
} ArkUI_NativeNodeAPI_1;

ArkUI_NodeEventType OH_ArkUI_NodeEvent_GetEventType(ArkUI_NodeEvent *event);
int32_t OH_ArkUI_NodeContent_RegisterCallback(ArkUI_NodeContentHandle content, ArkUI_NodeContentCallback callback);
ArkUI_NodeContentEventType OH_ArkUI_NodeContentEvent_GetEventType(ArkUI_NodeContentEvent *event);
ArkUI_NodeContentHandle OH_ArkUI_NodeContentEvent_GetNodeContentHandle(ArkUI_NodeContentEvent *event);
int32_t OH_ArkUI_NodeContent_AddNode(ArkUI_NodeContentHandle content, ArkUI_NodeHandle node);
int32_t OH_ArkUI_NodeContent_RemoveNode(ArkUI_NodeContentHandle content, ArkUI_NodeHandle node);
int32_t OH_ArkUI_NodeUtils_GetLayoutSize(ArkUI_NodeHandle node, ArkUI_IntSize *size);
#endif
EOF

  cat > "$tmp_dir/ohos_arkui_inc/arkui/native_node_napi.h" <<'EOF'
#ifndef IRONSIDE_STUB_ARKUI_NATIVE_NODE_NAPI_H
#define IRONSIDE_STUB_ARKUI_NATIVE_NODE_NAPI_H
#include <arkui/native_node.h>
#include <napi/native_api.h>

int32_t OH_ArkUI_GetNodeContentFromNapiValue(napi_env env, napi_value value, ArkUI_NodeContentHandle *content);
#endif
EOF

  cat > "$tmp_dir/ohos_arkui_inc/ace/xcomponent/native_interface_xcomponent.h" <<'EOF'
#ifndef IRONSIDE_STUB_OH_NATIVE_XCOMPONENT_ARKUI_H
#define IRONSIDE_STUB_OH_NATIVE_XCOMPONENT_ARKUI_H
#include <arkui/native_node.h>
#include <stdbool.h>
#include <stdint.h>

#define OH_NATIVE_XCOMPONENT_OBJ "__NATIVE_XCOMPONENT_OBJ__"
#define OH_MAX_TOUCH_POINTS_NUMBER 10

enum {
    OH_NATIVEXCOMPONENT_RESULT_SUCCESS = 0
};

typedef struct OH_NativeXComponent OH_NativeXComponent;
typedef struct NativeWindow OHNativeWindow;
typedef struct OH_ArkUI_SurfaceHolder OH_ArkUI_SurfaceHolder;
typedef struct OH_ArkUI_SurfaceCallback OH_ArkUI_SurfaceCallback;

typedef struct OH_NativeXComponent_TouchPoint {
    int32_t id;
    float screenX;
    float screenY;
    float x;
    float y;
    int32_t type;
    double size;
    float force;
    int64_t timeStamp;
    bool isPressed;
} OH_NativeXComponent_TouchPoint;

typedef struct OH_NativeXComponent_TouchEvent {
    int32_t id;
    float screenX;
    float screenY;
    float x;
    float y;
    int32_t type;
    double size;
    float force;
    int64_t deviceId;
    int64_t timeStamp;
    OH_NativeXComponent_TouchPoint touchPoints[OH_MAX_TOUCH_POINTS_NUMBER];
    uint32_t numPoints;
} OH_NativeXComponent_TouchEvent;

typedef struct OH_NativeXComponent_Callback {
    void (*OnSurfaceCreated)(OH_NativeXComponent *component, void *window);
    void (*OnSurfaceChanged)(OH_NativeXComponent *component, void *window);
    void (*OnSurfaceDestroyed)(OH_NativeXComponent *component, void *window);
    void (*DispatchTouchEvent)(OH_NativeXComponent *component, void *window);
} OH_NativeXComponent_Callback;

int32_t OH_NativeXComponent_GetXComponentSize(OH_NativeXComponent *component, const void *window, uint64_t *width, uint64_t *height);
int32_t OH_NativeXComponent_GetXComponentOffset(OH_NativeXComponent *component, const void *window, double *x, double *y);
int32_t OH_NativeXComponent_GetTouchEvent(OH_NativeXComponent *component, const void *window, OH_NativeXComponent_TouchEvent *touchEvent);
int32_t OH_NativeXComponent_RegisterCallback(OH_NativeXComponent *component, OH_NativeXComponent_Callback *callback);

OH_ArkUI_SurfaceHolder *OH_ArkUI_SurfaceHolder_Create(ArkUI_NodeHandle node);
void OH_ArkUI_SurfaceHolder_Dispose(OH_ArkUI_SurfaceHolder *surfaceHolder);
OH_ArkUI_SurfaceCallback *OH_ArkUI_SurfaceCallback_Create(void);
void OH_ArkUI_SurfaceCallback_Dispose(OH_ArkUI_SurfaceCallback *callback);
void OH_ArkUI_SurfaceCallback_SetSurfaceCreatedEvent(
    OH_ArkUI_SurfaceCallback *callback,
    void (*onSurfaceCreated)(OH_ArkUI_SurfaceHolder *surfaceHolder)
);
void OH_ArkUI_SurfaceCallback_SetSurfaceChangedEvent(
    OH_ArkUI_SurfaceCallback *callback,
    void (*onSurfaceChanged)(OH_ArkUI_SurfaceHolder *surfaceHolder, uint64_t width, uint64_t height)
);
void OH_ArkUI_SurfaceCallback_SetSurfaceDestroyedEvent(
    OH_ArkUI_SurfaceCallback *callback,
    void (*onSurfaceDestroyed)(OH_ArkUI_SurfaceHolder *surfaceHolder)
);
int32_t OH_ArkUI_SurfaceHolder_AddSurfaceCallback(
    OH_ArkUI_SurfaceHolder *surfaceHolder,
    OH_ArkUI_SurfaceCallback *callback
);
int32_t OH_ArkUI_SurfaceHolder_RemoveSurfaceCallback(
    OH_ArkUI_SurfaceHolder *surfaceHolder,
    OH_ArkUI_SurfaceCallback *callback
);
OHNativeWindow *OH_ArkUI_XComponent_GetNativeWindow(OH_ArkUI_SurfaceHolder *surfaceHolder);
#endif
EOF
}
