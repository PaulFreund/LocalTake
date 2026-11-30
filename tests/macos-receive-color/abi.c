// Compile on macOS against the actual SDK before the synthetic-buffer backend.
#include <CoreFoundation/CoreFoundation.h>
#include <CoreVideo/CoreVideo.h>
#include <stdint.h>
_Static_assert(sizeof(Boolean)==1,"CFEqual Boolean ABI");
_Static_assert(sizeof(CFIndex)==sizeof(intptr_t),"CFIndex ABI");
_Static_assert(sizeof(CFNumberType)==sizeof(intptr_t),"CFNumberType ABI");
_Static_assert(sizeof(CVAttachmentMode)==4,"CVAttachmentMode ABI");
_Static_assert(kCFNumberSInt32Type==3,"signed number fixture");
_Static_assert(kCFStringEncodingUTF8==0x08000100,"string fixture encoding");
_Static_assert(kCVAttachmentMode_ShouldPropagate==1,"attachment mode");
_Static_assert(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange==0x34323076,"420v");
void localtake_receive_color_abi(void) {
    CFTypeRef (*copy)(CVBufferRef,CFStringRef,CVAttachmentMode*)=CVBufferCopyAttachment;
    void (*release)(CFTypeRef)=CFRelease;
    Boolean (*equal)(CFTypeRef,CFTypeRef)=CFEqual;
    CVReturn (*create)(CFAllocatorRef,size_t,size_t,OSType,CFDictionaryRef,CVPixelBufferRef*)=CVPixelBufferCreate;
    void (*set)(CVBufferRef,CFStringRef,CFTypeRef,CVAttachmentMode)=CVBufferSetAttachment;
    void (*remove)(CVBufferRef,CFStringRef)=CVBufferRemoveAttachment;
    CFNumberRef (*number)(CFAllocatorRef,CFNumberType,const void*)=CFNumberCreate;
    CFMutableStringRef (*text)(CFAllocatorRef,CFIndex)=CFStringCreateMutable;
    CFStringRef (*cstring)(CFAllocatorRef,const char*,CFStringEncoding)=CFStringCreateWithCString;
    void (*append)(CFMutableStringRef,CFStringRef)=CFStringAppend;
    CFStringRef keys[]={kCVImageBufferColorPrimariesKey,kCVImageBufferTransferFunctionKey,kCVImageBufferYCbCrMatrixKey,
        kCVImageBufferColorPrimaries_ITU_R_709_2,kCVImageBufferTransferFunction_ITU_R_709_2,kCVImageBufferTransferFunction_sRGB,
        kCVImageBufferYCbCrMatrix_ITU_R_709_2,kCVImageBufferYCbCrMatrix_ITU_R_601_4,kCVImageBufferColorPrimaries_ITU_R_2020,
        kCVImageBufferTransferFunction_SMPTE_ST_2084_PQ,kCVImageBufferTransferFunction_ITU_R_2100_HLG,kCVImageBufferTransferFunction_UseGamma};
    (void)copy;(void)release;(void)equal;(void)create;(void)set;(void)remove;(void)number;(void)text;(void)cstring;(void)append;(void)keys;
}
