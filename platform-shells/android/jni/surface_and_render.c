#include <android/log.h>
#include <android/native_window.h>
#include <android/native_window_jni.h>
#include <jni.h>
#include <stdint.h>

#include "IronsideBridge.h"
#include "ironside_jni_internal.h"

#define IRONSIDE_LOG_TAG "IronsideJNI"
#define IRONSIDE_LOGE(...) __android_log_print(ANDROID_LOG_ERROR, IRONSIDE_LOG_TAG, __VA_ARGS__)

JNIEXPORT jint JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeAttachSurface(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jobject surface,
    jint width,
    jint height,
    jfloat scale
) {
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL || surface == NULL) {
        return -1;
    }
    ANativeWindow *new_window = ANativeWindow_fromSurface(env, surface);
    if (new_window == NULL) {
        IRONSIDE_LOGE("ANativeWindow_fromSurface returned NULL");
        return -1;
    }

    /* Detach any existing GPU surface BEFORE releasing its ANativeWindow*. */
    if (ctx->window != NULL) {
        (void)ironside_app_detach_surface(ctx->app);
        ironside_jni_release_native_window(ctx);
    }

    uint32_t pw = width > 0 ? (uint32_t)width : 1u;
    uint32_t ph = height > 0 ? (uint32_t)height : 1u;
    int32_t state = ironside_app_state(ctx->app);
    int32_t rc = (state == 3)
        ? ironside_app_resume_native_surface(ctx->app, (void *)new_window, pw, ph, (float)scale)
        : ironside_app_attach_native_surface(ctx->app, (void *)new_window, pw, ph, (float)scale);

    if (rc == 0) {
        ctx->window = new_window;
    } else {
        ANativeWindow_release(new_window);
        IRONSIDE_LOGE("native surface attach/resume failed with code %d", rc);
    }
    return (jint)rc;
}

JNIEXPORT void JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeResize(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jint width,
    jint height,
    jfloat scale
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return;
    }
    uint32_t pw = width > 0 ? (uint32_t)width : 1u;
    uint32_t ph = height > 0 ? (uint32_t)height : 1u;
    (void)ironside_app_resize(ctx->app, pw, ph, (float)scale);
}

JNIEXPORT jint JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeAdvanceTime(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jlong now_ms
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return -1;
    }
    uint64_t ts = now_ms > 0 ? (uint64_t)now_ms : 0u;
    return (jint)ironside_app_advance_time(ctx->app, ts);
}

JNIEXPORT jlong JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeNextDeadlineMs(
    JNIEnv *env,
    jobject thiz,
    jlong handle
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return -1;
    }
    return (jlong)ironside_app_next_deadline_ms(ctx->app);
}

JNIEXPORT jint JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeSyncAndRender(
    JNIEnv *env,
    jobject thiz,
    jlong handle
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return -1;
    }
    (void)ironside_app_sync_kernel(ctx->app);
    return (jint)ironside_app_render_frame(ctx->app);
}

JNIEXPORT void JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeOnBackground(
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
    /* Drop GPU surface & release EditLeases BEFORE releasing ANativeWindow*. */
    (void)ironside_app_on_background(ctx->app);
    ironside_jni_release_native_window(ctx);
}
