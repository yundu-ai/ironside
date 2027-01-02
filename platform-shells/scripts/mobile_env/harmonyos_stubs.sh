# Offline HarmonyOS N-API & ArkUI C-API stub definitions and compile+link+probe checks.

write_and_verify_harmonyos_napi_stubs() {
  local tmp_dir="$1"

  cat > "$tmp_dir/ohos_stubs.c" <<'EOF'
#include <ace/xcomponent/native_interface_xcomponent.h>
#include <napi/native_api.h>
#include <stddef.h>

#include "ironside_napi_internal.h"

napi_status napi_create_int32(napi_env env, int32_t value, napi_value *result) {
    (void)env; (void)value; (void)result; return napi_ok;
}
napi_status napi_create_int64(napi_env env, int64_t value, napi_value *result) {
    (void)env; (void)value; (void)result; return napi_ok;
}
napi_status napi_create_double(napi_env env, double value, napi_value *result) {
    (void)env; (void)value; (void)result; return napi_ok;
}
napi_status napi_create_string_utf8(napi_env env, const char *str, size_t length, napi_value *result) {
    (void)env; (void)str; (void)length; (void)result; return napi_ok;
}
napi_status napi_create_object(napi_env env, napi_value *result) {
    (void)env; (void)result; return napi_ok;
}
napi_status napi_get_undefined(napi_env env, napi_value *result) {
    (void)env; (void)result; return napi_ok;
}
napi_status napi_get_null(napi_env env, napi_value *result) {
    (void)env; (void)result; return napi_ok;
}
napi_status napi_get_boolean(napi_env env, bool value, napi_value *result) {
    (void)env; (void)value; (void)result; return napi_ok;
}
napi_status napi_get_value_int32(napi_env env, napi_value value, int32_t *result) {
    (void)env; (void)value; (void)result; return napi_ok;
}
napi_status napi_get_value_int64(napi_env env, napi_value value, int64_t *result) {
    (void)env; (void)value; (void)result; return napi_ok;
}
napi_status napi_get_value_double(napi_env env, napi_value value, double *result) {
    (void)env; (void)value; (void)result; return napi_ok;
}
napi_status napi_get_value_bool(napi_env env, napi_value value, bool *result) {
    (void)env; (void)value; (void)result; return napi_ok;
}
napi_status napi_get_value_string_utf8(napi_env env, napi_value value, char *buf, size_t bufsize, size_t *result) {
    (void)env; (void)value; (void)buf; (void)bufsize; (void)result; return napi_ok;
}
napi_status napi_get_arraybuffer_info(napi_env env, napi_value arraybuffer, void **data, size_t *byte_length) {
    (void)env; (void)arraybuffer; (void)data; (void)byte_length; return napi_ok;
}
napi_status napi_get_cb_info(napi_env env, napi_callback_info cbinfo, size_t *argc, napi_value *argv, napi_value *this_arg, void **data) {
    (void)env; (void)cbinfo; (void)argc; (void)argv; (void)this_arg; (void)data; return napi_ok;
}
napi_status napi_call_function(napi_env env, napi_value recv, napi_value func, size_t argc, const napi_value *argv, napi_value *result) {
    (void)env; (void)recv; (void)func; (void)argc; (void)argv; (void)result; return napi_ok;
}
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
) {
    (void)env; (void)func; (void)async_resource; (void)async_resource_name;
    (void)max_queue_size; (void)initial_thread_count; (void)thread_finalize_data;
    (void)thread_finalize_cb; (void)context; (void)call_js_cb; (void)result;
    return napi_ok;
}
napi_status napi_call_threadsafe_function(napi_threadsafe_function func, void *data, napi_threadsafe_function_call_mode is_blocking) {
    (void)func; (void)data; (void)is_blocking; return napi_ok;
}
napi_status napi_release_threadsafe_function(napi_threadsafe_function func, napi_threadsafe_function_release_mode mode) {
    (void)func; (void)mode; return napi_ok;
}
napi_status napi_get_named_property(napi_env env, napi_value object, const char *utf8name, napi_value *result) {
    (void)env; (void)object; (void)utf8name; (void)result; return napi_ok;
}
napi_status napi_set_named_property(napi_env env, napi_value object, const char *utf8name, napi_value value) {
    (void)env; (void)object; (void)utf8name; (void)value; return napi_ok;
}
napi_status napi_unwrap(napi_env env, napi_value js_object, void **result) {
    (void)env; (void)js_object; (void)result; return napi_ok;
}
napi_status napi_define_properties(napi_env env, napi_value object, size_t property_count, const napi_property_descriptor *properties) {
    (void)env; (void)object; (void)property_count; (void)properties; return napi_ok;
}
napi_status napi_create_reference(napi_env env, napi_value value, uint32_t initial_refcount, napi_ref *result) {
    (void)env; (void)value; (void)initial_refcount; (void)result; return napi_ok;
}
napi_status napi_delete_reference(napi_env env, napi_ref ref) {
    (void)env; (void)ref; return napi_ok;
}
napi_status napi_get_reference_value(napi_env env, napi_ref ref, napi_value *result) {
    (void)env; (void)ref; (void)result; return napi_ok;
}
napi_status napi_open_handle_scope(napi_env env, napi_handle_scope *result) {
    (void)env; (void)result; return napi_ok;
}
napi_status napi_close_handle_scope(napi_env env, napi_handle_scope scope) {
    (void)env; (void)scope; return napi_ok;
}
napi_status napi_typeof(napi_env env, napi_value value, napi_valuetype *result) {
    (void)env; (void)value; (void)result; return napi_ok;
}
napi_status napi_is_exception_pending(napi_env env, bool *result) {
    (void)env; (void)result; return napi_ok;
}
napi_status napi_get_and_clear_last_exception(napi_env env, napi_value *result) {
    (void)env; (void)result; return napi_ok;
}
void napi_module_register(napi_module *mod) {
    (void)mod;
}
int32_t OH_NativeXComponent_GetXComponentSize(OH_NativeXComponent *component, const void *window, uint64_t *width, uint64_t *height) {
    (void)component; (void)window; (void)width; (void)height; return OH_NATIVEXCOMPONENT_RESULT_SUCCESS;
}
int32_t OH_NativeXComponent_GetXComponentOffset(OH_NativeXComponent *component, const void *window, double *x, double *y) {
    (void)component; (void)window; (void)x; (void)y; return OH_NATIVEXCOMPONENT_RESULT_SUCCESS;
}
int32_t OH_NativeXComponent_GetTouchEvent(OH_NativeXComponent *component, const void *window, OH_NativeXComponent_TouchEvent *touchEvent) {
    (void)component; (void)window; (void)touchEvent; return OH_NATIVEXCOMPONENT_RESULT_SUCCESS;
}
int32_t OH_NativeXComponent_RegisterCallback(OH_NativeXComponent *component, OH_NativeXComponent_Callback *callback) {
    (void)component; (void)callback; return OH_NATIVEXCOMPONENT_RESULT_SUCCESS;
}

