// Compile only against the owning host's real iPhoneOS / simulator SDK.
// No executable, sample capture, permission dialog or recorder is started.
#import <ReplayKit/ReplayKit.h>
#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#include <stddef.h>

_Static_assert(sizeof(NSInteger) == 8, "arm64 sample-kind ABI");
_Static_assert(sizeof(RPSampleBufferType) == sizeof(NSInteger), "sample-kind enum ABI");
_Static_assert(RPSampleBufferTypeVideo == 1, "video sample kind");
_Static_assert(RPSampleBufferTypeAudioApp == 2, "app-audio sample kind");
_Static_assert(RPSampleBufferTypeAudioMic == 3, "microphone sample kind");
_Static_assert(sizeof(BOOL) == 1, "Objective-C BOOL ABI");
_Static_assert(sizeof(CMTime) == 24 && offsetof(CMTime, value) == 0 &&
    offsetof(CMTime, timescale) == 8 && offsetof(CMTime, flags) == 12 &&
    offsetof(CMTime, epoch) == 16, "shared CoreMedia time ABI");
_Static_assert(sizeof(CVPixelBufferLockFlags) == 8, "pixel lock flags ABI");
_Static_assert(kCVPixelBufferLock_ReadOnly == 1, "read-only lock flag");
_Static_assert(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange == 0x34323076 &&
    kCVPixelFormatType_420YpCbCr8BiPlanarFullRange == 0x34323066, "NV12 range codes");

__attribute__((unused)) static void declarations(RPScreenRecorder *recorder) {
    RPScreenRecorder *shared = [RPScreenRecorder sharedRecorder];
    BOOL available = recorder.isAvailable;
    BOOL recording = recorder.isRecording;
    recorder.microphoneEnabled = NO;
    recorder.cameraEnabled = NO;
    BOOL microphone = recorder.isMicrophoneEnabled;
    BOOL camera = recorder.isCameraEnabled;
    id<RPScreenRecorderDelegate> delegate = recorder.delegate;
    void (^samples)(CMSampleBufferRef, RPSampleBufferType, NSError *) =
        ^(CMSampleBufferRef sample, RPSampleBufferType kind, NSError *error) {
            (void)sample; (void)kind; (void)error;
        };
    void (^completion)(NSError *) = ^(NSError *error) { (void)error; };
    [recorder startCaptureWithHandler:samples completionHandler:completion];
    [recorder stopCaptureWithHandler:completion];
    (void)shared; (void)available; (void)recording;
    (void)microphone; (void)camera; (void)delegate;
}

__attribute__((unused)) static void frame_declarations(CMSampleBufferRef sample,
    CVPixelBufferRef pixel, CMFormatDescriptionRef description) {
    Boolean valid = CMSampleBufferIsValid(sample);
    Boolean ready = CMSampleBufferDataIsReady(sample);
    CMItemCount samples = CMSampleBufferGetNumSamples(sample);
    CMTime pts = CMSampleBufferGetPresentationTimeStamp(sample);
    CMTime duration = CMSampleBufferGetDuration(sample);
    CVImageBufferRef image = CMSampleBufferGetImageBuffer(sample);
    CMFormatDescriptionRef format = CMSampleBufferGetFormatDescription(sample);
    FourCharCode type = CMFormatDescriptionGetMediaType(description);
    FourCharCode subtype = CMFormatDescriptionGetMediaSubType(description);
    CMVideoDimensions dimensions = CMVideoFormatDescriptionGetDimensions(description);
    CMAttachmentMode mode = 0;
    CFTypeRef orientation = CMGetAttachment(sample,
        (__bridge CFStringRef)RPVideoSampleOrientationKey, &mode);
    CFTypeID identity = CVPixelBufferGetTypeID();
    CVReturn locked = CVPixelBufferLockBaseAddress(pixel, kCVPixelBufferLock_ReadOnly);
    size_t width = CVPixelBufferGetWidth(pixel), height = CVPixelBufferGetHeight(pixel);
    OSType pixel_format = CVPixelBufferGetPixelFormatType(pixel);
    size_t planes = CVPixelBufferGetPlaneCount(pixel);
    size_t plane_width = CVPixelBufferGetWidthOfPlane(pixel, 0);
    size_t plane_height = CVPixelBufferGetHeightOfPlane(pixel, 0);
    size_t stride = CVPixelBufferGetBytesPerRowOfPlane(pixel, 0);
    void *base = CVPixelBufferGetBaseAddressOfPlane(pixel, 0);
    size_t bytes = CVPixelBufferGetDataSize(pixel);
    CVAttachmentMode attachment_mode = 0;
    CFTypeRef primaries = CVBufferCopyAttachment(pixel, kCVImageBufferColorPrimariesKey, &attachment_mode);
    CFTypeRef transfer = CVBufferCopyAttachment(pixel, kCVImageBufferTransferFunctionKey, &attachment_mode);
    CFTypeRef matrix = CVBufferCopyAttachment(pixel, kCVImageBufferYCbCrMatrixKey, &attachment_mode);
    if (primaries) CFRelease(primaries);
    if (transfer) CFRelease(transfer);
    if (matrix) CFRelease(matrix);
    CVReturn unlocked = CVPixelBufferUnlockBaseAddress(pixel, kCVPixelBufferLock_ReadOnly);
    (void)valid; (void)ready; (void)samples; (void)pts; (void)duration;
    (void)image; (void)format; (void)type; (void)subtype; (void)dimensions;
    (void)orientation; (void)identity; (void)locked; (void)width; (void)height;
    (void)pixel_format; (void)planes; (void)plane_width; (void)plane_height;
    (void)stride; (void)base; (void)bytes; (void)unlocked;
}
