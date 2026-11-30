#include <aaudio/AAudio.h>
#include <jni.h>
#include <atomic>
#include <cstdarg>
#include <cstdio>
#include <cstdlib>
#include <ctime>
#include <unistd.h>

namespace {
std::atomic<bool> cancelled{false};
int64_t now_ns() {
    timespec value{};
    return clock_gettime(CLOCK_MONOTONIC, &value) == 0
        ? static_cast<int64_t>(value.tv_sec) * 1000000000LL + value.tv_nsec : -1;
}
struct Json {
    static constexpr size_t capacity = 65536;
    char* bytes = static_cast<char*>(calloc(capacity, 1));
    size_t size = 0;
    bool valid = bytes != nullptr;
    ~Json() { free(bytes); }
    void add(const char* format, ...) {
        if (!valid) return;
        va_list arguments;
        va_start(arguments, format);
        int count = vsnprintf(bytes + size, capacity - size, format, arguments);
        va_end(arguments);
        if (count < 0 || static_cast<size_t>(count) >= capacity - size) { valid = false; return; }
        size += static_cast<size_t>(count);
    }
};
int wait_state(AAudioStream* stream, int target, int64_t limit_ns) {
    int64_t deadline = now_ns() + limit_ns;
    while (!cancelled.load()) {
        auto state = AAudioStream_getState(stream);
        if (state == target) return AAUDIO_OK;
        if (state == AAUDIO_STREAM_STATE_DISCONNECTED) return AAUDIO_ERROR_DISCONNECTED;
        if (now_ns() >= deadline) return AAUDIO_ERROR_TIMEOUT;
        aaudio_stream_state_t next = state;
        int result = AAudioStream_waitForStateChange(stream, state, &next, 20000000);
        if (result != AAUDIO_OK && result != AAUDIO_ERROR_TIMEOUT) return result;
    }
    return AAUDIO_ERROR_INVALID_STATE;
}
}

extern "C" JNIEXPORT void JNICALL
Java_org_localtake_clockprobe_ClockProbeActivity_prepareTrace(JNIEnv*, jclass) {
    cancelled.store(false);
}

extern "C" JNIEXPORT void JNICALL
Java_org_localtake_clockprobe_ClockProbeActivity_cancelTrace(JNIEnv*, jclass) {
    cancelled.store(true);
}

