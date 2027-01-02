#include <pthread.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "ironside_napi_state.h"

#define IRONSIDE_OHOS_OS_CAP_TIMEOUT_SEC 5

typedef struct IronsideOhosOsCapCtx {
    napi_env js_env;
    napi_ref js_cb_ref;
    napi_threadsafe_function tsfn;
    pthread_t js_thread;
} IronsideOhosOsCapCtx;

typedef struct IronsideOhosOsCapCall {
    pthread_mutex_t mu;
    pthread_cond_t cv;
    uint8_t *req_copy;
    size_t req_len;
    char *resp_json;
    bool done;
    bool abandoned;
} IronsideOhosOsCapCall;

static pthread_mutex_t g_os_cap_lock = PTHREAD_MUTEX_INITIALIZER;
static IronsideOhosOsCapCtx *g_os_cap_ctx = NULL;

static char *dup_cstr(const char *src) {
    if (src == NULL) {
        return NULL;
    }
    size_t len = strlen(src);
    char *copy = (char *)malloc(len + 1u);
    if (copy == NULL) {
        return NULL;
    }
    memcpy(copy, src, len + 1u);
    return copy;
}

static void ironside_napi_free_host_string(char *ptr) {
    free(ptr);
}

static void destroy_os_cap_call(IronsideOhosOsCapCall *call) {
    if (call == NULL) {
        return;
    }
    free(call->req_copy);
    (void)pthread_cond_destroy(&call->cv);
    (void)pthread_mutex_destroy(&call->mu);
    free(call);
}

static void cleanup_os_cap_ctx(napi_env env, IronsideOhosOsCapCtx *ctx) {
    if (ctx == NULL) {
        return;
    }
    if (env != NULL && ctx->js_cb_ref != NULL) {
        (void)napi_delete_reference(env, ctx->js_cb_ref);
        ctx->js_cb_ref = NULL;
    }
    if (ctx->tsfn != NULL) {
        (void)napi_release_threadsafe_function(ctx->tsfn, napi_tsfn_release);
        ctx->tsfn = NULL;
    }
    free(ctx);
}

static char *invoke_js_os_cap(
    napi_env env,
    napi_value js_cb,
    const uint8_t *req_ptr,
    size_t req_len
) {
    if (env == NULL || js_cb == NULL) {
        return NULL;
    }
    napi_handle_scope scope = NULL;
    if (napi_open_handle_scope(env, &scope) != napi_ok || scope == NULL) {
        return NULL;
    }

    napi_value js_req = NULL;
    const char *raw_req = (req_ptr != NULL && req_len > 0) ? (const char *)req_ptr : "";
    if (napi_create_string_utf8(env, raw_req, req_len, &js_req) != napi_ok || js_req == NULL) {
        (void)napi_close_handle_scope(env, scope);
        return dup_cstr(
            "{\"ok\":false,\"code\":\"internal\",\"error\":\"failed to encode N-API capability request\"}"
        );
    }

    napi_value undefined = ironside_napi_make_undefined(env);
    napi_value js_resp = NULL;
    napi_status call_st = napi_call_function(env, undefined, js_cb, 1, &js_req, &js_resp);

    bool pending = false;
    if (napi_is_exception_pending(env, &pending) == napi_ok && pending) {
        napi_value exc = NULL;
        (void)napi_get_and_clear_last_exception(env, &exc);
        (void)napi_close_handle_scope(env, scope);
        return dup_cstr(
            "{\"ok\":false,\"code\":\"internal\",\"error\":\"harmonyos os capability handler threw exception\"}"
        );
    }
    if (call_st != napi_ok || js_resp == NULL) {
        (void)napi_close_handle_scope(env, scope);
        return NULL;
    }

    napi_valuetype resp_type = napi_undefined;
    if (napi_typeof(env, js_resp, &resp_type) != napi_ok || resp_type != napi_string) {
        (void)napi_close_handle_scope(env, scope);
        return NULL;
    }

    size_t resp_len = 0;
    char *resp_utf8 = ironside_napi_read_utf8_arg(env, js_resp, &resp_len);
    (void)resp_len;
    (void)napi_close_handle_scope(env, scope);
    return resp_utf8;
}

