// Compile only against actual Apple SDK. Never links, presents or captures.
#import <Foundation/Foundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#include <dlfcn.h>
_Static_assert(sizeof(NSInteger)==sizeof(int64_t), "NSInteger ABI");
_Static_assert(sizeof(NSUInteger)==sizeof(uint64_t), "NSUInteger ABI");
_Static_assert(sizeof(NSOperatingSystemVersion)==3*sizeof(NSInteger), "OS version ABI");
_Static_assert(RTLD_LAZY==1, "dynamic loader flag");
_Static_assert(SCContentSharingPickerModeSingleWindow==1, "single window bit");
_Static_assert(SCContentSharingPickerModeSingleDisplay==(1<<4), "single display bit");
_Static_assert(SCShareableContentStyleWindow==1 && SCShareableContentStyleDisplay==2, "content style values");
API_AVAILABLE(macos(14.0))
@interface LocalTakeScreenPickerContract : NSObject<SCContentSharingPickerObserver>
@end
@implementation LocalTakeScreenPickerContract
- (void)contentSharingPicker:(SCContentSharingPicker *)picker didUpdateWithFilter:(SCContentFilter *)filter forStream:(SCStream *)stream { (void)picker; (void)filter; (void)stream; }
- (void)contentSharingPicker:(SCContentSharingPicker *)picker didCancelForStream:(SCStream *)stream { (void)picker; (void)stream; }
- (void)contentSharingPickerStartDidFailWithError:(NSError *)error { (void)error; }
@end
API_AVAILABLE(macos(14.0))
void localtake_screen_picker_contract(void);
API_AVAILABLE(macos(14.0))
void localtake_screen_picker_contract(void) {
    SCContentSharingPicker *picker=[SCContentSharingPicker sharedPicker];
    SCContentSharingPickerConfiguration *before=picker.defaultConfiguration;
    SCContentSharingPickerConfiguration *configuration=[before copy];
    configuration.allowedPickerModes=SCContentSharingPickerModeSingleWindow;
    configuration.allowsChangingSelectedContent=NO;
    SCContentSharingPickerMode modes=configuration.allowedPickerModes;
    BOOL changes=configuration.allowsChangingSelectedContent;
    BOOL active=picker.isActive;
    LocalTakeScreenPickerContract *observer=[LocalTakeScreenPickerContract new];
    picker.defaultConfiguration=configuration;
    [picker addObserver:observer];
    picker.active=YES;
    [picker presentPickerUsingContentStyle:SCShareableContentStyleWindow];
    SCContentFilter *filter=nil;
    SCShareableContentStyle style=filter.style;
    [picker removeObserver:observer];
    picker.active=NO;
    picker.defaultConfiguration=before;
    NSOperatingSystemVersion version=NSProcessInfo.processInfo.operatingSystemVersion;
    void *(*loader)(const char *,int)=dlopen;
    (void)modes; (void)changes; (void)active; (void)style; (void)version; (void)loader;
}
