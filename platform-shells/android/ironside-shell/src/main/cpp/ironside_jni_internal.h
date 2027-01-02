#ifndef IRONSIDE_JNI_INTERNAL_H
#define IRONSIDE_JNI_INTERNAL_H

#include <android/native_window.h>
#include <jni.h>
#include <stddef.h>
#include <stdint.h>

#include "IronsideBridge.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct IronsideJniContext {
    IronsideAppHandle *app;
    ANativeWindow *window;
} IronsideJniContext;

IronsideJniContext *ironside_jni_ctx_from_handle(jlong handle);
jlong ironside_jni_wrap_app_handle(IronsideAppHandle *app);
void ironside_jni_release_native_window(IronsideJniContext *ctx);

/* Standard UTF-8 <-> UTF-16 JNI codecs (zero Modified UTF-8 NewStringUTF / GetStringUTFChars). */
uint8_t *ironside_jni_jstring_to_utf8(JNIEnv *env, jstring input, size_t *out_len);
jstring ironside_jni_utf8_to_jstring(JNIEnv *env, const char *utf8);

#ifdef __cplusplus
}
#endif

#endif /* IRONSIDE_JNI_INTERNAL_H */
