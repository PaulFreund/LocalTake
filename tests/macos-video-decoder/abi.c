// Apple SDK syntax only. Creates no decoder, pixel buffer, UI or device.
#include <VideoToolbox/VideoToolbox.h>
#include <CoreMedia/CoreMedia.h>
#include <CoreVideo/CoreVideo.h>
#include <stddef.h>
#include <stdint.h>

#define CHECK(value, expected) _Static_assert((value) == (expected), #value)
#define TYPE(value, expected) _Static_assert(__builtin_types_compatible_p(__typeof__(value), expected), #value)
CHECK(sizeof(CMTime), 24);
CHECK(offsetof(CMTime, value), 0);
CHECK(offsetof(CMTime, timescale), 8);
CHECK(offsetof(CMTime, flags), 12);
CHECK(offsetof(CMTime, epoch), 16);
TYPE(((CMTime *)0)->value, int64_t);
TYPE(((CMTime *)0)->timescale, int32_t);
TYPE(((CMTime *)0)->flags, uint32_t);
TYPE(((CMTime *)0)->epoch, int64_t);
CHECK(sizeof(CMSampleTimingInfo), 72);
CHECK(offsetof(CMSampleTimingInfo, duration), 0);
CHECK(offsetof(CMSampleTimingInfo, presentationTimeStamp), 24);
CHECK(offsetof(CMSampleTimingInfo, decodeTimeStamp), 48);
CHECK(sizeof(CGSize), 16);
CHECK(offsetof(CGSize, height), 8);
TYPE(((CGSize *)0)->width, double);
CHECK(sizeof(CMItemCount), sizeof(intptr_t));
CHECK(sizeof(CVPixelBufferLockFlags), 8);
CHECK(sizeof(Boolean), 1);
CHECK(kCMTimeFlags_Valid, 1);
CHECK(kVTDecodeInfo_Asynchronous, 1);
CHECK(kVTDecodeInfo_FrameDropped, 2);
CHECK(kVTDecodeInfo_ImageBufferModifiable, 4);
CHECK(kCMBlockBufferAssureMemoryNowFlag, 1);
CHECK(kCVPixelBufferLock_ReadOnly, 1);
CHECK(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, 0x34323076);

void localtake_mac_video_decoder_abi(void) {
    OSStatus (*create)(CFAllocatorRef, CMVideoFormatDescriptionRef,
        CFDictionaryRef, CFDictionaryRef, const VTDecompressionOutputCallbackRecord *,
        VTDecompressionSessionRef *) = VTDecompressionSessionCreate;
    OSStatus (*decode)(VTDecompressionSessionRef, CMSampleBufferRef,
        VTDecodeFrameFlags, VTDecodeInfoFlags *, VTDecompressionOutputHandler) = VTDecompressionSessionDecodeFrameWithOutputHandler;
    VTDecompressionOutputHandler block = ^(OSStatus status, VTDecodeInfoFlags flags,
        CVImageBufferRef image, CMTime pts, CMTime duration) {
        (void)status; (void)flags; (void)image; (void)pts; (void)duration;
    };
    OSStatus (*wait)(VTDecompressionSessionRef) = VTDecompressionSessionWaitForAsynchronousFrames;
    void (*invalidate)(VTDecompressionSessionRef) = VTDecompressionSessionInvalidate;
    OSStatus (*format)(CFAllocatorRef, size_t, const uint8_t * const *,
        const size_t *, int, CMFormatDescriptionRef *) = CMVideoFormatDescriptionCreateFromH264ParameterSets;
    CGSize (*dimensions)(CMVideoFormatDescriptionRef, Boolean, Boolean) = CMVideoFormatDescriptionGetPresentationDimensions;
    OSStatus (*data)(CFAllocatorRef, void *, size_t, CFAllocatorRef,
        const CMBlockBufferCustomBlockSource *, size_t, size_t,
        CMBlockBufferFlags, CMBlockBufferRef *) = CMBlockBufferCreateWithMemoryBlock;
    OSStatus (*replace)(const void *, CMBlockBufferRef, size_t, size_t) = CMBlockBufferReplaceDataBytes;
    OSStatus (*sample)(CFAllocatorRef, CMBlockBufferRef, CMFormatDescriptionRef,
        CMItemCount, CMItemCount, const CMSampleTimingInfo *, CMItemCount,
        const size_t *, CMSampleBufferRef *) = CMSampleBufferCreateReady;
    CFTypeRef (*attachment)(CVBufferRef, CFStringRef, CVAttachmentMode *) = CVBufferCopyAttachment;
    Boolean (*equal)(CFTypeRef, CFTypeRef) = CFEqual;
    CFStringRef keys[] = {
        kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder,
        kVTDecompressionPropertyKey_UsingHardwareAcceleratedVideoDecoder,
        kCVImageBufferTransferFunction_sRGB, kCVImageBufferYCbCrMatrix_ITU_R_601_4,
    };
    (void)create; (void)decode; (void)block; (void)wait; (void)invalidate;
    (void)format; (void)dimensions; (void)data; (void)replace; (void)sample;
    (void)attachment; (void)equal; (void)keys;
}