int ironside_stub_verify_base_refs(void);

int ironside_stub_verify_base_refs(void) {
    IronsideAppHandle *(*volatile ref_app)(void) = ironside_napi_app_handle;
    napi_value (*volatile ref_install)(napi_env, IronsideAppHandle *) = ironside_napi_install_app_handle;
    napi_value (*volatile ref_i32)(napi_env, int32_t) = ironside_napi_make_int32;
    napi_value (*volatile ref_i64)(napi_env, int64_t) = ironside_napi_make_int64;
    napi_value (*volatile ref_f64)(napi_env, double) = ironside_napi_make_double;
    char *(*volatile ref_utf8)(napi_env, napi_value, size_t *) = ironside_napi_read_utf8_arg;
    void (*volatile ref_reg)(napi_env, napi_value) = ironside_napi_register_control_plane;
    return (ref_app != NULL && ref_install != NULL && ref_i32 != NULL &&
            ref_i64 != NULL && ref_f64 != NULL && ref_utf8 != NULL &&
            ref_reg != NULL)
        ? 1
        : 0;
}

#ifndef IRONSIDE_STUB_NO_MAIN
int main(void) {
    if (!ironside_stub_verify_base_refs()) {
        return 1;
    }
    if (ironside_napi_arkui_capi_compiled() != 0 ||
        ironside_napi_runtime_api_version() != 0 ||
        ironside_napi_arkui_version_supported(18) != 0 ||
        ironside_napi_arkui_version_supported(26) != 0) {
        return 2;
    }
    return 0;
}
#endif
EOF

  cat > "$tmp_dir/ohos_arkui_stubs.c" <<'EOF'
#include <ace/xcomponent/native_interface_xcomponent.h>
#include <arkui/native_interface.h>
#include <arkui/native_node.h>
#include <arkui/native_node_napi.h>
#include <deviceinfo.h>
#include <napi/native_api.h>
#include <stddef.h>

#include "ironside_napi_internal.h"

