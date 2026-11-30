// Compile-only contract for the chunky BGRA path and explicitly named sRGB.
#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <CoreGraphics/CoreGraphics.h>
#pragma clang diagnostic error "-Wunguarded-availability-new"
_Static_assert(kCVPixelFormatType_32BGRA == 0x42475241, "32-bit BGRA fourcc");
void localtake_sck_bgra_contract(CVPixelBufferRef pixel) {
    size_t planes = CVPixelBufferGetPlaneCount(pixel);
    size_t stride = CVPixelBufferGetBytesPerRow(pixel);
    size_t bytes = CVPixelBufferGetDataSize(pixel);
    CFTypeRef space = CVBufferCopyAttachment(pixel, kCVImageBufferCGColorSpaceKey, NULL);
    if (space) {
        if (CFGetTypeID(space) == CGColorSpaceGetTypeID()) {
            CFStringRef name = CGColorSpaceCopyName((CGColorSpaceRef)space);
            if (name) { (void)CFEqual(name, kCGColorSpaceSRGB); CFRelease(name); }
        }
        CFRelease(space);
    }
    if (CVPixelBufferLockBaseAddress(pixel, kCVPixelBufferLock_ReadOnly) == kCVReturnSuccess) {
        void *base = CVPixelBufferGetBaseAddress(pixel);
        (void)base;
        CVReturn status = CVPixelBufferUnlockBaseAddress(pixel, kCVPixelBufferLock_ReadOnly);
        (void)status;
    }
    (void)planes; (void)stride; (void)bytes;
}
