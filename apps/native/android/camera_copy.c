#include <jni.h>
#include <stdint.h>
#include <stddef.h>
#include <string.h>
#ifdef LOCALTAKE_CAMERA_COLOR_PROBE
#include "../../../tests/android-camera2-source/color_probe.h"
#else
#define LOCALTAKE_COLOR_ENTER() ((void)0)
#endif
#include "camera_color.h"
#include "camera_orientation.h"

/* Stateless YUV_420_888 layout copy, color and orientation. No allocation, Java array pin, retained
 * pointer/reference, lock, thread, device, codec, timestamp or I/O operation. */
#define MAX_PLANE_BYTES (16u * 1024u * 1024u)
typedef struct { uint8_t *data; uint64_t remaining; } buffer;

static int inspect(JNIEnv *env, jobject value, jmethodID position,
        jmethodID limit, buffer *out) {
    if (value == NULL) return 0;
    jlong capacity = (*env)->GetDirectBufferCapacity(env, value);
    if ((*env)->ExceptionCheck(env) || capacity < 0) return 0;
    void *address = (*env)->GetDirectBufferAddress(env, value);
    if ((*env)->ExceptionCheck(env) || address == NULL) return 0;
    jint first = (*env)->CallIntMethod(env, value, position);
    if ((*env)->ExceptionCheck(env)) return 0;
    jint end = (*env)->CallIntMethod(env, value, limit);
    if ((*env)->ExceptionCheck(env) || first < 0 || end < first || end > capacity) return 0;
    if ((uintptr_t)address > UINTPTR_MAX - (uint32_t)first) return 0;
    out->data = (uint8_t *)address + first;
    out->remaining = (uint64_t)(end - first);
    return 1;
}
static int plane(const buffer *b, jint width, jint height, jint row,
        jint pixel, uint64_t *span) {
    if (row <= 0 || pixel <= 0) return 0;
    uint64_t line = (uint64_t)(width - 1) * (uint32_t)pixel + 1u;
    *span = (uint64_t)(height - 1) * (uint32_t)row + line;
    return line <= (uint32_t)row && *span <= MAX_PLANE_BYTES
        && *span <= b->remaining && (uintptr_t)b->data <= UINTPTR_MAX - *span;
}
static int overlaps(const buffer *a, uint64_t size, const buffer *b, uint64_t span) {
    uintptr_t first = (uintptr_t)a->data, second = (uintptr_t)b->data;
    return first < second + span && second < first + size;
}
static jboolean JNICALL pack(JNIEnv *env, jclass ignored, jint width, jint height,
        jobject y, jint y_row, jint y_pixel, jobject u, jint u_row, jint u_pixel,
        jobject v, jint v_row, jint v_pixel, jobject destination) {
    (void)ignored;
    if (width < 16 || width > 3840 || height < 16 || height > 2160
            || (width & 1) || (height & 1) || y_pixel != 1
            || (u_pixel != 1 && u_pixel != 2) || u_pixel != v_pixel
            || u_row != v_row || y == NULL || u == NULL || v == NULL || destination == NULL) return JNI_FALSE;
    jclass base = (*env)->FindClass(env, "java/nio/Buffer");
    if (base == NULL) return JNI_FALSE;
    jmethodID position = (*env)->GetMethodID(env, base, "position", "()I");
    if (position == NULL) { (*env)->DeleteLocalRef(env, base); return JNI_FALSE; }
    jmethodID limit = (*env)->GetMethodID(env, base, "limit", "()I");
    (*env)->DeleteLocalRef(env, base);
    if (limit == NULL) return JNI_FALSE;
    jclass output_class = (*env)->GetObjectClass(env, destination);
    if (output_class == NULL) return JNI_FALSE;
    jmethodID readonly = (*env)->GetMethodID(env, output_class, "isReadOnly", "()Z");
    (*env)->DeleteLocalRef(env, output_class);
    if (readonly == NULL) return JNI_FALSE;
    jboolean is_readonly = (*env)->CallBooleanMethod(env, destination, readonly);
    if ((*env)->ExceptionCheck(env) || is_readonly) return JNI_FALSE;
    buffer yy, uu, vv, output;
    if (!inspect(env, y, position, limit, &yy) || !inspect(env, u, position, limit, &uu)
            || !inspect(env, v, position, limit, &vv) || !inspect(env, destination, position, limit, &output)) return JNI_FALSE;
    uint64_t ys, us, vs, size = (uint64_t)(uint32_t)width * (uint32_t)height * 3u / 2u;
    if (!plane(&yy, width, height, y_row, y_pixel, &ys)
            || !plane(&uu, width / 2, height / 2, u_row, u_pixel, &us)
            || !plane(&vv, width / 2, height / 2, v_row, v_pixel, &vs)
            || output.remaining != size || (uintptr_t)output.data > UINTPTR_MAX - size
            || overlaps(&output, size, &yy, ys) || overlaps(&output, size, &uu, us)
            || overlaps(&output, size, &vv, vs)) return JNI_FALSE;
    /* Every rejection above precedes the first write. Plane positions/limits
     * are snapshots from private views; input U/V planes may alias each other. */
    for (jint row = 0; row < height; ++row)
        memcpy(output.data + (size_t)row * (uint32_t)width,
            yy.data + (size_t)row * (uint32_t)y_row, (size_t)width);
    uint8_t *chroma = output.data + (size_t)(uint32_t)width * (uint32_t)height;
    for (jint row = 0; row < height / 2; ++row) {
        const uint8_t *ur = uu.data + (size_t)row * (uint32_t)u_row;
        const uint8_t *vr = vv.data + (size_t)row * (uint32_t)v_row;
        uint8_t *out = chroma + (size_t)row * (uint32_t)width;
        if (u_pixel == 1) {
            for (jint column = 0; column < width / 2; ++column) {
                out[2 * column] = ur[column]; out[2 * column + 1] = vr[column];
            }
        } else {
            for (jint column = 0; column < width / 2; ++column) {
                out[2 * column] = ur[2 * column]; out[2 * column + 1] = vr[2 * column];
            }
        }
    }
    return JNI_TRUE;
}
static jboolean JNICALL convert_color(JNIEnv *env, jclass ignored, jint width,
        jint height, jobject destination, jobject transfer) {
    (void)ignored;
    if (width < 16 || width > 3840 || height < 16 || height > 2160
            || destination == NULL || transfer == NULL) return JNI_FALSE;
    jclass base = (*env)->FindClass(env, "java/nio/Buffer");
    if (base == NULL) return JNI_FALSE;
    jmethodID position = (*env)->GetMethodID(env, base, "position", "()I");
    if (position == NULL) { (*env)->DeleteLocalRef(env, base); return JNI_FALSE; }
    jmethodID limit = (*env)->GetMethodID(env, base, "limit", "()I");
    (*env)->DeleteLocalRef(env, base);
    if (limit == NULL) return JNI_FALSE;
    jclass type = (*env)->GetObjectClass(env, destination);
    if (type == NULL) return JNI_FALSE;
    jmethodID readonly = (*env)->GetMethodID(env, type, "isReadOnly", "()Z");
    (*env)->DeleteLocalRef(env, type);
    if (readonly == NULL) return JNI_FALSE;
    jboolean ro = (*env)->CallBooleanMethod(env, destination, readonly);
    if ((*env)->ExceptionCheck(env) || ro) return JNI_FALSE;
    buffer output, table;
    if (!inspect(env, destination, position, limit, &output)
            || !inspect(env, transfer, position, limit, &table)
            || table.remaining != 4097u * sizeof(uint32_t)) return JNI_FALSE;
    LOCALTAKE_COLOR_ENTER();
#ifdef LOCALTAKE_CAMERA_COLOR_PROBE
    if (camera_color_trace != NULL) {
        int result = camera_color_trace->reference
            ? camera_reference_jfif_nv12(output.data, (size_t)output.remaining,
                (uint32_t)width, (uint32_t)height, (const uint32_t *)table.data, 4097u)
            : camera_shift_jfif_nv12(output.data, (size_t)output.remaining,
                (uint32_t)width, (uint32_t)height, (const uint32_t *)table.data, 4097u);
        return result ? JNI_TRUE : JNI_FALSE;
    }
#endif
    return camera_jfif_nv12(output.data, (size_t)output.remaining, (uint32_t)width,
        (uint32_t)height, (const uint32_t *)table.data, 4097u) ? JNI_TRUE : JNI_FALSE;
}
static jboolean JNICALL rotate_owned(JNIEnv *env, jclass ignored, jint width,
        jint height, jint angle, jobject input, jobject destination) {
    (void)ignored;
    if (width < 16 || width > 3840 || height < 16 || height > 2160
            || input == NULL || destination == NULL) return JNI_FALSE;
    jclass base = (*env)->FindClass(env, "java/nio/Buffer");
    if (base == NULL) return JNI_FALSE;
    jmethodID position = (*env)->GetMethodID(env, base, "position", "()I");
    if (position == NULL) { (*env)->DeleteLocalRef(env, base); return JNI_FALSE; }
    jmethodID limit = (*env)->GetMethodID(env, base, "limit", "()I");
    (*env)->DeleteLocalRef(env, base);
    if (limit == NULL) return JNI_FALSE;
    jclass type = (*env)->GetObjectClass(env, destination);
    if (type == NULL) return JNI_FALSE;
    jmethodID readonly = (*env)->GetMethodID(env, type, "isReadOnly", "()Z");
    (*env)->DeleteLocalRef(env, type);
    if (readonly == NULL) return JNI_FALSE;
    jboolean ro = (*env)->CallBooleanMethod(env, destination, readonly);
    if ((*env)->ExceptionCheck(env) || ro) return JNI_FALSE;
    buffer source, output;
    if (!inspect(env, input, position, limit, &source)
            || !inspect(env, destination, position, limit, &output)) return JNI_FALSE;
    return camera_rotate_nv12(source.data, (size_t)source.remaining, output.data,
        (size_t)output.remaining, (uint32_t)width, (uint32_t)height, angle) ? JNI_TRUE : JNI_FALSE;
}
JNIEXPORT jint JNICALL JNI_OnLoad(JavaVM *vm, void *reserved) {
    (void)reserved;JNIEnv *env = NULL;
    if ((*vm)->GetEnv(vm, (void **)&env, JNI_VERSION_1_6) != JNI_OK) return JNI_ERR;
    jclass type = (*env)->FindClass(env, "org/localtake/studio/NativeCameraCopy");
    if (type == NULL) return JNI_ERR;
    JNINativeMethod methods[] = {
        {"nativePack", "(IILjava/nio/ByteBuffer;IILjava/nio/ByteBuffer;IILjava/nio/ByteBuffer;IILjava/nio/ByteBuffer;)Z", (void *)pack},
        {"nativeColor", "(IILjava/nio/ByteBuffer;Ljava/nio/ByteBuffer;)Z", (void *)convert_color},
        {"nativeRotate", "(IIILjava/nio/ByteBuffer;Ljava/nio/ByteBuffer;)Z", (void *)rotate_owned}
    };
    jint status = (*env)->RegisterNatives(env, type, methods, 3);
    (*env)->DeleteLocalRef(env, type);
#ifdef LOCALTAKE_CAMERA_COLOR_PROBE
    if (status == JNI_OK && !camera_probe_register(env)) return JNI_ERR;
#endif
    return status == JNI_OK ? JNI_VERSION_1_6 : JNI_ERR;
}
