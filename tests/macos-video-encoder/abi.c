// SDK syntax only. No compression session, pixel pool or source is created.
#include <VideoToolbox/VideoToolbox.h>
#include <CoreMedia/CoreMedia.h>
#include <CoreVideo/CoreVideo.h>
#include <stddef.h>
#include <stdint.h>
#include <TargetConditionals.h>
#if TARGET_OS_IOS
#include <dlfcn.h>
#endif

#define CHECK(value, expected) _Static_assert((value) == (expected), #value)
CHECK(sizeof(CMTime), 24);
CHECK(offsetof(CMTime, value), 0);
CHECK(offsetof(CMTime, timescale), 8);
CHECK(offsetof(CMTime, flags), 12);
CHECK(offsetof(CMTime, epoch), 16);
CHECK(sizeof(CMVideoDimensions), 8);
CHECK(sizeof(CMItemCount), sizeof(intptr_t));
CHECK(sizeof(CVPixelBufferLockFlags), 8);
CHECK(sizeof(Boolean), 1);
CHECK(kCMTimeFlags_Valid, 1);
CHECK(kVTEncodeInfo_Asynchronous, 1);
CHECK(kVTEncodeInfo_FrameDropped, 2);
CHECK(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, 0x34323076);
CHECK(kCMVideoCodecType_H264, 0x61766331);
CHECK(kCVAttachmentMode_ShouldPropagate, 1);

