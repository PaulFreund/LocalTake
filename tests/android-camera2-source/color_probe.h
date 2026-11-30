#ifndef LOCALTAKE_CAMERA_COLOR_PROBE_H
#define LOCALTAKE_CAMERA_COLOR_PROBE_H
/* Isolated software-fixture instrumentation. Never compiled into a normal APK.
 * Stack-owned spans, no retained buffers/arrays and no process-wide timer log.
 * Each CPU span is bracketed inside its wall span, including clock-read cost. */
#include <time.h>
#include <limits.h>
#include <errno.h>
typedef struct { int64_t wall, cpu; } camera_probe_meter;
typedef struct {
    camera_probe_meter current;
    jlong spans[8];
    int stage, valid, reference;
    int failure, failure_stage;
    jlong failed_clock[4];
} camera_probe_trace;
static _Thread_local camera_probe_trace *camera_color_trace;
static int64_t camera_probe_now(clockid_t id) {
    struct timespec ts;
    if (clock_gettime(id, &ts) != 0 || ts.tv_sec < 0 || ts.tv_nsec < 0
            || ts.tv_nsec >= 1000000000 || ts.tv_sec > INT64_MAX / 1000000000)
        return -1;
    int64_t seconds = (int64_t)ts.tv_sec * 1000000000;
    if (seconds > INT64_MAX - ts.tv_nsec) return -1;
    return seconds + ts.tv_nsec;
}
static camera_probe_meter camera_probe_begin(void) {
    camera_probe_meter meter;
    meter.wall = camera_probe_now(CLOCK_MONOTONIC);
    meter.cpu = camera_probe_now(CLOCK_THREAD_CPUTIME_ID);
    return meter;
}
static void camera_probe_failure(camera_probe_trace *trace, int code, int stage,
        int64_t wall_start, int64_t cpu_start, int64_t wall_end, int64_t cpu_end) {
    trace->valid = 0;
    if (trace->failure != 0) return;
    trace->failure = code;
    trace->failure_stage = stage;
    trace->failed_clock[0] = wall_start;
    trace->failed_clock[1] = cpu_start;
    trace->failed_clock[2] = wall_end;
    trace->failed_clock[3] = cpu_end;
}
static int camera_probe_check(camera_probe_meter meter, int64_t wall, int64_t cpu,
        jlong *out, camera_probe_trace *trace, int stage) {
    int failure = (meter.wall < 0 || meter.cpu < 0 || wall < 0 || cpu < 0) ? 1
        : wall < meter.wall ? 2 : cpu < meter.cpu ? 3
        : cpu - meter.cpu > wall - meter.wall ? 4 : 0;
    if (failure != 0) {
        camera_probe_failure(trace, failure, stage, meter.wall, meter.cpu, wall, cpu);
        return 0;
    }
    out[0] = wall - meter.wall;
    out[1] = cpu - meter.cpu;
    return 1;
}
static int camera_probe_end(camera_probe_meter meter, jlong *out,
        camera_probe_trace *trace, int stage) {
    int64_t cpu = camera_probe_now(CLOCK_THREAD_CPUTIME_ID);
    int64_t wall = camera_probe_now(CLOCK_MONOTONIC);
    return camera_probe_check(meter, wall, cpu, out, trace, stage);
}
static void camera_probe_next(int stage) {
    camera_probe_trace *trace = camera_color_trace;
    if (trace == NULL) return;
    if (trace->stage != stage || stage < 0 || stage > 2) {
        camera_probe_failure(trace, 5, stage, -1, -1, -1, -1);
        return;
    }
    camera_probe_end(trace->current, &trace->spans[2 + stage * 2], trace, stage);
    trace->stage++;
    if (stage < 2) trace->current = camera_probe_begin();
}
#define LOCALTAKE_COLOR_ENTER() camera_probe_next(0)
#define LOCALTAKE_COLOR_VALIDATED() camera_probe_next(1)
#define LOCALTAKE_COLOR_FINISHED() camera_probe_next(2)
#include "color_reference.h"
#include "color_shift.h"
static jboolean JNICALL convert_color(JNIEnv *, jclass, jint, jint, jobject, jobject);
static jlongArray JNICALL camera_probe_color(JNIEnv *env, jclass type, jint width,
        jint height, jobject destination, jobject transfer, jboolean reference) {
    if (camera_color_trace != NULL) return NULL;
    camera_probe_trace trace = { .spans = {-1,-1,-1,-1,-1,-1,-1,-1},
        .stage = 0, .valid = 1, .reference = reference != JNI_FALSE,
        .failure_stage = -1, .failed_clock = {-1,-1,-1,-1} };
    camera_probe_meter whole = camera_probe_begin();
    trace.current = camera_probe_begin();
    camera_color_trace = &trace;
    jboolean converted = convert_color(env, type, width, height, destination, transfer);
    camera_color_trace = NULL; /* Clear before any allocation/return, even rejection. */
    camera_probe_end(whole, trace.spans, &trace, 3);
    if ((*env)->ExceptionCheck(env)) return NULL;
    /* An invalid conversion/timer is a diagnostic result, never a successful
     * benchmark. Rust still rejects it. Preserve only bounded primitive facts. */
    jlong report[18];
    for (int i = 0; i < 8; ++i) report[i] = trace.spans[i];
    report[8] = 1; report[9] = converted != JNI_FALSE; report[10] = trace.valid;
    report[11] = trace.stage; report[12] = trace.failure; report[13] = trace.failure_stage;
    for (int i = 0; i < 4; ++i) report[14+i] = trace.failed_clock[i];
    /* Result allocation/serialization is outside every C span. No media leaves. */
    jlongArray result = (*env)->NewLongArray(env, 18);
    if (result == NULL) return NULL;
    (*env)->SetLongArrayRegion(env, result, 0, 18, report);
    if ((*env)->ExceptionCheck(env)) return NULL;
    return result;
}
/* No camera, buffers or TLS trace: characterize the same guarded clock reads.
 * getres is only the reported nominal resolution, not measured precision. */
