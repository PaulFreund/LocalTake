// Syntax-only SDK contract. Never link or execute; never requests permission.
#import <AVFoundation/AVFoundation.h>
#import <Foundation/Foundation.h>
#import <Security/Security.h>
#import <Security/SecTask.h>
#include <stdint.h>
_Static_assert(sizeof(AVAuthorizationStatus) == sizeof(intptr_t), "NSInteger ABI");
_Static_assert(AVAuthorizationStatusNotDetermined == 0, "not determined");
_Static_assert(AVAuthorizationStatusRestricted == 1, "restricted");
_Static_assert(AVAuthorizationStatusDenied == 2, "denied");
_Static_assert(AVAuthorizationStatusAuthorized == 3, "authorized");
_Static_assert(sizeof(BOOL) == 1, "Objective-C BOOL block ABI");
_Static_assert(kSecCodeSignatureRuntime == 0x10000, "runtime signature flag");
_Static_assert(sizeof(SecCSFlags) == sizeof(uint32_t), "Security flags ABI");
void localtake_microphone_preflight_sdk_contract(void);
void localtake_microphone_preflight_sdk_contract(void) {
    AVAuthorizationStatus status = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    AVAuthorizationStatus cameraStatus = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeVideo];
    id value = [[NSBundle mainBundle] objectForInfoDictionaryKey:@"NSMicrophoneUsageDescription"];
    if ([value isKindOfClass:[NSString class]]) { (void)[(NSString *)value length]; }
    id cameraPurpose = [[NSBundle mainBundle] objectForInfoDictionaryKey:@"NSCameraUsageDescription"];
    if ([cameraPurpose isKindOfClass:[NSString class]]) { (void)[(NSString *)cameraPurpose length]; }
    NSString *identifier = [[NSBundle mainBundle] bundleIdentifier];
    NSString *bundle = [[NSBundle mainBundle] bundlePath];
    NSString *executable = [[NSBundle mainBundle] executablePath];
    void (^reply)(BOOL) = ^(BOOL granted) { (void)granted; };
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:reply];
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeVideo completionHandler:reply];
    CFStringRef cameraEntitlement = CFSTR("com.apple.security.device.camera");
    SecTaskRef (*task)(CFAllocatorRef) = SecTaskCreateFromSelf;
    CFTypeRef (*entitlement)(SecTaskRef, CFStringRef, CFErrorRef *) = SecTaskCopyValueForEntitlement;
    OSStatus (*self)(SecCSFlags, SecCodeRef *) = SecCodeCopySelf;
    OSStatus (*valid)(SecCodeRef, SecCSFlags, SecRequirementRef) = SecCodeCheckValidity;
    OSStatus (*signing)(SecStaticCodeRef, SecCSFlags, CFDictionaryRef *) = SecCodeCopySigningInformation;
    CFStringRef flags = kSecCodeInfoFlags;
    (void)identifier; (void)bundle; (void)executable;
    (void)task; (void)entitlement; (void)self; (void)valid; (void)signing; (void)flags;
    (void)status; (void)cameraStatus; (void)cameraEntitlement;
}
