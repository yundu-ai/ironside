#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "IronsideBridge.h"
#include "ironside_jni_internal.h"

/*
 * Standard RFC-3629 UTF-8 -> UTF-16 conversion using `NewString` instead of `NewStringUTF`.
 * Android CheckJNI aborts on 4-byte UTF-8 sequences (e.g. Emoji) passed to `NewStringUTF`
 * because JNI's `NewStringUTF` expects Modified UTF-8 (CESU-8 surrogate pairs).
 */
jstring ironside_jni_utf8_to_jstring(JNIEnv *env, const char *utf8) {
    if (env == NULL || utf8 == NULL) {
        return NULL;
    }
    size_t byte_len = strlen(utf8);
    if (byte_len == 0) {
        jchar empty = 0;
        return (*env)->NewString(env, &empty, 0);
    }
    if (byte_len > (size_t)INT32_MAX || byte_len > SIZE_MAX / sizeof(jchar)) {
        return NULL;
    }

    jchar stack_buf[256];
    jchar *utf16 = stack_buf;
    if (byte_len > sizeof(stack_buf) / sizeof(stack_buf[0])) {
        utf16 = (jchar *)malloc(byte_len * sizeof(jchar));
        if (utf16 == NULL) {
            return NULL;
        }
    }

    const uint8_t *bytes = (const uint8_t *)utf8;
    size_t i = 0;
    size_t out_len = 0;
    while (i < byte_len) {
        uint8_t b0 = bytes[i];
        uint32_t cp = 0xFFFDu;
        if (b0 < 0x80u) {
            cp = b0;
            i += 1;
        } else if ((b0 & 0xE0u) == 0xC0u && i + 1 < byte_len) {
            uint8_t b1 = bytes[i + 1];
            if ((b1 & 0xC0u) == 0x80u) {
                uint32_t candidate = ((uint32_t)(b0 & 0x1Fu) << 6) | (uint32_t)(b1 & 0x3Fu);
                if (candidate >= 0x80u) {
                    cp = candidate;
                    i += 2;
                } else {
                    i += 1;
                }
            } else {
                i += 1;
            }
        } else if ((b0 & 0xF0u) == 0xE0u && i + 2 < byte_len) {
            uint8_t b1 = bytes[i + 1];
            uint8_t b2 = bytes[i + 2];
            if ((b1 & 0xC0u) == 0x80u && (b2 & 0xC0u) == 0x80u) {
                uint32_t candidate = ((uint32_t)(b0 & 0x0Fu) << 12)
                    | ((uint32_t)(b1 & 0x3Fu) << 6)
                    | (uint32_t)(b2 & 0x3Fu);
                if (candidate >= 0x800u && (candidate < 0xD800u || candidate > 0xDFFFu)) {
                    cp = candidate;
                    i += 3;
                } else {
                    i += 1;
                }
            } else {
                i += 1;
            }
        } else if ((b0 & 0xF8u) == 0xF0u && i + 3 < byte_len) {
            uint8_t b1 = bytes[i + 1];
            uint8_t b2 = bytes[i + 2];
            uint8_t b3 = bytes[i + 3];
            if ((b1 & 0xC0u) == 0x80u && (b2 & 0xC0u) == 0x80u && (b3 & 0xC0u) == 0x80u) {
                uint32_t candidate = ((uint32_t)(b0 & 0x07u) << 18)
                    | ((uint32_t)(b1 & 0x3Fu) << 12)
                    | ((uint32_t)(b2 & 0x3Fu) << 6)
                    | (uint32_t)(b3 & 0x3Fu);
                if (candidate >= 0x10000u && candidate <= 0x10FFFFu) {
                    cp = candidate;
                    i += 4;
                } else {
                    i += 1;
                }
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }

        if (cp <= 0xFFFFu) {
            utf16[out_len++] = (jchar)cp;
        } else {
            uint32_t v = cp - 0x10000u;
            utf16[out_len++] = (jchar)(0xD800u + (v >> 10));
            utf16[out_len++] = (jchar)(0xDC00u + (v & 0x3FFu));
        }
    }

    jstring result = (*env)->NewString(env, utf16, (jsize)out_len);
    if (utf16 != stack_buf) {
        free(utf16);
    }
    return result;
}

/*
 * Lossless Java UTF-16 -> standard RFC-3629 UTF-8 conversion using `GetStringChars`.
 * Avoids `GetStringUTFChars`, which emits Modified UTF-8 surrogate pairs rejected by Rust UTF-8.
 * Caller owns the returned heap buffer and MUST `free()` it.
 */
uint8_t *ironside_jni_jstring_to_utf8(JNIEnv *env, jstring str, size_t *out_len) {
    if (env == NULL || str == NULL || out_len == NULL) {
        return NULL;
    }
    *out_len = 0;
    jsize utf16_len_signed = (*env)->GetStringLength(env, str);
    if (utf16_len_signed < 0) {
        return NULL;
    }
    size_t utf16_len = (size_t)utf16_len_signed;
    if (utf16_len == 0) {
        uint8_t *empty = (uint8_t *)malloc(1);
        if (empty != NULL) {
            empty[0] = '\0';
        }
        return empty;
    }
    if (utf16_len > (SIZE_MAX - 1u) / 3u) {
        return NULL;
    }

    const jchar *chars = (*env)->GetStringChars(env, str, NULL);
    if (chars == NULL) {
        return NULL;
    }

    uint8_t *utf8 = (uint8_t *)malloc(utf16_len * 3u + 1u);
    if (utf8 == NULL) {
        (*env)->ReleaseStringChars(env, str, chars);
        return NULL;
    }

    size_t pos = 0;
    for (size_t i = 0; i < utf16_len; ++i) {
        uint32_t unit = (uint32_t)chars[i];
        uint32_t cp;
        if (unit >= 0xD800u && unit <= 0xDBFFu) {
            if (i + 1 < utf16_len) {
                uint32_t low = (uint32_t)chars[i + 1];
                if (low >= 0xDC00u && low <= 0xDFFFu) {
                    cp = 0x10000u + (((unit - 0xD800u) << 10) | (low - 0xDC00u));
                    ++i;
                } else {
                    cp = 0xFFFDu;
                }
            } else {
                cp = 0xFFFDu;
            }
        } else if (unit >= 0xDC00u && unit <= 0xDFFFu) {
            cp = 0xFFFDu;
        } else {
            cp = unit;
        }

        if (cp <= 0x7Fu) {
            utf8[pos++] = (uint8_t)cp;
        } else if (cp <= 0x7FFu) {
            utf8[pos++] = (uint8_t)(0xC0u | (cp >> 6));
            utf8[pos++] = (uint8_t)(0x80u | (cp & 0x3Fu));
        } else if (cp <= 0xFFFFu) {
            utf8[pos++] = (uint8_t)(0xE0u | (cp >> 12));
            utf8[pos++] = (uint8_t)(0x80u | ((cp >> 6) & 0x3Fu));
            utf8[pos++] = (uint8_t)(0x80u | (cp & 0x3Fu));
        } else {
            utf8[pos++] = (uint8_t)(0xF0u | (cp >> 18));
            utf8[pos++] = (uint8_t)(0x80u | ((cp >> 12) & 0x3Fu));
            utf8[pos++] = (uint8_t)(0x80u | ((cp >> 6) & 0x3Fu));
            utf8[pos++] = (uint8_t)(0x80u | (cp & 0x3Fu));
        }
    }

    (*env)->ReleaseStringChars(env, str, chars);
    utf8[pos] = '\0';
    *out_len = pos;
    return utf8;
}

static int32_t map_android_action_to_phase(jint action_masked) {
    switch (action_masked & 0xff) {
        case 0: /* MotionEvent.ACTION_DOWN */
        case 5: /* MotionEvent.ACTION_POINTER_DOWN */
            return 0;
        case 2: /* MotionEvent.ACTION_MOVE */
            return 1;
        case 1: /* MotionEvent.ACTION_UP */
        case 6: /* MotionEvent.ACTION_POINTER_UP */
            return 2;
        case 3: /* MotionEvent.ACTION_CANCEL */
            return 3;
        default:
            return -1;
    }
}

JNIEXPORT jint JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeOnTouch(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jint action_masked,
    jfloat x,
    jfloat y
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return -1;
    }
    int32_t phase = map_android_action_to_phase(action_masked);
    if (phase < 0) {
        return 0;
    }
    return (jint)ironside_app_on_touch(ctx->app, phase, (float)x, (float)y);
}

