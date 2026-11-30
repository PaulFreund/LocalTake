#import <Foundation/Foundation.h>
#import <UIKit/UIKit.h>
#import <AVFAudio/AVFAudio.h>
#include <AudioToolbox/AudioToolbox.h>
#include <mach/mach_time.h>
#include <stddef.h>

// Shared queue layouts are checked against the actual iOS SDK, compile only.
_Static_assert(sizeof(AudioStreamBasicDescription) == 40, "ASBD layout");
_Static_assert(offsetof(AudioStreamBasicDescription, mChannelsPerFrame) == 28, "channel offset");
_Static_assert(sizeof(SMPTETime) == 24, "SMPTETime layout");
_Static_assert(sizeof(AudioTimeStamp) == 64, "timestamp layout");
_Static_assert(offsetof(AudioTimeStamp, mHostTime) == 8, "host time offset");
_Static_assert(offsetof(AudioTimeStamp, mFlags) == 56, "time flags offset");
_Static_assert(sizeof(AudioQueueBuffer) == 56, "64-bit queue buffer");
_Static_assert(offsetof(AudioQueueBuffer, mAudioData) == 8, "buffer data offset");
_Static_assert(offsetof(AudioQueueBuffer, mAudioDataByteSize) == 16, "buffer size offset");
_Static_assert(offsetof(AudioQueueBuffer, mPacketDescriptions) == 40, "description offset");
_Static_assert(offsetof(AudioQueueBuffer, mPacketDescriptionCount) == 48, "description count offset");
_Static_assert(sizeof(AudioStreamPacketDescription) == 16, "packet description");
_Static_assert(sizeof(mach_timebase_info_data_t) == 8, "mach timebase");
_Static_assert(sizeof(Boolean) == 1, "AudioQueue Boolean");
_Static_assert(kAudioFormatLinearPCM == 0x6c70636d, "LPCM");
_Static_assert((kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked) == 9, "interleaved F32");
_Static_assert(kAudioTimeStampSampleTimeValid == 1 && kAudioTimeStampHostTimeValid == 2, "timestamp flags");
_Static_assert(kAudioQueueProperty_StreamDescription == 0x61716674, "ASBD property");
_Static_assert(kAudioQueueProperty_IsRunning == 0x6171726e, "running property");
typedef void (^LocalTakeIOSInputBlock)(AudioQueueRef, AudioQueueBufferRef,
    const AudioTimeStamp *, UInt32, const AudioStreamPacketDescription *);
_Static_assert(__builtin_types_compatible_p(LocalTakeIOSInputBlock, AudioQueueInputCallbackBlock), "input block");
typedef OSStatus (*LocalTakeIOSNewInput)(AudioQueueRef *, const AudioStreamBasicDescription *,
    UInt32, dispatch_queue_t, AudioQueueInputCallbackBlock);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueNewInputWithDispatchQueue), LocalTakeIOSNewInput), "input constructor");

typedef void (^LocalTakeIOSOutputBlock)(AudioQueueRef, AudioQueueBufferRef);
_Static_assert(__builtin_types_compatible_p(LocalTakeIOSOutputBlock, AudioQueueOutputCallbackBlock), "output block");
typedef OSStatus (*LocalTakeIOSNewOutput)(AudioQueueRef *, const AudioStreamBasicDescription *,
    UInt32, dispatch_queue_t, AudioQueueOutputCallbackBlock);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueNewOutputWithDispatchQueue), LocalTakeIOSNewOutput), "output constructor");
typedef OSStatus (*LocalTakeIOSDispose)(AudioQueueRef, Boolean);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueDispose), LocalTakeIOSDispose), "dispose");
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueStop), LocalTakeIOSDispose), "stop");
typedef OSStatus (*LocalTakeIOSAllocate)(AudioQueueRef, UInt32, AudioQueueBufferRef *);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueAllocateBuffer), LocalTakeIOSAllocate), "allocate");
typedef OSStatus (*LocalTakeIOSEnqueue)(AudioQueueRef, AudioQueueBufferRef, UInt32, const AudioStreamPacketDescription *);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueEnqueueBuffer), LocalTakeIOSEnqueue), "enqueue");
typedef OSStatus (*LocalTakeIOSStart)(AudioQueueRef, const AudioTimeStamp *);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueStart), LocalTakeIOSStart), "start");
typedef OSStatus (*LocalTakeIOSGet)(AudioQueueRef, AudioQueuePropertyID, void *, UInt32 *);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueGetProperty), LocalTakeIOSGet), "property read");
typedef void (*LocalTakeIOSListener)(void *, AudioQueueRef, AudioQueuePropertyID);
typedef OSStatus (*LocalTakeIOSAddListener)(AudioQueueRef, AudioQueuePropertyID, AudioQueuePropertyListenerProc, void *);
_Static_assert(__builtin_types_compatible_p(LocalTakeIOSListener, AudioQueuePropertyListenerProc), "listener callback");
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueAddPropertyListener), LocalTakeIOSAddListener), "listener registration");

