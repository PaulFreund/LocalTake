// Compile only against real Apple headers. Never links, starts or captures.
#import <Foundation/Foundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <CoreGraphics/CoreGraphics.h>
#include <dlfcn.h>
#include <stddef.h>
// CFTypeRef is a read-only generic reference. Match both this boundary and
// the app's device/audio declarations; a mutable void* declaration clashes.
typedef CFTypeID (*LocalTakeScreenCFTypeID)(const void *);
_Static_assert(__builtin_types_compatible_p(CFTypeRef,const void *),"const CFTypeRef ABI");
_Static_assert(__builtin_types_compatible_p(__typeof__(&CFGetTypeID),LocalTakeScreenCFTypeID),"CFGetTypeID signature");
_Static_assert(sizeof(CFTypeID)==sizeof(size_t),"CFTypeID pointer-size ABI");
_Static_assert(sizeof(CMTime)==24 && offsetof(CMTime,epoch)==16,"CMTime ABI");
_Static_assert(sizeof(NSInteger)==8 && sizeof(NSUInteger)==8,"SDK integer ABI");
_Static_assert(SCStreamOutputTypeScreen==0 && SCStreamOutputTypeAudio==1,"output kinds");
_Static_assert(SCFrameStatusComplete==0 && SCFrameStatusIdle==1 && SCFrameStatusBlank==2 && SCFrameStatusSuspended==3 && SCFrameStatusStarted==4 && SCFrameStatusStopped==5,"frame status ABI");
_Static_assert(kCVPixelFormatType_32BGRA==0x42475241,"pixel format");
API_AVAILABLE(macos(14.0))
@interface LocalTakeScreenStreamContract:NSObject<SCStreamOutput,SCStreamDelegate>
@end
@implementation LocalTakeScreenStreamContract
- (void)stream:(SCStream *)stream didOutputSampleBuffer:(CMSampleBufferRef)sample ofType:(SCStreamOutputType)type {(void)stream;(void)sample;(void)type;}
- (void)stream:(SCStream *)stream didStopWithError:(NSError *)error {(void)stream;(void)error;}
@end
API_AVAILABLE(macos(14.0))
void localtake_screen_stream_contract(SCContentFilter *filter,CMSampleBufferRef sample);
API_AVAILABLE(macos(14.0))
void localtake_screen_stream_contract(SCContentFilter *filter,CMSampleBufferRef sample){
 SCStreamConfiguration *config=[SCStreamConfiguration new];config.width=4;config.height=2;config.pixelFormat=kCVPixelFormatType_32BGRA;config.minimumFrameInterval=CMTimeMake(1,30);config.queueDepth=3;config.capturesAudio=NO;config.showsCursor=NO;config.scalesToFit=YES;config.preservesAspectRatio=YES;config.colorSpaceName=kCGColorSpaceSRGB;
 NSUInteger width=config.width,height=config.height;OSType pixelFormat=config.pixelFormat;CMTime interval=config.minimumFrameInterval;NSInteger depth=config.queueDepth;BOOL audio=config.capturesAudio,cursor=config.showsCursor,fit=config.scalesToFit,aspect=config.preservesAspectRatio;
 CGColorRef black=CGColorGetConstantColor(kCGColorBlack);config.backgroundColor=black;config.shouldBeOpaque=YES;CGColorRef background=config.backgroundColor;BOOL opaque=config.shouldBeOpaque;CGFloat alpha=CGColorGetAlpha(background);
#if __MAC_OS_X_VERSION_MAX_ALLOWED >= 150000
 if(@available(macOS 15.0,*)){config.captureMicrophone=NO;BOOL microphone=config.captureMicrophone;(void)microphone;}
#endif
 LocalTakeScreenStreamContract *output=[LocalTakeScreenStreamContract new];SCStream *stream=[[SCStream alloc]initWithFilter:filter configuration:config delegate:output];dispatch_queue_t queue=dispatch_queue_create("compile.only",DISPATCH_QUEUE_SERIAL);NSError *error=nil;
 BOOL added=[stream addStreamOutput:output type:SCStreamOutputTypeScreen sampleHandlerQueue:queue error:&error];
 [stream startCaptureWithCompletionHandler:^(NSError *result){(void)result;}];[stream stopCaptureWithCompletionHandler:^(NSError *result){(void)result;}];
 BOOL removed=[stream removeStreamOutput:output type:SCStreamOutputTypeScreen error:&error];
 CMClockRef sourceClock=stream.synchronizationClock,hostClock=CMClockGetHostTimeClock();CFTypeID clockType=CMClockGetTypeID();CMTime hostNow=CMClockGetTime(hostClock);Float64 rate=0;CMTime sourceAnchor,hostAnchor;OSStatus correlation=CMSyncGetRelativeRateAndAnchorTime(sourceClock,hostClock,&rate,&sourceAnchor,&hostAnchor);if(sourceClock){CFRetain(sourceClock);CFRelease(sourceClock);}
 CFArrayRef array=CMSampleBufferGetSampleAttachmentsArray(sample,NO);CFIndex count=CFArrayGetCount(array);CFDictionaryRef dictionary=CFArrayGetValueAtIndex(array,0);CFIndex entries=CFDictionaryGetCount(dictionary);const void *status=CFDictionaryGetValue(dictionary,(__bridge CFStringRef)SCStreamFrameInfoStatus);const void *display=CFDictionaryGetValue(dictionary,(__bridge CFStringRef)SCStreamFrameInfoDisplayTime);
 CMTime at=CMSampleBufferGetPresentationTimeStamp(sample),duration=CMSampleBufferGetDuration(sample);CVPixelBufferRef image=CMSampleBufferGetImageBuffer(sample);CVReturn locked=CVPixelBufferLockBaseAddress(image,kCVPixelBufferLock_ReadOnly);size_t bytes=CVPixelBufferGetDataSize(image),stride=CVPixelBufferGetBytesPerRow(image);void *base=CVPixelBufferGetBaseAddress(image);CVReturn unlocked=CVPixelBufferUnlockBaseAddress(image,kCVPixelBufferLock_ReadOnly);CFTypeRef color=CVBufferCopyAttachment(image,kCVImageBufferCGColorSpaceKey,NULL);CFTypeID type=CGColorSpaceGetTypeID();CFStringRef name=CGColorSpaceCopyName((CGColorSpaceRef)color);if(name)CFRelease(name);if(color)CFRelease(color);void *(*symbol)(void *,const char *)=dlsym;
 (void)width;(void)height;(void)pixelFormat;(void)interval;(void)depth;(void)audio;(void)cursor;(void)fit;(void)aspect;(void)added;(void)removed;(void)count;(void)entries;(void)status;(void)display;(void)at;(void)duration;(void)locked;(void)bytes;(void)stride;(void)base;(void)unlocked;(void)type;(void)symbol;
 (void)clockType;(void)hostNow;(void)rate;(void)sourceAnchor;(void)hostAnchor;(void)correlation;
 (void)black;(void)background;(void)opaque;(void)alpha;
}