static void call_js_os_cap_cb(napi_env env, napi_value js_cb, void *context, void *data) {
    (void)context;
    IronsideOhosOsCapCall *call = (IronsideOhosOsCapCall *)data;
    if (call == NULL) {
        return;
    }
    (void)pthread_mutex_lock(&call->mu);
    if (call->abandoned) {
        (void)pthread_mutex_unlock(&call->mu);
        destroy_os_cap_call(call);
        return;
    }
    (void)pthread_mutex_unlock(&call->mu);

    char *resp = NULL;
    if (env != NULL && js_cb != NULL) {
        resp = invoke_js_os_cap(env, js_cb, call->req_copy, call->req_len);
    }

    (void)pthread_mutex_lock(&call->mu);
    if (call->abandoned) {
        (void)pthread_mutex_unlock(&call->mu);
        free(resp);
        destroy_os_cap_call(call);
        return;
    }
    call->resp_json = resp;
    call->done = true;
    (void)pthread_cond_signal(&call->cv);
    (void)pthread_mutex_unlock(&call->mu);
}

static char *dispatch_os_cap_cross_thread(
    const uint8_t *req_ptr,
    size_t req_len,
    void *user_data
) {
    IronsideOhosOsCapCall *call = (IronsideOhosOsCapCall *)calloc(1, sizeof(*call));
    if (call == NULL) {
        return NULL;
    }
    if (pthread_mutex_init(&call->mu, NULL) != 0) {
        free(call);
        return NULL;
    }
    if (pthread_cond_init(&call->cv, NULL) != 0) {
        (void)pthread_mutex_destroy(&call->mu);
        free(call);
        return NULL;
    }
    if (req_len > 0 && req_ptr != NULL) {
        call->req_copy = (uint8_t *)malloc(req_len);
        if (call->req_copy == NULL) {
            destroy_os_cap_call(call);
            return NULL;
        }
        memcpy(call->req_copy, req_ptr, req_len);
        call->req_len = req_len;
    }

    napi_status st = napi_invalid_arg;
    (void)pthread_mutex_lock(&g_os_cap_lock);
    if (g_os_cap_ctx != NULL && (void *)g_os_cap_ctx == user_data && g_os_cap_ctx->tsfn != NULL) {
        st = napi_call_threadsafe_function(g_os_cap_ctx->tsfn, call, napi_tsfn_nonblocking);
    }
    (void)pthread_mutex_unlock(&g_os_cap_lock);

    if (st != napi_ok) {
        destroy_os_cap_call(call);
        return dup_cstr(
            "{\"ok\":false,\"code\":\"unavailable\",\"error\":\"harmonyos threadsafe os capability dispatch unavailable\"}"
        );
    }

    struct timespec deadline;
    bool has_deadline = (timespec_get(&deadline, TIME_UTC) != 0);
    if (has_deadline) {
        deadline.tv_sec += IRONSIDE_OHOS_OS_CAP_TIMEOUT_SEC;
    }

    (void)pthread_mutex_lock(&call->mu);
    while (!call->done) {
        int wait_rc = has_deadline
            ? pthread_cond_timedwait(&call->cv, &call->mu, &deadline)
            : pthread_cond_wait(&call->cv, &call->mu);
        if (wait_rc != 0 && !call->done) {
            call->abandoned = true;
            (void)pthread_mutex_unlock(&call->mu);
            return dup_cstr(
                "{\"ok\":false,\"code\":\"unavailable\",\"error\":\"harmonyos cross-thread os capability callback timed out\"}"
            );
        }
    }
    char *resp = call->resp_json;
    call->resp_json = NULL;
    (void)pthread_mutex_unlock(&call->mu);
    destroy_os_cap_call(call);
    return resp;
}