_Static_assert(__builtin_types_compatible_p(
                   __typeof__(((AVAudioSession *)nil).inputNumberOfChannels), NSInteger),
               "AVAudioSession input channel count uses signed NSInteger");
_Static_assert(AVAudioSessionSetActiveOptionNotifyOthersOnDeactivation == 1,
               "Deactivation option ABI");

// Compile only; this function is never linked or run by the SDK check.
void localtake_ios_input_abi(AVAudioSessionPortDescription *selected) {
    AVAudioSession *session = AVAudioSession.sharedInstance;
    NSError *error = nil;
    BOOL ok = [session setCategory:AVAudioSessionCategoryRecord
                             mode:AVAudioSessionModeMeasurement options:0 error:&error];
    ok = [session setActive:YES withOptions:0 error:&error];
    ok = [session setPreferredInput:selected error:&error];
    (void)session.category;
    (void)session.mode;
    (void)session.categoryOptions;
    (void)session.preferredInput;
    (void)session.sampleRate;
    NSInteger channels = session.inputNumberOfChannels;
    (void)channels;
    ok = [session setPreferredInput:nil error:&error];
    ok = [session setActive:NO withOptions:AVAudioSessionSetActiveOptionNotifyOthersOnDeactivation
                     error:&error];
    ok = [session setCategory:AVAudioSessionCategorySoloAmbient
                         mode:AVAudioSessionModeDefault options:0 error:&error];
    (void)ok;
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    NSNotificationName names[] = {
        AVAudioSessionRouteChangeNotification, AVAudioSessionInterruptionNotification,
        AVAudioSessionMediaServicesWereLostNotification, AVAudioSessionMediaServicesWereResetNotification,
    };
    for (NSUInteger i = 0; i < sizeof(names) / sizeof(names[0]); ++i) {
        id observer = [center addObserverForName:names[i] object:session queue:nil
                                     usingBlock:^(NSNotification *notification) { (void)notification; }];
        [center removeObserver:observer];
    }
}

_Static_assert(sizeof(AVAudioApplicationRecordPermission) == sizeof(NSInteger),
               "AVAudioApplication recordPermission uses signed NSInteger");
_Static_assert(__builtin_types_compatible_p(__typeof__(((AVAudioSession *)nil).outputNumberOfChannels), NSInteger),
               "AVAudioSession output channel count uses signed NSInteger");
// Compile only. Sharing category does not start or implicitly authorize IO.
void localtake_ios_duplex_abi(void) {
    AVAudioSession *session = AVAudioSession.sharedInstance;
    NSError *error = nil;
    (void)[session setCategory:AVAudioSessionCategoryPlayAndRecord
                         mode:AVAudioSessionModeMeasurement options:0 error:&error];
    NSArray<AVAudioSessionPortDescription *> *outputs = session.currentRoute.outputs;
    (void)outputs.count;
    NSInteger channels = session.outputNumberOfChannels;
    (void)channels;
}
// Compile only. Receive-only policy never queries/requests record permission,
// reads availableInputs, or sets an input preference. Default supports playback.
void localtake_ios_playback_abi(void) {
    AVAudioSession *session = AVAudioSession.sharedInstance;
    NSError *error = nil;
    (void)[session setCategory:AVAudioSessionCategoryPlayback
                         mode:AVAudioSessionModeDefault options:0 error:&error];
    NSArray<AVAudioSessionPortDescription *> *outputs = session.currentRoute.outputs;
    (void)outputs.count;
    NSInteger channels = session.outputNumberOfChannels;
    (void)channels;
}
_Static_assert(AVAudioApplicationRecordPermissionUndetermined == 0x756e6474,
               "Undetermined ABI");
_Static_assert(AVAudioApplicationRecordPermissionDenied == 0x64656e79,
               "Denied ABI");
_Static_assert(AVAudioApplicationRecordPermissionGranted == 0x67726e74,
               "Granted ABI");

