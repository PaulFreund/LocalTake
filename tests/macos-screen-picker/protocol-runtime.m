#import <Foundation/Foundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>

// Export references so clang emits the real SDK's protocol metadata even when
// no application framework has registered it. No observer implementation,
// picker, stream, source or permission request is supplied by this fixture.
__attribute__((visibility("default")))
Protocol *LocalTakeScreenProtocol(unsigned int index) {
    if (@available(macOS 14.0, *)) {
        switch (index) {
            case 0: return @protocol(SCContentSharingPickerObserver);
            case 1: return @protocol(SCStreamOutput);
            case 2: return @protocol(SCStreamDelegate);
        }
    }
    return nil;
}