JNIEXPORT jint JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeOnTouchAt(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jint action_masked,
    jfloat x,
    jfloat y,
    jlong timestamp_ms
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return -1;
    }
    int32_t phase = map_android_action_to_phase(action_masked);
    if (phase < 0) {
        return 0;
    }
    uint64_t ts = timestamp_ms > 0 ? (uint64_t)timestamp_ms : 0u;
    return (jint)ironside_app_on_touch_at(ctx->app, phase, (float)x, (float)y, ts);
}

JNIEXPORT jint JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeOnMultiTouch(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jlong pointer_id,
    jint action_masked,
    jfloat x,
    jfloat y,
    jlong timestamp_ms
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return -1;
    }
    int32_t phase = map_android_action_to_phase(action_masked);
    if (phase < 0) {
        return 0;
    }
    uint64_t pid = pointer_id >= 0 ? (uint64_t)pointer_id : 0u;
    uint64_t ts = timestamp_ms > 0 ? (uint64_t)timestamp_ms : 0u;
    return (jint)ironside_app_on_multi_touch(ctx->app, pid, phase, (float)x, (float)y, ts);
}

JNIEXPORT jint JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeSetSafeAreaInsets(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jfloat top,
    jfloat right,
    jfloat bottom,
    jfloat left
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return -1;
    }
    return (jint)ironside_app_set_safe_area_insets(
        ctx->app,
        (float)top,
        (float)right,
        (float)bottom,
        (float)left
    );
}

JNIEXPORT jfloat JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeSetSoftKeyboardHeight(
    JNIEnv *env,
    jobject thiz,
    jlong handle,
    jfloat logical_height
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return -1.0f;
    }
    return (jfloat)ironside_app_set_soft_keyboard_height(ctx->app, (float)logical_height);
}

JNIEXPORT jboolean JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeSoftKeyboardVisible(
    JNIEnv *env,
    jobject thiz,
    jlong handle
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return JNI_FALSE;
    }
    return ironside_app_soft_keyboard_visible(ctx->app) == 1 ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT jint JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeOrientation(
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
    return (jint)ironside_app_orientation(ctx->app);
}

JNIEXPORT jfloat JNICALL
Java_ai_yundu_ironside_IronsideActivity_nativeOverscrollY(
    JNIEnv *env,
    jobject thiz,
    jlong handle
) {
    (void)env;
    (void)thiz;
    IronsideJniContext *ctx = ironside_jni_ctx_from_handle(handle);
    if (ctx == NULL || ctx->app == NULL) {
        return 0.0f;
    }
    return (jfloat)ironside_app_overscroll_y(ctx->app);
}