// Compile only: no actual session activation, audio IO or permission prompt.
void localtake_ios_audio_abi(void) {
    AVAudioApplication *application = AVAudioApplication.sharedInstance;
    AVAudioApplicationRecordPermission permission = application.recordPermission;
    (void)permission;
    [AVAudioApplication requestRecordPermissionWithCompletionHandler:^(BOOL granted) {
        (void)granted;
    }];
    AVAudioSession *session = AVAudioSession.sharedInstance;
    AVAudioSessionRouteDescription *route = session.currentRoute;
    NSArray<AVAudioSessionPortDescription *> *arrays[] = {
        route.inputs, route.outputs, session.availableInputs,
    };
    for (NSUInteger a = 0; a < sizeof(arrays) / sizeof(arrays[0]); ++a) {
        for (AVAudioSessionPortDescription *port in arrays[a]) {
            (void)port.UID;
            (void)port.portName;
            (void)port.portType;
        }
    }
    (void)[NSBundle.mainBundle objectForInfoDictionaryKey:@"NSMicrophoneUsageDescription"];
}

@interface LocalTakeIOSCopyABI : UIDocumentPickerViewController <UIDocumentPickerDelegate>
@end
@implementation LocalTakeIOSCopyABI
- (void)viewDidDisappear:(BOOL)animated {
    [super viewDidDisappear:animated];
    (void)self.presentingViewController;
    (void)self.isBeingDismissed;
}
- (void)documentPicker:(UIDocumentPickerViewController *)picker
    didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    (void)picker;
    (void)urls.count;
}
- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)picker {
    (void)picker;
}
@end

// Real SDK headers are required; never execute this compile-only function.
void localtake_ios_documents_abi(UIView *view, NSURL *source) {
    UIWindow *window = view.window;
    (void)window.windowScene.activationState;
    UIViewController *parent = window.rootViewController;
    LocalTakeIOSCopyABI *picker = [[LocalTakeIOSCopyABI alloc]
        initForExportingURLs:@[source] asCopy:YES];
    picker.delegate = picker;
    picker.allowsMultipleSelection = NO;
    picker.modalInPresentation = YES;
    [parent presentViewController:picker animated:NO completion:nil];
    [picker dismissViewControllerAnimated:NO completion:^{
        picker.delegate = nil;
    }];
}

// Real-SDK compile check only. This function is never linked or executed.
void localtake_ios_lifecycle_abi(void) {
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    NSNotificationName names[] = {
        UISceneWillConnectNotification, UISceneDidActivateNotification,
        UISceneWillDeactivateNotification, UISceneDidEnterBackgroundNotification,
        UISceneDidDisconnectNotification,
    };
    for (NSUInteger i = 0; i < sizeof(names) / sizeof(names[0]); ++i) {
        id observer = [center addObserverForName:names[i] object:nil queue:nil
                                     usingBlock:^(NSNotification *notification) {
            if ([notification.object isKindOfClass:UIWindowScene.class]) {
                UIWindowScene *scene = notification.object;
                (void)[scene.session.role isEqualToString:UIWindowSceneSessionRoleApplication];
            }
        }];
        [center removeObserver:observer name:names[i] object:nil];
    }
    NSArray<NSString *> *paths = NSSearchPathForDirectoriesInDomains(
        NSApplicationSupportDirectory, NSUserDomainMask, YES);
    if (paths.count == 1) { (void)[paths objectAtIndex:0].UTF8String; }
    NSArray<NSString *> *documents = NSSearchPathForDirectoriesInDomains(
        NSDocumentDirectory, NSUserDomainMask, YES);
    if (documents.count == 1) { (void)[documents objectAtIndex:0].UTF8String; }
}

// Main-thread exceptional-close pump. Compile only against the actual SDK.
#include <CoreFoundation/CoreFoundation.h>
typedef SInt32 (*LocalTakeIOSRunLoop)(CFStringRef, CFTimeInterval, Boolean);
_Static_assert(__builtin_types_compatible_p(__typeof__(&CFRunLoopRunInMode), LocalTakeIOSRunLoop), "run-loop pump ABI");
_Static_assert(sizeof(Boolean) == 1 && sizeof(SInt32) == 4 && sizeof(CFTimeInterval) == 8, "run-loop scalar ABI");
void localtake_ios_close_abi(void) {
    CFStringRef mode = kCFRunLoopDefaultMode;
    (void)CFRunLoopRunInMode(mode, 0.01, (Boolean)1);
}