static void camera_probe_resolution(clockid_t id, jlong *out) {
    struct timespec ts = {0, 0};
    errno = 0;
    int status = clock_getres(id, &ts);
    out[0] = status;
    out[2] = status == 0 ? 0 : errno;
    out[1] = -1;
    if (status == 0 && ts.tv_sec >= 0 && ts.tv_nsec >= 0
            && ts.tv_nsec < 1000000000 && ts.tv_sec <= INT64_MAX / 1000000000) {
        int64_t seconds = (int64_t)ts.tv_sec * 1000000000;
        if (seconds <= INT64_MAX - ts.tv_nsec) out[1] = seconds + ts.tv_nsec;
    }
}
static jlongArray JNICALL camera_probe_clocks(JNIEnv *env, jclass type, jboolean reverse) {
    (void)type;
    if (camera_color_trace != NULL) return NULL;
    enum { HEADER = 16, SAMPLES = 32, COLUMNS = 10, VALUES = HEADER + SAMPLES*COLUMNS };
    jlong report[VALUES] = {0};
    report[0] = 1; report[1] = SAMPLES; report[2] = SAMPLES; report[3] = COLUMNS;
    report[4] = CLOCK_MONOTONIC; report[5] = CLOCK_THREAD_CPUTIME_ID;
    camera_probe_resolution(CLOCK_MONOTONIC, &report[6]);
    camera_probe_resolution(CLOCK_THREAD_CPUTIME_ID, &report[9]);
    report[12] = reverse != JNI_FALSE; report[14] = (jlong)sizeof(struct timespec);
    const uint32_t work[4] = {0, 64, 4096, 65536};
    volatile uint64_t sink = UINT64_C(0x9e3779b97f4a7c15);
    for (int i = 0; i < SAMPLES; ++i) {
        uint32_t count = work[reverse != JNI_FALSE ? 3 - i%4 : i%4];
        camera_probe_meter start = camera_probe_begin();
        for (uint32_t n = 0; n < count; ++n)
            sink = (sink ^ (uint64_t)n) * UINT64_C(6364136223846793005) + UINT64_C(1);
        int64_t cpu = camera_probe_now(CLOCK_THREAD_CPUTIME_ID);
        int64_t wall = camera_probe_now(CLOCK_MONOTONIC);
        camera_probe_trace trace = { .valid = 1, .failure_stage = -1 };
        jlong span[2] = {-1, -1};
        int accepted = camera_probe_check(start, wall, cpu, span, &trace, 0);
        jlong *row = &report[HEADER + i*COLUMNS];
        row[0] = i; row[1] = count;
        row[2] = start.wall; row[3] = start.cpu; row[4] = cpu; row[5] = wall;
        row[6] = start.wall >= 0 && wall >= start.wall ? wall - start.wall : -1;
        row[7] = start.cpu >= 0 && cpu >= start.cpu ? cpu - start.cpu : -1;
        row[8] = accepted; row[9] = trace.failure;
    }
    report[13] = (jlong)(sink & (uint64_t)INT64_MAX);
    jlongArray result = (*env)->NewLongArray(env, VALUES);
    if (result == NULL) return NULL;
    (*env)->SetLongArrayRegion(env, result, 0, VALUES, report);
    if ((*env)->ExceptionCheck(env)) return NULL;
    return result;
}
static int camera_probe_register(JNIEnv *env) {
    jclass type = (*env)->FindClass(env, "org/localtake/studio/Camera2SourceProbe");
    if (type == NULL) return 0;
    JNINativeMethod methods[] = {
        { "nativeColorProbe", "(IILjava/nio/ByteBuffer;Ljava/nio/ByteBuffer;Z)[J", (void *)camera_probe_color },
        { "nativeClockProbe", "(Z)[J", (void *)camera_probe_clocks }
    };
    jint status = (*env)->RegisterNatives(env, type, methods, 2);
    (*env)->DeleteLocalRef(env, type);
    return status == JNI_OK;
}
#endif