int OH_GetSdkApiVersion(void) {
    return 19;
}
void *OH_ArkUI_QueryModuleInterfaceByName(ArkUI_NativeAPIVariantKind type, const char *structName) {
    (void)type; (void)structName; return NULL;
}
int32_t OH_ArkUI_GetNodeContentFromNapiValue(napi_env env, napi_value value, ArkUI_NodeContentHandle *content) {
    (void)env; (void)value; (void)content; return 0;
}
ArkUI_NodeEventType OH_ArkUI_NodeEvent_GetEventType(ArkUI_NodeEvent *event) {
    (void)event; return NODE_ON_FOCUS;
}
int32_t OH_ArkUI_NodeContent_RegisterCallback(ArkUI_NodeContentHandle content, ArkUI_NodeContentCallback callback) {
    (void)content; (void)callback; return 0;
}
ArkUI_NodeContentEventType OH_ArkUI_NodeContentEvent_GetEventType(ArkUI_NodeContentEvent *event) {
    (void)event; return NODE_CONTENT_EVENT_ON_ATTACH_TO_WINDOW;
}
ArkUI_NodeContentHandle OH_ArkUI_NodeContentEvent_GetNodeContentHandle(ArkUI_NodeContentEvent *event) {
    (void)event; return NULL;
}
int32_t OH_ArkUI_NodeContent_AddNode(ArkUI_NodeContentHandle content, ArkUI_NodeHandle node) {
    (void)content; (void)node; return 0;
}
int32_t OH_ArkUI_NodeContent_RemoveNode(ArkUI_NodeContentHandle content, ArkUI_NodeHandle node) {
    (void)content; (void)node; return 0;
}
int32_t OH_ArkUI_NodeUtils_GetLayoutSize(ArkUI_NodeHandle node, ArkUI_IntSize *size) {
    (void)node; (void)size; return 0;
}
OH_ArkUI_SurfaceHolder *OH_ArkUI_SurfaceHolder_Create(ArkUI_NodeHandle node) {
    (void)node; return NULL;
}
void OH_ArkUI_SurfaceHolder_Dispose(OH_ArkUI_SurfaceHolder *surfaceHolder) {
    (void)surfaceHolder;
}
OH_ArkUI_SurfaceCallback *OH_ArkUI_SurfaceCallback_Create(void) {
    return NULL;
}
void OH_ArkUI_SurfaceCallback_Dispose(OH_ArkUI_SurfaceCallback *callback) {
    (void)callback;
}
void OH_ArkUI_SurfaceCallback_SetSurfaceCreatedEvent(
    OH_ArkUI_SurfaceCallback *callback,
    void (*onSurfaceCreated)(OH_ArkUI_SurfaceHolder *surfaceHolder)
) {
    (void)callback; (void)onSurfaceCreated;
}
void OH_ArkUI_SurfaceCallback_SetSurfaceChangedEvent(
    OH_ArkUI_SurfaceCallback *callback,
    void (*onSurfaceChanged)(OH_ArkUI_SurfaceHolder *surfaceHolder, uint64_t width, uint64_t height)
) {
    (void)callback; (void)onSurfaceChanged;
}
void OH_ArkUI_SurfaceCallback_SetSurfaceDestroyedEvent(
    OH_ArkUI_SurfaceCallback *callback,
    void (*onSurfaceDestroyed)(OH_ArkUI_SurfaceHolder *surfaceHolder)
) {
    (void)callback; (void)onSurfaceDestroyed;
}
int32_t OH_ArkUI_SurfaceHolder_AddSurfaceCallback(
    OH_ArkUI_SurfaceHolder *surfaceHolder,
    OH_ArkUI_SurfaceCallback *callback
) {
    (void)surfaceHolder; (void)callback; return 0;
}
int32_t OH_ArkUI_SurfaceHolder_RemoveSurfaceCallback(
    OH_ArkUI_SurfaceHolder *surfaceHolder,
    OH_ArkUI_SurfaceCallback *callback
) {
    (void)surfaceHolder; (void)callback; return 0;
}
OHNativeWindow *OH_ArkUI_XComponent_GetNativeWindow(OH_ArkUI_SurfaceHolder *surfaceHolder) {
    (void)surfaceHolder; return NULL;
}

extern int ironside_stub_verify_base_refs(void);

