#include <android/log.h>
#include <android/native_window.h>
#include <android/native_window_jni.h>
#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "IronsideBridge.h"
#include "ironside_jni_internal.h"

#define IRONSIDE_LOG_TAG "IronsideJNI"
#define IRONSIDE_LOGE(...) __android_log_print(ANDROID_LOG_ERROR, IRONSIDE_LOG_TAG, __VA_ARGS__)

typedef struct IronsideJniCallbackCtx {
    JavaVM *vm;
    jobject activity_global;
    jmethodID method_id;
} IronsideJniCallbackCtx;

typedef struct IronsideJniOwnedContext {
    IronsideJniContext base;
    IronsideJniCallbackCtx *os_cap_cb;
} IronsideJniOwnedContext;

IronsideJniContext *ironside_jni_ctx_from_handle(jlong handle) {
    if (handle == 0) {
        return NULL;
    }
    return (IronsideJniContext *)(uintptr_t)handle;
}

static IronsideJniOwnedContext *owned_ctx_from_handle(jlong handle) {
    if (handle == 0) {
        return NULL;
    }
    return (IronsideJniOwnedContext *)(uintptr_t)handle;
}

static char *ironside_jni_dup_cstr(const char *src) {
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

static void ironside_jni_free_host_string(char *ptr) {
    free(ptr);
}

void ironside_jni_release_native_window(IronsideJniContext *ctx) {
    if (ctx != NULL && ctx->window != NULL) {
        ANativeWindow_release(ctx->window);
        ctx->window = NULL;
    }
}

static JNIEnv *acquire_jni_env(JavaVM *vm, int *did_attach) {
    *did_attach = 0;
    if (vm == NULL) {
        return NULL;
    }
    JNIEnv *env = NULL;
    jint status = (*vm)->GetEnv(vm, (void **)&env, JNI_VERSION_1_6);
    if (status == JNI_OK) {
        return env;
    }
    if (status == JNI_EDETACHED) {
        if ((*vm)->AttachCurrentThread(vm, &env, NULL) == JNI_OK) {
            *did_attach = 1;
            return env;
        }
    }
    return NULL;
}

/*
 * Non-blocking worker-thread wakeup callback.
 * Invokes `IronsideActivity.onKernelRedrawRequested()` which posts onto Android's main Looper.
 * MUST NEVER synchronously wait on the UI thread or re-enter `ironside_app_*`.
 */
static void ironside_jni_on_redraw(void *user_data) {
    IronsideJniCallbackCtx *cb = (IronsideJniCallbackCtx *)user_data;
    if (cb == NULL || cb->vm == NULL || cb->activity_global == NULL || cb->method_id == NULL) {
        return;
    }
    int did_attach = 0;
    JNIEnv *env = acquire_jni_env(cb->vm, &did_attach);
    if (env == NULL) {
        return;
    }
    (*env)->CallVoidMethod(env, cb->activity_global, cb->method_id);
    if ((*env)->ExceptionCheck(env)) {
        (*env)->ExceptionClear(env);
    }
    if (did_attach) {
        (*cb->vm)->DetachCurrentThread(cb->vm);
    }
}

static void ironside_jni_on_haptic(int32_t kind_code, void *user_data) {
    IronsideJniCallbackCtx *cb = (IronsideJniCallbackCtx *)user_data;
    if (cb == NULL || cb->vm == NULL || cb->activity_global == NULL || cb->method_id == NULL) {
        return;
    }
    int did_attach = 0;
    JNIEnv *env = acquire_jni_env(cb->vm, &did_attach);
    if (env == NULL) {
        return;
    }
    (*env)->CallVoidMethod(env, cb->activity_global, cb->method_id, (jint)kind_code);
    if ((*env)->ExceptionCheck(env)) {
        (*env)->ExceptionClear(env);
    }
    if (did_attach) {
        (*cb->vm)->DetachCurrentThread(cb->vm);
    }
}

static char *ironside_jni_on_os_capability(
    const uint8_t *req_ptr,
    size_t req_len,
    void *user_data
) {
    IronsideJniCallbackCtx *cb = (IronsideJniCallbackCtx *)user_data;
    if (cb == NULL || cb->vm == NULL || cb->activity_global == NULL || cb->method_id == NULL) {
        return NULL;
    }
    if (req_len > 0 && req_ptr == NULL) {
        return NULL;
    }
    char *req_cstr = (char *)malloc(req_len + 1u);
    if (req_cstr == NULL) {
        return NULL;
    }
    if (req_len > 0) {
        memcpy(req_cstr, req_ptr, req_len);
    }
    req_cstr[req_len] = '\0';

    int did_attach = 0;
    JNIEnv *env = acquire_jni_env(cb->vm, &did_attach);
    if (env == NULL) {
        free(req_cstr);
        return ironside_jni_dup_cstr(
            "{\"ok\":false,\"code\":\"unavailable\",\"error\":\"failed to attach JNI thread\"}"
        );
    }

    jstring jreq = ironside_jni_utf8_to_jstring(env, req_cstr);
    free(req_cstr);
    if (jreq == NULL || (*env)->ExceptionCheck(env)) {
        if ((*env)->ExceptionCheck(env)) {
            (*env)->ExceptionClear(env);
        }
        if (jreq != NULL) {
            (*env)->DeleteLocalRef(env, jreq);
        }
        if (did_attach) {
            (*cb->vm)->DetachCurrentThread(cb->vm);
        }
        return ironside_jni_dup_cstr(
            "{\"ok\":false,\"code\":\"internal\",\"error\":\"failed to encode JNI capability request\"}"
        );
    }

    jobject jresp_obj = (*env)->CallObjectMethod(env, cb->activity_global, cb->method_id, jreq);
    (*env)->DeleteLocalRef(env, jreq);
    if ((*env)->ExceptionCheck(env)) {
        (*env)->ExceptionClear(env);
        if (jresp_obj != NULL) {
            (*env)->DeleteLocalRef(env, jresp_obj);
        }
        if (did_attach) {
            (*cb->vm)->DetachCurrentThread(cb->vm);
        }
        return ironside_jni_dup_cstr(
            "{\"ok\":false,\"code\":\"internal\",\"error\":\"android os capability handler threw exception\"}"
        );
    }

    char *resp_cstr = NULL;
    if (jresp_obj != NULL) {
        size_t resp_len = 0;
        uint8_t *utf8 = ironside_jni_jstring_to_utf8(env, (jstring)jresp_obj, &resp_len);
        (void)resp_len;
        (*env)->DeleteLocalRef(env, jresp_obj);
        if ((*env)->ExceptionCheck(env)) {
            (*env)->ExceptionClear(env);
        }
        resp_cstr = (char *)utf8;
    }

    if (did_attach) {
        (*cb->vm)->DetachCurrentThread(cb->vm);
    }
    return resp_cstr;
}

/*
 * Exact-once destructor invoked by Rust after `KernelSubscription` drops and all in-flight
 * callbacks return. Deletes the JNI `GlobalRef` and frees the callback context.
 */
static void ironside_jni_release_callback_ctx(void *user_data) {
    IronsideJniCallbackCtx *cb = (IronsideJniCallbackCtx *)user_data;
    if (cb == NULL) {
        return;
    }
    if (cb->vm != NULL && cb->activity_global != NULL) {
        int did_attach = 0;
        JNIEnv *env = acquire_jni_env(cb->vm, &did_attach);
        if (env != NULL) {
            (*env)->DeleteGlobalRef(env, cb->activity_global);
            if (did_attach) {
                (*cb->vm)->DetachCurrentThread(cb->vm);
            }
        }
    }
    free(cb);
}

static IronsideJniCallbackCtx *alloc_activity_callback_ctx(
    JNIEnv *env,
    jobject activity,
    const char *method_name,
    const char *method_sig
) {
    if (env == NULL || activity == NULL) {
        return NULL;
    }
    JavaVM *vm = NULL;
    if ((*env)->GetJavaVM(env, &vm) != JNI_OK || vm == NULL) {
        return NULL;
    }
    jclass cls = (*env)->GetObjectClass(env, activity);
    if (cls == NULL) {
        return NULL;
    }
    jmethodID mid = (*env)->GetMethodID(env, cls, method_name, method_sig);
    (*env)->DeleteLocalRef(env, cls);
    if (mid == NULL) {
        if ((*env)->ExceptionCheck(env)) {
            (*env)->ExceptionClear(env);
        }
        return NULL;
    }
    jobject global_ref = (*env)->NewGlobalRef(env, activity);
    if (global_ref == NULL) {
        return NULL;
    }
    IronsideJniCallbackCtx *cb = (IronsideJniCallbackCtx *)calloc(1, sizeof(*cb));
    if (cb == NULL) {
        (*env)->DeleteGlobalRef(env, global_ref);
        return NULL;
    }
    cb->vm = vm;
    cb->activity_global = global_ref;
    cb->method_id = mid;
    return cb;
}

static int32_t clear_os_capability_handler(IronsideJniOwnedContext *owned) {
    if (owned == NULL) {
        return -1;
    }
    int32_t rc = 0;
    if (owned->base.app != NULL) {
        rc = ironside_app_set_os_capability_handler(owned->base.app, NULL, NULL, NULL);
    }
    if (owned->os_cap_cb != NULL) {
        ironside_jni_release_callback_ctx(owned->os_cap_cb);
        owned->os_cap_cb = NULL;
    }
    return rc;
}

jlong ironside_jni_wrap_app_handle(IronsideAppHandle *app) {
    if (app == NULL) {
        return 0;
    }
    IronsideJniOwnedContext *owned = (IronsideJniOwnedContext *)calloc(1, sizeof(*owned));
    if (owned == NULL) {
        ironside_app_destroy(app);
        return 0;
    }
    owned->base.app = app;
    owned->base.window = NULL;
    owned->os_cap_cb = NULL;
    return (jlong)(uintptr_t)&owned->base;
}

JNIEXPORT jint JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeRegisterOsCapabilityHandler(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jobject activity
) {
    (void)thiz;
    IronsideJniOwnedContext *owned = owned_ctx_from_handle(handle);
    if (owned == NULL || owned->base.app == NULL) {
        return -1;
    }
    IronsideJniCallbackCtx *cb = alloc_activity_callback_ctx(
        env,
        activity,
        "executeNativeOsCapabilityJson",
        "(Ljava/lang/String;)Ljava/lang/String;"
    );
    if (cb == NULL) {
        IRONSIDE_LOGE("Failed to allocate JNI OS capability callback context");
        return -1;
    }
    int32_t rc = ironside_app_set_os_capability_handler(
        owned->base.app,
        ironside_jni_on_os_capability,
        ironside_jni_free_host_string,
        cb
    );
    if (rc != 0) {
        ironside_jni_release_callback_ctx(cb);
        return (jint)rc;
    }
    if (owned->os_cap_cb != NULL) {
        ironside_jni_release_callback_ctx(owned->os_cap_cb);
    }
    owned->os_cap_cb = cb;
    return 0;
}

JNIEXPORT jint JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeClearOsCapabilityHandler(
    JNIEnv *env,
    jobject thiz,
    jlong handle
) {
    (void)env;
    (void)thiz;
    IronsideJniOwnedContext *owned = owned_ctx_from_handle(handle);
    if (owned == NULL || owned->base.app == NULL) {
        return -1;
    }
    return (jint)clear_os_capability_handler(owned);
}

JNIEXPORT void JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeRegisterRedrawCallback(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jobject activity
) {
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return;
    }
    IronsideJniCallbackCtx *cb =
        alloc_activity_callback_ctx(env, activity, "onKernelRedrawRequested", "()V");
    if (cb == NULL) {
        IRONSIDE_LOGE("Failed to allocate JNI redraw callback context");
        return;
    }
    if (ironside_app_set_redraw_callback(
            ctx->app,
            ironside_jni_on_redraw,
            cb,
            ironside_jni_release_callback_ctx
        ) != 0) {
        ironside_jni_release_callback_ctx(cb);
    }
}

