// Syntax-only Apple SDK contract. Never link/run or open/request a camera.
#import <AVFoundation/AVFoundation.h>
#import <Foundation/Foundation.h>
#include <dlfcn.h>
#include <stdint.h>
_Static_assert(sizeof(AVAuthorizationStatus)==sizeof(intptr_t),"authorization NSInteger ABI");
_Static_assert(sizeof(AVCaptureDevicePosition)==sizeof(intptr_t),"position NSInteger ABI");
_Static_assert(AVCaptureDevicePositionUnspecified==0,"unspecified position");
_Static_assert(AVAuthorizationStatusNotDetermined==0&&AVAuthorizationStatusRestricted==1&&AVAuthorizationStatusDenied==2&&AVAuthorizationStatusAuthorized==3,"authorization values");
_Static_assert(sizeof(BOOL)==1,"Objective-C BOOL ABI");
_Static_assert((intptr_t)RTLD_DEFAULT==-2,"Darwin default lookup handle");
void localtake_camera_inventory_sdk_contract(void);
void localtake_camera_inventory_sdk_contract(void) {
    AVAuthorizationStatus status=[AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeVideo];
    NSArray<AVCaptureDeviceType> *types=@[AVCaptureDeviceTypeBuiltInWideAngleCamera];
    AVCaptureDeviceDiscoverySession *session=[AVCaptureDeviceDiscoverySession discoverySessionWithDeviceTypes:types mediaType:AVMediaTypeVideo position:AVCaptureDevicePositionUnspecified];
    NSArray<AVCaptureDevice *> *devices=session.devices;
    if(devices.count){
        AVCaptureDevice *device=[devices objectAtIndex:0];
        BOOL connected=device.connected,suspended=device.suspended;
        NSString *identifier=device.uniqueID,*name=device.localizedName;
        NSUInteger length=identifier.length;
        if(length)(void)[identifier characterAtIndex:0];
        (void)connected;(void)suspended;(void)name;
    }
    void *(*symbol)(void *,const char *)=dlsym;
    (void)symbol(RTLD_DEFAULT,"AVCaptureDeviceTypeExternal");
    (void)symbol(RTLD_DEFAULT,"AVCaptureDeviceTypeExternalUnknown");
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 140000
    if(@available(macOS 14.0,*)){AVCaptureDeviceType external=AVCaptureDeviceTypeExternal;(void)external;}
#endif
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    AVCaptureDeviceType legacy=AVCaptureDeviceTypeExternalUnknown;
#pragma clang diagnostic pop
    (void)legacy;(void)status;
}