void localtake_mac_video_encoder_abi(void) {
    OSStatus (*create)(CFAllocatorRef, int32_t, int32_t, CMVideoCodecType,
        CFDictionaryRef, CFDictionaryRef, CFAllocatorRef,
        VTCompressionOutputCallback, void *, VTCompressionSessionRef *) = VTCompressionSessionCreate;
    OSStatus (*set)(VTSessionRef, CFStringRef, CFTypeRef) = VTSessionSetProperty;
    OSStatus (*copy)(VTSessionRef, CFStringRef, CFAllocatorRef, void *) = VTSessionCopyProperty;
    OSStatus (*prepare)(VTCompressionSessionRef) = VTCompressionSessionPrepareToEncodeFrames;
    CVPixelBufferPoolRef (*pool)(VTCompressionSessionRef) = VTCompressionSessionGetPixelBufferPool;
    OSStatus (*encode)(VTCompressionSessionRef, CVImageBufferRef, CMTime,
        CMTime, CFDictionaryRef, VTEncodeInfoFlags *, VTCompressionOutputHandler) = VTCompressionSessionEncodeFrameWithOutputHandler;
    VTCompressionOutputHandler block = ^(OSStatus status, VTEncodeInfoFlags flags, CMSampleBufferRef sample) { (void)status; (void)flags; (void)sample; };
    OSStatus (*complete)(VTCompressionSessionRef, CMTime) = VTCompressionSessionCompleteFrames;
    void (*invalidate)(VTCompressionSessionRef) = VTCompressionSessionInvalidate;
    CVReturn (*pixel)(CFAllocatorRef, CVPixelBufferPoolRef, CFDictionaryRef, CVPixelBufferRef *) = CVPixelBufferPoolCreatePixelBufferWithAuxAttributes;
    CVReturn (*lock)(CVPixelBufferRef, CVPixelBufferLockFlags) = CVPixelBufferLockBaseAddress;
    CVReturn (*unlock)(CVPixelBufferRef, CVPixelBufferLockFlags) = CVPixelBufferUnlockBaseAddress;
    size_t (*width)(CVPixelBufferRef) = CVPixelBufferGetWidth;
    size_t (*height)(CVPixelBufferRef) = CVPixelBufferGetHeight;
    OSType (*format)(CVPixelBufferRef) = CVPixelBufferGetPixelFormatType;
    size_t (*planes)(CVPixelBufferRef) = CVPixelBufferGetPlaneCount;
    size_t (*plane_width)(CVPixelBufferRef, size_t) = CVPixelBufferGetWidthOfPlane;
    size_t (*plane_height)(CVPixelBufferRef, size_t) = CVPixelBufferGetHeightOfPlane;
    size_t (*stride)(CVPixelBufferRef, size_t) = CVPixelBufferGetBytesPerRowOfPlane;
    void *(*base)(CVPixelBufferRef, size_t) = CVPixelBufferGetBaseAddressOfPlane;
    size_t (*size)(CVPixelBufferRef) = CVPixelBufferGetDataSize;
    void (*attach)(CVBufferRef, CFStringRef, CFTypeRef, CVAttachmentMode) = CVBufferSetAttachment;
    CFTypeRef (*copy_attachment)(CVBufferRef, CFStringRef, CVAttachmentMode *) = CVBufferCopyAttachment;
    Boolean (*equal)(CFTypeRef, CFTypeRef) = CFEqual;
    Boolean (*ready)(CMSampleBufferRef) = CMSampleBufferDataIsReady;
    CMItemCount (*samples)(CMSampleBufferRef) = CMSampleBufferGetNumSamples;
    CMTime (*pts)(CMSampleBufferRef) = CMSampleBufferGetPresentationTimeStamp;
    CMTime (*dts)(CMSampleBufferRef) = CMSampleBufferGetDecodeTimeStamp;
    CMTime (*duration)(CMSampleBufferRef) = CMSampleBufferGetDuration;
    CMFormatDescriptionRef (*description)(CMSampleBufferRef) = CMSampleBufferGetFormatDescription;
    CMBlockBufferRef (*data)(CMSampleBufferRef) = CMSampleBufferGetDataBuffer;
    FourCharCode (*subtype)(CMFormatDescriptionRef) = CMFormatDescriptionGetMediaSubType;
    CMVideoDimensions (*dimensions)(CMVideoFormatDescriptionRef) = CMVideoFormatDescriptionGetDimensions;
    OSStatus (*parameters)(CMFormatDescriptionRef, size_t, const uint8_t **,
        size_t *, size_t *, int *) = CMVideoFormatDescriptionGetH264ParameterSetAtIndex;
    size_t (*data_length)(CMBlockBufferRef) = CMBlockBufferGetDataLength;
    OSStatus (*copy_data)(CMBlockBufferRef, size_t, size_t, void *) = CMBlockBufferCopyDataBytes;
    CFTypeRef (*retain)(CFTypeRef) = CFRetain;
    void (*release)(CFTypeRef) = CFRelease;
#if TARGET_OS_IOS
    // Match the Rust lookup ABI at deployment 17.0. Only the data globals need
    // 17.4; keep checking their SDK types behind the same availability boundary.
    void *(*lookup)(void *, const char *) = dlsym;
    void *lookup_scope = RTLD_DEFAULT;
    if (__builtin_available(iOS 17.4, *)) {
        CFStringRef hardware_keys[] = {
            kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder,
            kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder,
        };
        (void)hardware_keys;
    }
    (void)lookup; (void)lookup_scope;
#endif
    CFStringRef keys[] = {
#if !TARGET_OS_IOS
        kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder,
        kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder,
#endif
        kVTCompressionPropertyKey_ProfileLevel, kVTProfileLevel_H264_Baseline_AutoLevel,
        kVTCompressionPropertyKey_AllowFrameReordering, kVTCompressionPropertyKey_RealTime,
        kVTCompressionPropertyKey_AverageBitRate, kVTCompressionPropertyKey_ExpectedFrameRate,
        kVTCompressionPropertyKey_MaxKeyFrameInterval, kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration,
        kVTCompressionPropertyKey_ColorPrimaries, kVTCompressionPropertyKey_TransferFunction,
        kVTCompressionPropertyKey_YCbCrMatrix, kVTEncodeFrameOptionKey_ForceKeyFrame,
        kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey, kCVPixelBufferHeightKey,
        kCVPixelBufferPoolAllocationThresholdKey,
        kCVImageBufferColorPrimariesKey, kCVImageBufferTransferFunctionKey, kCVImageBufferYCbCrMatrixKey,
        kCVImageBufferChromaLocationTopFieldKey, kCVImageBufferChromaLocation_Center,
        kCVImageBufferColorPrimaries_ITU_R_709_2, kCVImageBufferTransferFunction_ITU_R_709_2, kCVImageBufferYCbCrMatrix_ITU_R_709_2,
    };
    (void)create; (void)set; (void)copy; (void)prepare; (void)pool;
    (void)encode; (void)block; (void)complete; (void)invalidate; (void)pixel;
    (void)lock; (void)unlock; (void)width; (void)height; (void)format; (void)planes;
    (void)plane_width; (void)plane_height; (void)stride; (void)base; (void)size;
    (void)attach; (void)ready; (void)samples; (void)pts; (void)dts; (void)duration;
    (void)copy_attachment; (void)equal;
    (void)description; (void)data; (void)subtype; (void)dimensions; (void)parameters;
    (void)data_length; (void)copy_data; (void)retain; (void)release; (void)keys;
}
