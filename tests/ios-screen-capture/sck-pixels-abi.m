// Compile only; exact metadata constants/enum values used by the runtime path.
#import <Foundation/Foundation.h>
#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <ImageIO/ImageIO.h>
#pragma clang diagnostic error "-Wunguarded-availability-new"
#if __has_include(<ScreenCaptureKit/ScreenCaptureKit.h>)
#import <ScreenCaptureKit/ScreenCaptureKit.h>
_Static_assert(kCGImagePropertyOrientationUp == 1 &&
               kCGImagePropertyOrientationLeft == 8,
               "SCK orientation follows EXIF, not UIKit orientation");
void localtake_sck_pixels_contract(CMSampleBufferRef sample) {
    if (@available(iOS 27.0, *)) {
        _Static_assert(SCFrameStatusComplete == 0 && SCFrameStatusIdle == 1 &&
                       SCFrameStatusBlank == 2 && SCFrameStatusSuspended == 3 &&
                       SCFrameStatusStarted == 4 && SCFrameStatusStopped == 5,
                       "SCK status integers must match the scalar parser");
        CFArrayRef array = CMSampleBufferGetSampleAttachmentsArray(sample, false);
        if (array && CFGetTypeID(array) == CFArrayGetTypeID() && CFArrayGetCount(array) == 1) {
            CFDictionaryRef dictionary = CFArrayGetValueAtIndex(array, 0);
            if (dictionary && CFGetTypeID(dictionary) == CFDictionaryGetTypeID()) {
                CFTypeRef status = CFDictionaryGetValue(dictionary, (__bridge CFStringRef)SCStreamFrameInfoStatus);
                CFTypeRef orientation = CFDictionaryGetValue(dictionary, (__bridge CFStringRef)SCStreamFrameInfoVideoOrientation);
                (void)status; (void)orientation;
            }
        }
        CVPixelBufferRef pixel = CMSampleBufferGetImageBuffer(sample);
        CMFormatDescriptionRef format = CMSampleBufferGetFormatDescription(sample);
        CMTime pts = CMSampleBufferGetPresentationTimeStamp(sample);
        CMTime duration = CMSampleBufferGetDuration(sample);
        (void)pixel; (void)format; (void)pts; (void)duration;
    }
}
#endif
