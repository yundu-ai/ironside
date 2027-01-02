# Offline Android JNI C11 stub headers, stub definitions, and compile+link verification.

write_and_verify_android_jni_stubs() {
  local tmp_dir="$1"

  cat > "$tmp_dir/android_inc/android/log.h" <<'EOF'
#ifndef IRONSIDE_STUB_ANDROID_LOG_H
#define IRONSIDE_STUB_ANDROID_LOG_H
enum { ANDROID_LOG_ERROR = 6 };
int __android_log_print(int prio, const char *tag, const char *fmt, ...);
#endif
EOF

  cat > "$tmp_dir/android_inc/android/native_window.h" <<'EOF'
#ifndef IRONSIDE_STUB_ANDROID_NATIVE_WINDOW_H
#define IRONSIDE_STUB_ANDROID_NATIVE_WINDOW_H
typedef struct ANativeWindow ANativeWindow;
void ANativeWindow_release(ANativeWindow *window);
#endif
EOF

  cat > "$tmp_dir/android_inc/jni.h" <<'EOF'
#ifndef IRONSIDE_STUB_JNI_H
#define IRONSIDE_STUB_JNI_H
#include <stddef.h>
#include <stdint.h>

#define JNIEXPORT
#define JNICALL
#define JNI_FALSE 0
#define JNI_TRUE 1
#define JNI_OK 0
#define JNI_EDETACHED (-2)
#define JNI_VERSION_1_6 0x00010006
#define JNI_ABORT 2

typedef uint8_t jboolean;
typedef int8_t jbyte;
typedef uint16_t jchar;
typedef int32_t jint;
typedef int64_t jlong;
typedef float jfloat;
typedef jint jsize;

typedef void *jobject;
typedef jobject jclass;
typedef jobject jstring;
typedef jobject jarray;
typedef jarray jbyteArray;
typedef jarray jfloatArray;
typedef struct _jmethodID *jmethodID;

struct JNINativeInterface;
struct JNIInvokeInterface;
typedef const struct JNINativeInterface *JNIEnv;
typedef const struct JNIInvokeInterface *JavaVM;

struct JNINativeInterface {
    jstring (*NewString)(JNIEnv *env, const jchar *unicodeChars, jsize len);
    jsize (*GetStringLength)(JNIEnv *env, jstring str);
    const jchar *(*GetStringChars)(JNIEnv *env, jstring str, jboolean *isCopy);
    void (*ReleaseStringChars)(JNIEnv *env, jstring str, const jchar *chars);
    void (*CallVoidMethod)(JNIEnv *env, jobject obj, jmethodID methodID, ...);
    jobject (*CallObjectMethod)(JNIEnv *env, jobject obj, jmethodID methodID, ...);
    jboolean (*ExceptionCheck)(JNIEnv *env);
    void (*ExceptionClear)(JNIEnv *env);
    void (*DeleteGlobalRef)(JNIEnv *env, jobject globalRef);
    jint (*GetJavaVM)(JNIEnv *env, JavaVM **vm);
    jclass (*GetObjectClass)(JNIEnv *env, jobject obj);
    jmethodID (*GetMethodID)(JNIEnv *env, jclass clazz, const char *name, const char *sig);
    void (*DeleteLocalRef)(JNIEnv *env, jobject localRef);
    jobject (*NewGlobalRef)(JNIEnv *env, jobject obj);
    jfloatArray (*NewFloatArray)(JNIEnv *env, jsize length);
    void (*SetFloatArrayRegion)(JNIEnv *env, jfloatArray array, jsize start, jsize len, const jfloat *buf);
    jsize (*GetArrayLength)(JNIEnv *env, jarray array);
    jbyte *(*GetByteArrayElements)(JNIEnv *env, jbyteArray array, jboolean *isCopy);
    void (*ReleaseByteArrayElements)(JNIEnv *env, jbyteArray array, jbyte *elems, jint mode);
};

struct JNIInvokeInterface {
    jint (*GetEnv)(JavaVM *vm, void **penv, jint version);
    jint (*AttachCurrentThread)(JavaVM *vm, JNIEnv **p_env, void *thr_args);
    jint (*DetachCurrentThread)(JavaVM *vm);
};
#endif
EOF

  cat > "$tmp_dir/android_inc/android/native_window_jni.h" <<'EOF'
#ifndef IRONSIDE_STUB_ANDROID_NATIVE_WINDOW_JNI_H
#define IRONSIDE_STUB_ANDROID_NATIVE_WINDOW_JNI_H
#include <android/native_window.h>
#include <jni.h>
ANativeWindow *ANativeWindow_fromSurface(JNIEnv *env, jobject surface);
#endif
EOF

  cat > "$tmp_dir/android_stubs.c" <<'EOF'
#include <android/log.h>
#include <android/native_window.h>
#include <android/native_window_jni.h>
#include <jni.h>
#include <stddef.h>

#include "ironside_jni_internal.h"

int __android_log_print(int prio, const char *tag, const char *fmt, ...) {
    (void)prio;
    (void)tag;
    (void)fmt;
    return 0;
}

void ANativeWindow_release(ANativeWindow *window) {
    (void)window;
}

ANativeWindow *ANativeWindow_fromSurface(JNIEnv *env, jobject surface) {
    (void)env;
    (void)surface;
    return NULL;
}

static IronsideJniContext *(*volatile g_ref_ctx)(jlong) = ironside_jni_ctx_from_handle;
static jlong (*volatile g_ref_wrap)(IronsideAppHandle *) = ironside_jni_wrap_app_handle;
static uint8_t *(*volatile g_ref_j2u)(JNIEnv *, jstring, size_t *) = ironside_jni_jstring_to_utf8;
static jstring (*volatile g_ref_u2j)(JNIEnv *, const char *) = ironside_jni_utf8_to_jstring;

int main(void) {
    return (g_ref_ctx != NULL && g_ref_wrap != NULL && g_ref_j2u != NULL && g_ref_u2j != NULL)
        ? 0
        : 1;
}
EOF

  local android_jni_sources=(
    platform-shells/android/jni/ironside_jni.c
    platform-shells/android/jni/ironside_jni_codec_input.c
    platform-shells/android/ironside-shell/src/main/cpp/ironside_control_jni_gen.c
  )
  if [[ -f "platform-shells/android/jni/surface_and_render.c" ]]; then
    android_jni_sources+=("platform-shells/android/jni/surface_and_render.c")
  fi

  if cc -std=c11 -Wall -Wextra -Werror \
    -I "$tmp_dir/android_inc" \
    -I platform-shells/ios \
    -I platform-shells/android/ironside-shell/src/main/cpp \
    "${android_jni_sources[@]}" \
    "$tmp_dir/ffi_stubs.c" \
    "$tmp_dir/android_stubs.c" \
    -o "$tmp_dir/verify_android_jni"; then
    report_pass "C11 compile + link check: Android JNI (ironside_jni.c + ironside_jni_codec_input.c + ironside_control_jni_gen.c, -std=c11 -Wall -Wextra -Werror)"
  else
    report_fail "C11 compile + link check failed: Android JNI (ironside_jni*.c + ironside_control_jni_gen.c)"
  fi
}
