// Compile only with the selected Apple SDK; never link/run/open a sensor.
#import <AVFoundation/AVFoundation.h>
#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <UIKit/UIKit.h>
#import <dispatch/dispatch.h>
#include <stddef.h>
_Static_assert(sizeof(BOOL)==1,"BOOL ABI");
_Static_assert(sizeof(CGFloat)==8,"64-bit CGFloat rotation ABI");
_Static_assert(sizeof(CMTime)==24,"CMTime size");
_Static_assert(offsetof(CMTime,value)==0&&offsetof(CMTime,timescale)==8&&offsetof(CMTime,flags)==12&&offsetof(CMTime,epoch)==16,"CMTime offsets");
_Static_assert(AVAuthorizationStatusAuthorized==3,"authorized camera permission");
_Static_assert(AVAuthorizationStatusNotDetermined==0&&AVAuthorizationStatusRestricted==1&&AVAuthorizationStatusDenied==2,"camera authorization enum ABI");
_Static_assert(kCMTimeFlags_Valid==1,"finite exact CMTime");
_Static_assert(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange==0x34323076,"NV12 video range");
_Static_assert(kCVPixelBufferLock_ReadOnly==1,"read-only pixel lock");
_Static_assert(sizeof(CMItemCount)==sizeof(ptrdiff_t),"sample count ABI");
@interface LocalTakeIOSCameraContract : NSObject <AVCaptureVideoDataOutputSampleBufferDelegate>
@end
@implementation LocalTakeIOSCameraContract
- (void)captureOutput:(AVCaptureOutput *)output didOutputSampleBuffer:(CMSampleBufferRef)sample fromConnection:(AVCaptureConnection *)connection {(void)output;(void)sample;(void)connection;}
- (void)captureOutput:(AVCaptureOutput *)output didDropSampleBuffer:(CMSampleBufferRef)sample fromConnection:(AVCaptureConnection *)connection {(void)output;(void)sample;(void)connection;}
@end
void localtake_ios_camera_sdk_contract(void);
void localtake_ios_camera_sdk_contract(void) {
    id purpose=[[NSBundle mainBundle] objectForInfoDictionaryKey:@"NSCameraUsageDescription"];
    AVAuthorizationStatus status=[AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeVideo];
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeVideo completionHandler:^(BOOL granted){(void)granted;}];
    NSArray<AVCaptureDeviceType> *types=@[AVCaptureDeviceTypeBuiltInWideAngleCamera,AVCaptureDeviceTypeBuiltInUltraWideCamera,AVCaptureDeviceTypeBuiltInTelephotoCamera,AVCaptureDeviceTypeBuiltInTrueDepthCamera,AVCaptureDeviceTypeExternal];
    AVCaptureDeviceDiscoverySession *discovery=[AVCaptureDeviceDiscoverySession discoverySessionWithDeviceTypes:types mediaType:AVMediaTypeVideo position:AVCaptureDevicePositionUnspecified];
    NSArray<AVCaptureDevice *> *cameras=discovery.devices;
    for(AVCaptureDevice *camera in cameras){NSString *identity=camera.uniqueID,*name=camera.localizedName;BOOL connected=camera.connected;(void)identity;(void)name;(void)connected;}
    AVCaptureDevice *device=[AVCaptureDevice deviceWithUniqueID:@"compile-only"];
    NSString *uid=device.uniqueID;
    BOOL valid=device.connected&&[device hasMediaType:AVMediaTypeVideo]&&![device hasMediaType:AVMediaTypeAudio];
    AVCaptureDeviceFormat *format=device.activeFormat;
    for(AVCaptureDeviceFormat *candidate in device.formats){
        CMFormatDescriptionRef description=candidate.formatDescription;
        CMVideoDimensions dimensions=CMVideoFormatDescriptionGetDimensions(description);
        FourCharCode type=CMFormatDescriptionGetMediaSubType(description);
        for(AVFrameRateRange *range in candidate.videoSupportedFrameRateRanges){CMTime min=range.minFrameDuration,max=range.maxFrameDuration;(void)min;(void)max;}
        (void)dimensions;(void)type;
    }
    // Disable automatic shared-session changes before constructing the input.
    AVCaptureSession *session=[AVCaptureSession new];
    session.automaticallyConfiguresApplicationAudioSession=NO;
    session.usesApplicationAudioSession=YES;
    if([session canSetSessionPreset:AVCaptureSessionPresetInputPriority])session.sessionPreset=AVCaptureSessionPresetInputPriority;
    NSError *error=nil;
    AVCaptureDeviceInput *input=[AVCaptureDeviceInput deviceInputWithDevice:device error:&error];
    AVCaptureVideoDataOutput *output=[AVCaptureVideoDataOutput new];
    [session beginConfiguration];
    if([session canAddInput:input])[session addInput:input];
    if([session canAddOutput:output])[session addOutput:output];
    output.videoSettings=@{(__bridge NSString *)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange)};
    output.alwaysDiscardsLateVideoFrames=YES;
    if([device lockForConfiguration:&error]){
        device.activeFormat=format;device.activeVideoMinFrameDuration=CMTimeMake(1,30);device.activeVideoMaxFrameDuration=CMTimeMake(1,30);
    }
    AVCaptureConnection *connection=[output connectionWithMediaType:AVMediaTypeVideo];
    if([connection isVideoRotationAngleSupported:0])connection.videoRotationAngle=0;
    connection.automaticallyAdjustsVideoMirroring=NO;
    if([connection isVideoMirroringSupported])connection.videoMirrored=NO;
    CGFloat angle=connection.videoRotationAngle;
    valid=valid&&!connection.videoMirrored&&!connection.automaticallyAdjustsVideoMirroring;
    LocalTakeIOSCameraContract *delegate=[LocalTakeIOSCameraContract new];
    dispatch_queue_t queue=dispatch_queue_create("compile-only",DISPATCH_QUEUE_SERIAL);
    [output setSampleBufferDelegate:delegate queue:queue];
    [session commitConfiguration];[session startRunning];
    valid=valid&&session.running&&!session.interrupted&&session.usesApplicationAudioSession&&!session.automaticallyConfiguresApplicationAudioSession;
    CMClockRef clock=session.synchronizationClock,host=CMClockGetHostTimeClock();
    CFTypeID clockType=CMClockGetTypeID();
    CMTime hostNow=CMClockGetTime(host),sourceAnchor=kCMTimeInvalid,hostAnchor=kCMTimeInvalid;Float64 rate=0;
    OSStatus clockStatus=CMSyncGetRelativeRateAndAnchorTime(clock,host,&rate,&sourceAnchor,&hostAnchor);
    if(clock){CFRetain(clock);CFRelease(clock);}
    [session stopRunning];[output setSampleBufferDelegate:nil queue:NULL];dispatch_sync(queue,^{});[device unlockForConfiguration];
    CMSampleBufferRef sample=NULL;
    Boolean ready=CMSampleBufferDataIsReady(sample);CMItemCount count=CMSampleBufferGetNumSamples(sample);
    CMTime at=CMSampleBufferGetPresentationTimeStamp(sample),duration=CMSampleBufferGetDuration(sample);
    CVPixelBufferRef pixel=CMSampleBufferGetImageBuffer(sample);
    CVReturn locked=CVPixelBufferLockBaseAddress(pixel,kCVPixelBufferLock_ReadOnly);
    size_t width=CVPixelBufferGetWidth(pixel),height=CVPixelBufferGetHeight(pixel),planes=CVPixelBufferGetPlaneCount(pixel),size=CVPixelBufferGetDataSize(pixel);
    OSType pixelFormat=CVPixelBufferGetPixelFormatType(pixel);
    void *base=CVPixelBufferGetBaseAddressOfPlane(pixel,0);
    size_t stride=CVPixelBufferGetBytesPerRowOfPlane(pixel,0),planeWidth=CVPixelBufferGetWidthOfPlane(pixel,0),planeHeight=CVPixelBufferGetHeightOfPlane(pixel,0);
    const CFStringRef keys[]={kCVImageBufferColorPrimariesKey,kCVImageBufferTransferFunctionKey,kCVImageBufferYCbCrMatrixKey};
    const CFStringRef tags[]={kCVImageBufferColorPrimaries_ITU_R_709_2,kCVImageBufferTransferFunction_ITU_R_709_2,kCVImageBufferTransferFunction_sRGB,kCVImageBufferYCbCrMatrix_ITU_R_709_2,kCVImageBufferYCbCrMatrix_ITU_R_601_4};
    CFTypeRef attachment=CVBufferCopyAttachment(pixel,keys[0],NULL);
    if(attachment){if(CFGetTypeID(attachment)==CFStringGetTypeID()){CFIndex units=CFStringGetLength((CFStringRef)attachment);Boolean equal=CFEqual(attachment,tags[0]);(void)units;(void)equal;}CFRelease(attachment);}
    locked=CVPixelBufferUnlockBaseAddress(pixel,kCVPixelBufferLock_ReadOnly);
    (void)purpose;(void)status;(void)uid;(void)valid;(void)angle;(void)clockType;(void)hostNow;(void)clockStatus;(void)at;(void)duration;(void)ready;(void)count;(void)width;(void)height;(void)planes;(void)size;(void)pixelFormat;(void)base;(void)stride;(void)planeWidth;(void)planeHeight;(void)locked;
}
