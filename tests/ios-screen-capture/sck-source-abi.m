// Compile only: the private source's complete iOS API surface. No code is run.
#import <Foundation/Foundation.h>
#import <CoreMedia/CoreMedia.h>
#import <dispatch/dispatch.h>
#pragma clang diagnostic error "-Wunguarded-availability-new"
#if __has_include(<ScreenCaptureKit/ScreenCaptureKit.h>)
#import <ScreenCaptureKit/ScreenCaptureKit.h>
void localtake_sck_source_contract(id rawPicker, id rawFilter, id rawConfig,
                                 id rawStream, id rawObserver, id rawOutput,
                                 dispatch_queue_t queue) {
    if (@available(iOS 27.0, *)) {
        NSOperatingSystemVersion version = {27, 0, 0};
        BOOL modern = [[NSProcessInfo processInfo] isOperatingSystemAtLeastVersion:version];
        SCContentSharingPicker *picker = (SCContentSharingPicker *)rawPicker;
        SCContentFilter *filter = (SCContentFilter *)rawFilter;
        SCStreamConfiguration *config = (SCStreamConfiguration *)rawConfig;
        SCStream *stream = (SCStream *)rawStream;
        SCContentSharingPickerConfiguration *choice = [picker.defaultConfiguration copy];
        BOOL available = picker.available;
        BOOL active = picker.active;
        choice.showsMicrophoneControl = NO;
        choice.showsCameraControl = NO;
        BOOL microphoneControl = choice.showsMicrophoneControl;
        BOOL cameraControl = choice.showsCameraControl;
        picker.defaultConfiguration = choice;
        [picker addObserver:(id<SCContentSharingPickerObserver>)rawObserver];
        [picker removeObserver:(id<SCContentSharingPickerObserver>)rawObserver];
        picker.active = YES;
        [picker presentPickerForCurrentApplication];
        BOOL microphone = filter.microphoneEnabled;
        BOOL camera = filter.cameraEnabled;
        config.capturesAudio = NO;
        BOOL audio = config.capturesAudio;
        SCStream *created = [[SCStream alloc] initWithFilter:filter configuration:config delegate:nil];
        BOOL added = [stream addStreamOutput:(id<SCStreamOutput>)rawOutput
                                       type:SCStreamOutputTypeScreen
                         sampleHandlerQueue:queue error:NULL];
        BOOL removed = [stream removeStreamOutput:(id<SCStreamOutput>)rawOutput
                                             type:SCStreamOutputTypeScreen error:NULL];
        [stream startCaptureWithCompletionHandler:^(NSError *error) { (void)error; }];
        [stream stopCaptureWithCompletionHandler:^(NSError *error) { (void)error; }];
        BOOL capturing = stream.capturing;
        CMClockRef clock = stream.synchronizationClock;
        (void)available; (void)active; (void)microphoneControl; (void)cameraControl;
        (void)microphone; (void)camera; (void)audio; (void)created;
        (void)added; (void)removed; (void)capturing; (void)clock; (void)modern;
    }
}
#endif
