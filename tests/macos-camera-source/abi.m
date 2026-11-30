// Compile-only Apple SDK contract. Never links, opens a sensor or runs a dialog.
#import <AVFoundation/AVFoundation.h>
#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <dispatch/dispatch.h>
#include <stddef.h>
_Static_assert(sizeof(CMTime)==24,"CMTime size");
_Static_assert(offsetof(CMTime,value)==0 && offsetof(CMTime,timescale)==8 && offsetof(CMTime,flags)==12 && offsetof(CMTime,epoch)==16,"CMTime offsets");
_Static_assert(sizeof(BOOL)==1,"BOOL ABI");
_Static_assert(kCMTimeFlags_Valid==1,"finite exact CMTime flag");
_Static_assert(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange==0x34323076,"NV12 video range");
_Static_assert(kCVPixelBufferLock_ReadOnly==1,"read-only lock flag");
@interface LocalTakeCameraContract : NSObject <AVCaptureVideoDataOutputSampleBufferDelegate>
@end
@implementation LocalTakeCameraContract
- (void)captureOutput:(AVCaptureOutput *)output didOutputSampleBuffer:(CMSampleBufferRef)sample fromConnection:(AVCaptureConnection *)connection { (void)output;(void)sample;(void)connection; }
- (void)captureOutput:(AVCaptureOutput *)output didDropSampleBuffer:(CMSampleBufferRef)sample fromConnection:(AVCaptureConnection *)connection { (void)output;(void)sample;(void)connection; }
@end
void localtake_camera_source_sdk_contract(void);
void localtake_camera_source_sdk_contract(void) {
    AVCaptureDevice *device=[AVCaptureDevice deviceWithUniqueID:@"compile-only"];
    NSString *uid=device.uniqueID;
    BOOL state=device.connected || device.suspended;
    state=[device hasMediaType:AVMediaTypeVideo];
    NSArray<AVCaptureDeviceFormat *> *formats=device.formats;
    AVCaptureDeviceFormat *format=device.activeFormat;
    CMFormatDescriptionRef description=format.formatDescription;
    CMVideoDimensions dimensions=CMVideoFormatDescriptionGetDimensions(description);
    FourCharCode type=CMFormatDescriptionGetMediaSubType(description);
    for(AVFrameRateRange *range in format.videoSupportedFrameRateRanges){CMTime min=range.minFrameDuration,max=range.maxFrameDuration;(void)min;(void)max;}
    NSError *error=nil;
    AVCaptureDeviceInput *input=[AVCaptureDeviceInput deviceInputWithDevice:device error:&error];
    AVCaptureSession *session=[AVCaptureSession new];
    AVCaptureVideoDataOutput *output=[AVCaptureVideoDataOutput new];
    [session beginConfiguration];
    // macOS uses the explicitly locked device format below; InputPriority is unavailable here.
    if([session canAddInput:input])[session addInput:input];
    if([session canAddOutput:output])[session addOutput:output];
    output.videoSettings=@{(__bridge NSString *)kCVPixelBufferPixelFormatTypeKey:@(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange)};
    output.alwaysDiscardsLateVideoFrames=YES;
    if([device lockForConfiguration:&error]){device.activeFormat=format;device.activeVideoMinFrameDuration=CMTimeMake(1,30);device.activeVideoMaxFrameDuration=CMTimeMake(1,30);[device unlockForConfiguration];}
    LocalTakeCameraContract *delegate=[LocalTakeCameraContract new];
    dispatch_queue_t queue=dispatch_queue_create("compile-only",DISPATCH_QUEUE_SERIAL);
    [output setSampleBufferDelegate:delegate queue:queue];
    [session commitConfiguration];[session startRunning];state=session.running;[session stopRunning];
    [output setSampleBufferDelegate:nil queue:NULL];dispatch_sync(queue,^{});
    CMSampleBufferRef sample=NULL;
    CVPixelBufferRef pixel=CMSampleBufferGetImageBuffer(sample);
    CMTime at=CMSampleBufferGetPresentationTimeStamp(sample);
    CMTime duration=CMSampleBufferGetDuration(sample);(void)duration;
    CMClockRef clock=NULL;
    if(@available(macOS 12.3,*)){
        clock=session.synchronizationClock;
    }else{
        // Match the Rust selector fallback for the declared macOS 12.0 minimum.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        clock=session.masterClock;
#pragma clang diagnostic pop
    }
    CMClockRef host=CMClockGetHostTimeClock();
    CFTypeID clockType=CMClockGetTypeID();
    CMTime hostNow=CMClockGetTime(host),sourceAnchor=kCMTimeInvalid,hostAnchor=kCMTimeInvalid;
    Float64 relativeRate=0;
    OSStatus clockStatus=CMSyncGetRelativeRateAndAnchorTime(clock,host,&relativeRate,&sourceAnchor,&hostAnchor);
    if(clock){CFRetain(clock);CFRelease(clock);}
    (void)clockType;(void)hostNow;(void)relativeRate;(void)sourceAnchor;(void)hostAnchor;(void)clockStatus;
    Boolean ready=CMSampleBufferDataIsReady(sample);
    CMItemCount count=CMSampleBufferGetNumSamples(sample);
    CVReturn locked=CVPixelBufferLockBaseAddress(pixel,kCVPixelBufferLock_ReadOnly);
    void *base=CVPixelBufferGetBaseAddressOfPlane(pixel,0);
    size_t stride=CVPixelBufferGetBytesPerRowOfPlane(pixel,0),size=CVPixelBufferGetDataSize(pixel);
    const CFStringRef keys[]={kCVImageBufferColorPrimariesKey,kCVImageBufferTransferFunctionKey,kCVImageBufferYCbCrMatrixKey};
    const CFStringRef tags[]={kCVImageBufferColorPrimaries_ITU_R_709_2,kCVImageBufferTransferFunction_ITU_R_709_2,kCVImageBufferTransferFunction_sRGB,kCVImageBufferYCbCrMatrix_ITU_R_709_2,kCVImageBufferYCbCrMatrix_ITU_R_601_4};
    CVAttachmentMode mode=kCVAttachmentMode_ShouldNotPropagate;
    CFTypeRef attachment=CVBufferCopyAttachment(pixel,keys[0],&mode);
    if(attachment){if(CFGetTypeID(attachment)==CFStringGetTypeID()){CFIndex units=CFStringGetLength((CFStringRef)attachment);Boolean equal=CFEqual(attachment,tags[0]);(void)units;(void)equal;}CFRelease(attachment);}
    locked=CVPixelBufferUnlockBaseAddress(pixel,kCVPixelBufferLock_ReadOnly);
    (void)uid;(void)formats;(void)dimensions;(void)type;(void)state;(void)at;(void)ready;(void)count;(void)locked;(void)base;(void)stride;(void)size;
}