int main(void) {
    if (!ironside_stub_verify_base_refs()) {
        return 1;
    }
    if (ironside_napi_arkui_capi_compiled() != 1 ||
        ironside_napi_runtime_api_version() != 19 ||
        ironside_napi_arkui_version_supported(12) != 0 ||
        ironside_napi_arkui_version_supported(18) != 0 ||
        ironside_napi_arkui_version_supported(19) != 1 ||
        ironside_napi_arkui_version_supported(26) != 1) {
        return 3;
    }
    return 0;
}
EOF

  local ohos_napi_sources=(
    platform-shells/harmonyos/napi/ironside_napi.c
    platform-shells/harmonyos/napi/ironside_napi_os_cap.c
    platform-shells/harmonyos/napi/ironside_napi_surface.c
    platform-shells/harmonyos/napi/ironside_napi_arkui_node.c
    platform-shells/harmonyos/napi/ironside_napi_arkui_node_ops.c
    platform-shells/harmonyos/ironside/src/main/cpp/ironside_control_napi_gen.c
  )

  # HarmonyOS offline Mode 1: no ArkUI SDK headers (auto-detect + explicit IRONSIDE_OHOS_ARKUI_CAPI=0)
  if cc -std=c11 -Wall -Wextra -Werror \
    -I "$tmp_dir/ohos_inc" \
    -I platform-shells/ios \
    -I platform-shells/harmonyos/ironside/src/main/cpp \
    "${ohos_napi_sources[@]}" \
    "$tmp_dir/ffi_stubs.c" \
    "$tmp_dir/ohos_stubs.c" \
    -o "$tmp_dir/verify_harmonyos_napi_auto" \
    && "$tmp_dir/verify_harmonyos_napi_auto" \
    && cc -std=c11 -Wall -Wextra -Werror \
    -DIRONSIDE_OHOS_ARKUI_CAPI=0 \
    -DIRONSIDE_OHOS_DEVICEINFO_NDK=0 \
    -I "$tmp_dir/ohos_inc" \
    -I platform-shells/ios \
    -I platform-shells/harmonyos/ironside/src/main/cpp \
    "${ohos_napi_sources[@]}" \
    "$tmp_dir/ffi_stubs.c" \
    "$tmp_dir/ohos_stubs.c" \
    -o "$tmp_dir/verify_harmonyos_napi_compat" \
    && "$tmp_dir/verify_harmonyos_napi_compat"; then
    report_pass "C11 compile + link + probe: HarmonyOS N-API compat mode (auto + IRONSIDE_OHOS_ARKUI_CAPI=0, -std=c11 -Wall -Wextra -Werror)"
  else
    report_fail "C11 compile + link check failed: HarmonyOS N-API compat mode (IRONSIDE_OHOS_ARKUI_CAPI=0)"
  fi

  # HarmonyOS offline Mode 2: ArkUI C-API + DeviceInfo stub headers (auto-detect + explicit IRONSIDE_OHOS_ARKUI_CAPI=1)
  if cc -std=c11 -Wall -Wextra -Werror \
    -DIRONSIDE_STUB_NO_MAIN \
    -I "$tmp_dir/ohos_arkui_inc" \
    -I "$tmp_dir/ohos_inc" \
    -I platform-shells/ios \
    -I platform-shells/harmonyos/ironside/src/main/cpp \
    "${ohos_napi_sources[@]}" \
    "$tmp_dir/ffi_stubs.c" \
    "$tmp_dir/ohos_stubs.c" \
    "$tmp_dir/ohos_arkui_stubs.c" \
    -o "$tmp_dir/verify_harmonyos_napi_arkui_auto" \
    && "$tmp_dir/verify_harmonyos_napi_arkui_auto" \
    && cc -std=c11 -Wall -Wextra -Werror \
    -DIRONSIDE_OHOS_ARKUI_CAPI=1 \
    -DIRONSIDE_OHOS_DEVICEINFO_NDK=1 \
    -DIRONSIDE_STUB_NO_MAIN \
    -I "$tmp_dir/ohos_arkui_inc" \
    -I "$tmp_dir/ohos_inc" \
    -I platform-shells/ios \
    -I platform-shells/harmonyos/ironside/src/main/cpp \
    "${ohos_napi_sources[@]}" \
    "$tmp_dir/ffi_stubs.c" \
    "$tmp_dir/ohos_stubs.c" \
    "$tmp_dir/ohos_arkui_stubs.c" \
    -o "$tmp_dir/verify_harmonyos_napi_arkui" \
    && "$tmp_dir/verify_harmonyos_napi_arkui"; then
    report_pass "C11 compile + link + probe: HarmonyOS N-API ArkUI C-API stub mode (auto + IRONSIDE_OHOS_ARKUI_CAPI=1, runtime API >= 19 gate)"
  else
    report_fail "C11 compile + link check failed: HarmonyOS N-API ArkUI C-API stub mode (IRONSIDE_OHOS_ARKUI_CAPI=1)"
  fi
}