static char *ironside_napi_on_os_capability(
    const uint8_t *req_ptr,
    size_t req_len,
    void *user_data
) {
    if (user_data == NULL || (req_len > 0 && req_ptr == NULL)) {
        return NULL;
    }

    bool on_js_thread = false;
    napi_env env = NULL;
    napi_ref cb_ref = NULL;

    (void)pthread_mutex_lock(&g_os_cap_lock);
    if (g_os_cap_ctx == NULL || (void *)g_os_cap_ctx != user_data) {
        (void)pthread_mutex_unlock(&g_os_cap_lock);
        return NULL;
    }
    if (pthread_equal(pthread_self(), g_os_cap_ctx->js_thread) != 0) {
        on_js_thread = true;
        env = g_os_cap_ctx->js_env;
        cb_ref = g_os_cap_ctx->js_cb_ref;
    }
    (void)pthread_mutex_unlock(&g_os_cap_lock);

    if (!on_js_thread) {
        return dispatch_os_cap_cross_thread(req_ptr, req_len, user_data);
    }

    if (env == NULL || cb_ref == NULL) {
        return NULL;
    }
    napi_handle_scope scope = NULL;
    if (napi_open_handle_scope(env, &scope) != napi_ok || scope == NULL) {
        return NULL;
    }
    napi_value js_cb = NULL;
    char *resp = NULL;
    if (napi_get_reference_value(env, cb_ref, &js_cb) == napi_ok && js_cb != NULL) {
        resp = invoke_js_os_cap(env, js_cb, req_ptr, req_len);
    }
    (void)napi_close_handle_scope(env, scope);
    return resp;
}

void ironside_napi_release_os_capability_handler(napi_env env) {
    if (g_ironside_ohos_state.app != NULL) {
        (void)ironside_app_set_os_capability_handler(g_ironside_ohos_state.app, NULL, NULL, NULL);
    }
    (void)pthread_mutex_lock(&g_os_cap_lock);
    IronsideOhosOsCapCtx *old = g_os_cap_ctx;
    g_os_cap_ctx = NULL;
    (void)pthread_mutex_unlock(&g_os_cap_lock);
    cleanup_os_cap_ctx(env, old);
}

napi_value ironside_napi_register_os_capability_handler(napi_env env, napi_callback_info info) {
    if (g_ironside_ohos_state.app == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    size_t argc = 1;
    napi_value argv[1] = {NULL};
    if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 1) {
        return ironside_napi_make_int32(env, -1);
    }
    napi_valuetype cb_type = napi_undefined;
    if (napi_typeof(env, argv[0], &cb_type) != napi_ok || cb_type != napi_function) {
        return ironside_napi_make_int32(env, -1);
    }

    IronsideOhosOsCapCtx *ctx = (IronsideOhosOsCapCtx *)calloc(1, sizeof(*ctx));
    if (ctx == NULL) {
        return ironside_napi_make_int32(env, -1);
    }
    ctx->js_env = env;
    ctx->js_thread = pthread_self();

    if (napi_create_reference(env, argv[0], 1, &ctx->js_cb_ref) != napi_ok ||
        ctx->js_cb_ref == NULL) {
        cleanup_os_cap_ctx(env, ctx);
        return ironside_napi_make_int32(env, -1);
    }

    napi_value resource_name = NULL;
    (void)napi_create_string_utf8(env, "IronsideOsCapability", NAPI_AUTO_LENGTH, &resource_name);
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
            call_js_os_cap_cb,
            &ctx->tsfn
        ) != napi_ok ||
        ctx->tsfn == NULL) {
        cleanup_os_cap_ctx(env, ctx);
        return ironside_napi_make_int32(env, -1);
    }

    (void)pthread_mutex_lock(&g_os_cap_lock);
    IronsideOhosOsCapCtx *old = g_os_cap_ctx;
    g_os_cap_ctx = ctx;
    (void)pthread_mutex_unlock(&g_os_cap_lock);

    int32_t rc = ironside_app_set_os_capability_handler(
        g_ironside_ohos_state.app,
        ironside_napi_on_os_capability,
        ironside_napi_free_host_string,
        ctx
    );
    if (rc != 0) {
        (void)pthread_mutex_lock(&g_os_cap_lock);
        if (g_os_cap_ctx == ctx) {
            g_os_cap_ctx = old;
        }
        (void)pthread_mutex_unlock(&g_os_cap_lock);
        cleanup_os_cap_ctx(env, ctx);
        return ironside_napi_make_int32(env, rc);
    }

    cleanup_os_cap_ctx(env, old);
    return ironside_napi_make_int32(env, 0);
}

napi_value ironside_napi_clear_os_capability_handler(napi_env env, napi_callback_info info) {
    (void)info;
    int32_t rc = (g_ironside_ohos_state.app == NULL) ? -1 : 0;
    ironside_napi_release_os_capability_handler(env);
    return ironside_napi_make_int32(env, rc);
}