JNIEXPORT void JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeClearRedrawCallback(
    JNIEnv *env,
    jobject thiz,
    jlong handle
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return;
    }
    (void)ironside_app_set_redraw_callback(ctx->app, NULL, NULL, NULL);
}

JNIEXPORT void JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeRegisterHapticCallback(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jobject activity
) {
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return;
    }
    IronsideJniCallbackCtx *cb =
        alloc_activity_callback_ctx(env, activity, "onHapticRequested", "(I)V");
    if (cb == NULL) {
        IRONSIDE_LOGE("Failed to allocate JNI haptic callback context");
        return;
    }
    if (ironside_app_set_haptic_callback(
            ctx->app,
            ironside_jni_on_haptic,
            cb,
            ironside_jni_release_callback_ctx
        ) != 0) {
        ironside_jni_release_callback_ctx(cb);
    }
}

JNIEXPORT void JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeClearHapticCallback(
    JNIEnv *env,
    jobject thiz,
    jlong handle
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return;
    }
    (void)ironside_app_set_haptic_callback(ctx->app, NULL, NULL, NULL);
}

JNIEXPORT void JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeDestroy(
    JNIEnv *env,
    jobject thiz,
    jlong handle
) {
    (void)env;
    (void)thiz;
    IronsideJniOwnedContext *owned = owned_ctx_from_handle(handle);
    if (owned == NULL) {
        return;
    }
    (void)clear_os_capability_handler(owned);
    if (owned->base.app != NULL) {
        /* Unsubscribes callbacks (invoking release_fn) and drops GPU surface first. */
        ironside_app_destroy(owned->base.app);
        owned->base.app = NULL;
    }
    ironside_jni_release_native_window(&owned->base);
    free(owned);
}
