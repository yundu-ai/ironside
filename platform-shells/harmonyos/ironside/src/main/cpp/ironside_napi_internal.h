#ifndef IRONSIDE_NAPI_INTERNAL_H
#define IRONSIDE_NAPI_INTERNAL_H

#include <napi/native_api.h>
#include <stddef.h>
#include <stdint.h>

#include "IronsideBridge.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Minimum HarmonyOS SDK API version for ArkUI C-API SurfaceHolder embedding (API 19+). */
#define IRONSIDE_OHOS_ARKUI_MIN_API 19

IronsideAppHandle *ironside_napi_app_handle(void);
napi_value ironside_napi_install_app_handle(napi_env env, IronsideAppHandle *app);
napi_value ironside_napi_make_int32(napi_env env, int32_t value);
napi_value ironside_napi_make_int64(napi_env env, int64_t value);
napi_value ironside_napi_make_double(napi_env env, double value);
char *ironside_napi_read_utf8_arg(napi_env env, napi_value val, size_t *out_len);

/* Compile-time & runtime ArkUI C-API capability probes (ADR-0054). */
int32_t ironside_napi_arkui_capi_compiled(void);
int32_t ironside_napi_runtime_api_version(void);
int32_t ironside_napi_arkui_version_supported(int32_t api_version);

/* Auto-generated in `ironside_control_napi_gen.c` via `cargo run -p ironside-xtask -- bindgen`. */
void ironside_napi_register_control_plane(napi_env env, napi_value exports);

#ifdef __cplusplus
}
#endif

#endif /* IRONSIDE_NAPI_INTERNAL_H */
