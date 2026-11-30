// Compile only. The simulator SDK may omit ScreenCaptureKit entirely.
// No SDK object is constructed, capture started or permission requested.
#import <Foundation/Foundation.h>
#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>

#pragma clang diagnostic error "-Wunguarded-availability-new"

#if __has_include(<ScreenCaptureKit/ScreenCaptureKit.h>)
#import <ScreenCaptureKit/ScreenCaptureKit.h>

// Keep new class types inside the runtime guard, including local declarations.
// Generic Objective-C arguments impose no iOS27-only type on an iOS17 caller.
void localtake_sck_contract(id raw_stream, id raw_picker, id raw_config, id raw_choice) {
    if (@available(iOS 27.0, *)) {
        SCStream *stream = (SCStream *)raw_stream;
        SCContentSharingPicker *picker = (SCContentSharingPicker *)raw_picker;
        SCStreamConfiguration *config = (SCStreamConfiguration *)raw_config;
        SCContentSharingPickerConfiguration *choice = (SCContentSharingPickerConfiguration *)raw_choice;
        CMClockRef clock = stream.synchronizationClock;
        CMTime host = CMClockGetTime(CMClockGetHostTimeClock());
        config.capturesAudio = NO;
        choice.showsMicrophoneControl = NO;
        [picker presentPickerForCurrentApplication];
        (void)clock;
        (void)host;
    }
}
int localtake_sck_sdk_present(void) { return 1; }
#else
void localtake_sck_contract(id raw_stream, id raw_picker, id raw_config, id raw_choice) {
    (void)raw_stream;
    (void)raw_picker;
    (void)raw_config;
    (void)raw_choice;
}
int localtake_sck_sdk_present(void) { return 0; }
#endif
