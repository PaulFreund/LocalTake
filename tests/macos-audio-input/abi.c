// Syntax-only against the real Apple SDK; never link or execute.
#include <AudioToolbox/AudioToolbox.h>
#include <mach/mach_time.h>
#include <stddef.h>
#include <stdint.h>
_Static_assert(sizeof(SMPTETime) == 24, "SMPTETime layout");
_Static_assert(sizeof(AudioStreamBasicDescription) == 40, "ASBD layout");
_Static_assert(offsetof(AudioStreamBasicDescription, mChannelsPerFrame) == 28, "channels offset");
_Static_assert(kAudioFormatLinearPCM == 0x6c70636d, "LPCM format");
_Static_assert((kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked) == 9, "F32 flags");
_Static_assert(sizeof(AudioTimeStamp) == 64, "AudioTimeStamp layout");
_Static_assert(offsetof(AudioTimeStamp, mHostTime) == 8, "host time offset");
_Static_assert(offsetof(AudioTimeStamp, mFlags) == 56, "flags offset");
_Static_assert(kAudioTimeStampSampleTimeValid == 1, "sample flag");
_Static_assert(kAudioTimeStampHostTimeValid == 2, "host flag");
_Static_assert(sizeof(AudioQueueBuffer) == 56, "64bit AudioQueueBuffer");
_Static_assert(offsetof(AudioQueueBuffer, mAudioData) == 8, "data offset");
_Static_assert(offsetof(AudioQueueBuffer, mAudioDataByteSize) == 16, "bytes offset");
_Static_assert(offsetof(AudioQueueBuffer, mPacketDescriptions) == 40, "descriptions offset");
_Static_assert(offsetof(AudioQueueBuffer, mPacketDescriptionCount) == 48, "description count offset");
_Static_assert(sizeof(mach_timebase_info_data_t) == 8, "timebase layout");
_Static_assert(sizeof(AudioStreamPacketDescription) == 16, "packet description layout");
_Static_assert(sizeof(Boolean) == 1, "CoreAudio Boolean ABI");
_Static_assert(kAudioQueueProperty_CurrentDevice == 0x61716364, "CurrentDevice UID property");
_Static_assert(kAudioQueueProperty_StreamDescription == 0x61716674, "stream description property");
_Static_assert(kAudioQueueProperty_IsRunning == 0x6171726e, "running property");
_Static_assert(sizeof(CFRange) == 2 * sizeof(intptr_t), "CFRange layout");
typedef void (^LocalTakeInputBlock)(AudioQueueRef, AudioQueueBufferRef,
    const AudioTimeStamp *, UInt32, const AudioStreamPacketDescription *);
_Static_assert(__builtin_types_compatible_p(LocalTakeInputBlock, AudioQueueInputCallbackBlock), "input block arguments");
typedef void (^LocalTakeOutputBlock)(AudioQueueRef, AudioQueueBufferRef);
_Static_assert(__builtin_types_compatible_p(LocalTakeOutputBlock, AudioQueueOutputCallbackBlock), "output block arguments");
typedef OSStatus (*LocalTakeNewOutput)(AudioQueueRef *, const AudioStreamBasicDescription *,
    UInt32, dispatch_queue_t, AudioQueueOutputCallbackBlock);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueNewOutputWithDispatchQueue), LocalTakeNewOutput), "output constructor signature");
typedef OSStatus (*LocalTakeNewInput)(AudioQueueRef *, const AudioStreamBasicDescription *,
    UInt32, dispatch_queue_t, AudioQueueInputCallbackBlock);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueNewInputWithDispatchQueue), LocalTakeNewInput), "dispatch constructor signature");
typedef OSStatus (*LocalTakeDispose)(AudioQueueRef, Boolean);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueDispose), LocalTakeDispose), "dispose signature");
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueStop), LocalTakeDispose), "stop signature");
typedef OSStatus (*LocalTakeAllocate)(AudioQueueRef, UInt32, AudioQueueBufferRef *);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueAllocateBuffer), LocalTakeAllocate), "allocation signature");
typedef OSStatus (*LocalTakeEnqueue)(AudioQueueRef, AudioQueueBufferRef, UInt32, const AudioStreamPacketDescription *);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueEnqueueBuffer), LocalTakeEnqueue), "recycling signature");
typedef OSStatus (*LocalTakeStart)(AudioQueueRef, const AudioTimeStamp *);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueStart), LocalTakeStart), "start signature");
typedef OSStatus (*LocalTakeGet)(AudioQueueRef, AudioQueuePropertyID, void *, UInt32 *);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueGetProperty), LocalTakeGet), "property read signature");
typedef OSStatus (*LocalTakeSet)(AudioQueueRef, AudioQueuePropertyID, const void *, UInt32);
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueSetProperty), LocalTakeSet), "property write signature");

typedef void (*LocalTakePropertyListener)(void *, AudioQueueRef, AudioQueuePropertyID);
typedef OSStatus (*LocalTakeAddListener)(AudioQueueRef, AudioQueuePropertyID, AudioQueuePropertyListenerProc, void *);
_Static_assert(__builtin_types_compatible_p(LocalTakePropertyListener, AudioQueuePropertyListenerProc), "listener callback signature");
_Static_assert(__builtin_types_compatible_p(__typeof__(&AudioQueueAddPropertyListener), LocalTakeAddListener), "listener registration signature");
_Static_assert(sizeof(uintptr_t) == sizeof(void *), "opaque generation round-trip size");

typedef CFTypeID (*LocalTakeCFType)(CFTypeRef);
typedef CFTypeID (*LocalTakeStringType)(void);
typedef CFIndex (*LocalTakeStringLength)(CFStringRef);
typedef void (*LocalTakeStringCharacters)(CFStringRef, CFRange, UniChar *);
typedef void (*LocalTakeCFRelease)(CFTypeRef);
_Static_assert(__builtin_types_compatible_p(__typeof__(&CFGetTypeID), LocalTakeCFType), "CF type signature");
_Static_assert(__builtin_types_compatible_p(__typeof__(&CFStringGetTypeID), LocalTakeStringType), "CFString type signature");
_Static_assert(__builtin_types_compatible_p(__typeof__(&CFStringGetLength), LocalTakeStringLength), "CFString length signature");
_Static_assert(__builtin_types_compatible_p(__typeof__(&CFStringGetCharacters), LocalTakeStringCharacters), "CFString characters signature");
_Static_assert(__builtin_types_compatible_p(__typeof__(&CFRelease), LocalTakeCFRelease), "CFRelease signature");
