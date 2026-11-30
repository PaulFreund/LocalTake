// Compile only: iOS27 geometry properties are size_t, independent of the
// unavailable Mac pixel-format/rate setters. No stream or sensor is opened.
#import <Foundation/Foundation.h>
#include <stddef.h>
#pragma clang diagnostic error "-Wunguarded-availability-new"
#if __has_include(<ScreenCaptureKit/ScreenCaptureKit.h>)
#import <ScreenCaptureKit/ScreenCaptureKit.h>
void localtake_sck_size_contract(id rawConfig, size_t expectedWidth, size_t expectedHeight) {
    if (@available(iOS 27.0, *)) {
        SCStreamConfiguration *config = rawConfig;
        _Static_assert(__builtin_types_compatible_p(__typeof__(config.width), size_t),
                       "Rust usize must match SCStreamConfiguration.width");
        _Static_assert(__builtin_types_compatible_p(__typeof__(config.height), size_t),
                       "Rust usize must match SCStreamConfiguration.height");
        config.width = expectedWidth;
        config.height = expectedHeight;
        size_t actualWidth = config.width;
        size_t actualHeight = config.height;
        BOOL exact = actualWidth == expectedWidth && actualHeight == expectedHeight;
        (void)exact;
    }
}
#endif
