// Compile only against the actual SDK. This function is never linked or run.
#import <AppKit/AppKit.h>
#import <Foundation/Foundation.h>
#import <Security/SecTask.h>
#include <stdint.h>

_Static_assert(sizeof(NSModalResponse) == sizeof(intptr_t), "modal response ABI");
_Static_assert(NSModalResponseOK == 1, "OK");
_Static_assert(NSModalResponseCancel == 0, "Cancel");
_Static_assert(NSModalResponseAbort == -1001, "Abort");
_Static_assert(NSModalResponseStop == -1000, "Stop");
_Static_assert(sizeof(SecTaskRef) == sizeof(void *), "opaque task reference");
_Static_assert(sizeof(CFTypeRef) == sizeof(void *), "CF reference");

void localtake_folder_sdk_contract(NSOpenPanel *panel, NSView *view, NSURL *url,
                                  NSString *title, char *bytes, NSUInteger size) {
    NSWindow *owner = view.window;
    panel.canChooseDirectories = YES;
    panel.canChooseFiles = NO;
    panel.allowsMultipleSelection = NO;
    panel.canCreateDirectories = NO;
    panel.treatsFilePackagesAsDirectories = NO;
    panel.title = title;
    panel.prompt = @"Ordner verwenden";
    panel.directoryURL = [NSURL fileURLWithPath:title isDirectory:YES];
    NSModalResponse response = [panel runModal];
    NSArray<NSURL *> *urls = panel.URLs;
    NSURL *selected = urls.firstObject;
    BOOL file = selected.isFileURL;
    BOOL converted = [url getFileSystemRepresentation:bytes maxLength:size];
    [panel cancel:nil];
    SecTaskRef (*create)(CFAllocatorRef) = SecTaskCreateFromSelf;
    CFTypeRef (*entitlement)(SecTaskRef, CFStringRef, CFErrorRef *) = SecTaskCopyValueForEntitlement;
    (void)owner; (void)response; (void)file; (void)converted;
    (void)create; (void)entitlement;
}
