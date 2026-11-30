// Compile against the actual macOS SDK only; never link or execute this file.
#import <AppKit/AppKit.h>
#import <Foundation/Foundation.h>

void localtake_lifecycle_sdk_contract(void);
void localtake_lifecycle_sdk_contract(void) {
    NSWorkspace *workspace = [NSWorkspace sharedWorkspace];
    NSNotificationCenter *center = [workspace notificationCenter];
    NSNotificationName names[] = { NSWorkspaceWillSleepNotification, NSWorkspaceDidWakeNotification };
    void (^publish)(NSNotification *) = ^(NSNotification *notification) { (void)notification; };
    for (unsigned int index = 0; index < 2; ++index) {
        id<NSObject> observer = [center addObserverForName:names[index] object:workspace queue:nil usingBlock:publish];
        [center removeObserver:observer name:names[index] object:workspace];
    }
}