extern "C" JNIEXPORT jstring JNICALL
Java_org_localtake_clockprobe_ClockProbeActivity_runTrace(JNIEnv* env, jclass, jint id, jboolean wait_first, jint delay_ms, jint requested_capacity) {
    Json json;
    if (!json.valid) return env->NewStringUTF("{\"error\":\"allocation\"}");
    AAudioStreamBuilder* builder = nullptr;
    AAudioStream* stream = nullptr;
    int result = id > 0 && delay_ms >= 0 && delay_ms <= 80 && requested_capacity >= 0 && requested_capacity <= 12000 && !cancelled.load() ? AAudio_createStreamBuilder(&builder) : AAUDIO_ERROR_INVALID_STATE;
    if (result == AAUDIO_OK && !builder) result = AAUDIO_ERROR_INTERNAL;
    int rate = 0, channels = 0, capacity = 0, rows = 0, stop_result = 0, close_result = 0;
    bool started = false, route_matches = false;
    int64_t warmup = 0, total_read = 0;
    json.add("{\"formatVersion\":1,\"waitFirst\":%s,\"ownerTid\":%d,\"startupDelayMs\":%d,\"requestedBufferFrames\":%d,\"samplesSaved\":false,\"rows\":[", wait_first ? "true" : "false", gettid(), delay_ms, requested_capacity);
    if (result == AAUDIO_OK && builder) {
        AAudioStreamBuilder_setDirection(builder, AAUDIO_DIRECTION_INPUT);
        AAudioStreamBuilder_setSharingMode(builder, AAUDIO_SHARING_MODE_SHARED);
        AAudioStreamBuilder_setFormat(builder, AAUDIO_FORMAT_PCM_FLOAT);
        AAudioStreamBuilder_setDeviceId(builder, id);
        if (requested_capacity > 0) AAudioStreamBuilder_setBufferCapacityInFrames(builder, requested_capacity);
        result = AAudioStreamBuilder_openStream(builder, &stream);
        if (result == AAUDIO_OK && !stream) result = AAUDIO_ERROR_INTERNAL;
    }
    if (builder) AAudioStreamBuilder_delete(builder);
    if (result == AAUDIO_OK && stream) {
        route_matches = AAudioStream_getDeviceId(stream) == id;
        rate = AAudioStream_getSampleRate(stream);
        channels = AAudioStream_getChannelCount(stream);
        capacity = AAudioStream_getBufferCapacityInFrames(stream);
        if (!route_matches || AAudioStream_getFormat(stream) != AAUDIO_FORMAT_PCM_FLOAT
                || rate < 8000 || rate > 192000 || channels < 1 || channels > 8)
            result = AAUDIO_ERROR_INVALID_FORMAT;
    }
    if (result == AAUDIO_OK && stream && !cancelled.load()) {
        result = AAudioStream_requestStart(stream);
        started = result == AAUDIO_OK;
        if (started) result = wait_state(stream, AAUDIO_STREAM_STATE_STARTED, 2000000000LL);
    }
    int64_t begin = now_ns();
    if (result == AAUDIO_OK && wait_first) {
        int64_t frame = 0, ns = 0;
        do {
            result = AAudioStream_getTimestamp(stream, CLOCK_MONOTONIC, &frame, &ns);
            if (result != AAUDIO_ERROR_INVALID_STATE) break;
            usleep(10000);
        } while (!cancelled.load() && now_ns() - begin < 2000000000LL);
        warmup = now_ns() - begin;
        if (result == AAUDIO_ERROR_INVALID_STATE && !cancelled.load()) result = AAUDIO_ERROR_TIMEOUT;
    }
    float samples[1024 * 8]; // Discarded here; never logged, retained or sent.
    int64_t trace_begin = now_ns();
    while (result == AAUDIO_OK && !cancelled.load() && rows < 160
            && now_ns() - trace_begin < 3000000000LL) {
        int64_t stamp_frame = 0, stamp_ns = 0;
        int64_t before = now_ns();
        int stamp_result = AAudioStream_getTimestamp(stream, CLOCK_MONOTONIC, &stamp_frame, &stamp_ns);
        int64_t after = now_ns();
        int xrun = AAudioStream_getXRunCount(stream);
        int count = AAudioStream_read(stream, samples, 1024, 20000000);
        int64_t read_after = AAudioStream_getFramesRead(stream);
        json.add("%s{\"beforeNs\":%lld,\"afterNs\":%lld,\"stampResult\":%d,\"stampFrame\":%lld,\"stampNs\":%lld,\"readCount\":%d,\"readAfter\":%lld,\"xruns\":%d}",
            rows ? "," : "", (long long)before, (long long)after, stamp_result,
            (long long)stamp_frame, (long long)stamp_ns, count, (long long)read_after, xrun);
        ++rows;
        if (count < 0) { result = count; break; }
        total_read += count;
        if (rows == 1 && delay_ms > 0) {
            int64_t delay_until = now_ns() + static_cast<int64_t>(delay_ms) * 1000000;
            while (!cancelled.load() && now_ns() < delay_until) usleep(1000);
        }
    }
    if (stream) {
        if (started) {
            stop_result = AAudioStream_requestStop(stream);
            if (stop_result == AAUDIO_OK && !cancelled.load())
                stop_result = wait_state(stream, AAUDIO_STREAM_STATE_STOPPED, 2000000000LL);
        }
        close_result = AAudioStream_close(stream);
    }
    json.add("],\"result\":%d,\"stopResult\":%d,\"closeResult\":%d,\"routeMatched\":%s,\"rate\":%d,\"channels\":%d,\"bufferFrames\":%d,\"rowCount\":%d,\"totalRead\":%lld,\"warmupNs\":%lld,\"traceElapsedNs\":%lld,\"cancelled\":%s}",
        result, stop_result, close_result, route_matches ? "true" : "false", rate, channels,
        capacity, rows, (long long)total_read, (long long)warmup,
        (long long)(now_ns() - trace_begin), cancelled.load() ? "true" : "false");
    return env->NewStringUTF(json.valid ? json.bytes : "{\"error\":\"bounded-output-overflow\"}");
}
