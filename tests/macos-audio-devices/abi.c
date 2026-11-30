// Compile against the actual Apple SDK. No device query or media operation.
#include <CoreAudio/CoreAudio.h>
#include <CoreFoundation/CoreFoundation.h>
#include <stddef.h>
#include <stdint.h>

#define CHECK(value, expected) _Static_assert((value) == (expected), #value)
CHECK(sizeof(AudioObjectID), 4);
CHECK(sizeof(OSStatus), 4);
CHECK(sizeof(AudioObjectPropertyAddress), 12);
CHECK(offsetof(AudioObjectPropertyAddress, mScope), 4);
CHECK(offsetof(AudioObjectPropertyAddress, mElement), 8);
CHECK(sizeof(AudioStreamBasicDescription), 40);
CHECK(offsetof(AudioStreamBasicDescription, mFormatID), 8);
CHECK(offsetof(AudioStreamBasicDescription, mFormatFlags), 12);
CHECK(offsetof(AudioStreamBasicDescription, mBytesPerPacket), 16);
CHECK(offsetof(AudioStreamBasicDescription, mFramesPerPacket), 20);
CHECK(offsetof(AudioStreamBasicDescription, mBytesPerFrame), 24);
CHECK(offsetof(AudioStreamBasicDescription, mChannelsPerFrame), 28);
CHECK(offsetof(AudioStreamBasicDescription, mBitsPerChannel), 32);
CHECK(offsetof(AudioStreamBasicDescription, mReserved), 36);
CHECK(sizeof(CFIndex), sizeof(intptr_t));
CHECK(sizeof(CFTypeID), sizeof(uintptr_t));
CHECK(sizeof(CFRange), 2 * sizeof(intptr_t));
CHECK(offsetof(CFRange, length), sizeof(intptr_t));
CHECK(sizeof(CFStringRef), sizeof(void *));
CHECK(kAudioObjectSystemObject, 1);
CHECK(kAudioObjectPropertyElementMain, 0);
CHECK(kAudioObjectPropertyScopeGlobal, 0x676c6f62);
CHECK(kAudioObjectPropertyScopeInput, 0x696e7074);
CHECK(kAudioObjectPropertyScopeOutput, 0x6f757470);
CHECK(kAudioHardwarePropertyDevices, 0x64657623);
CHECK(kAudioHardwarePropertyDefaultInputDevice, 0x64496e20);
CHECK(kAudioHardwarePropertyDefaultOutputDevice, 0x644f7574);
CHECK(kAudioDevicePropertyDeviceIsAlive, 0x6c69766e);
CHECK(kAudioDevicePropertyDeviceUID, 0x75696420);
CHECK(kAudioObjectPropertyName, 0x6c6e616d);
CHECK(kAudioDevicePropertyStreams, 0x73746d23);
CHECK(kAudioStreamPropertyVirtualFormat, 0x73666d74);
CHECK(kAudioHardwareBadPropertySizeError, 0x2173697a);
CHECK(kAudioFormatLinearPCM, 0x6c70636d);
CHECK(kAudioFormatFlagIsFloat, 1);
CHECK(kAudioFormatFlagIsBigEndian, 2);
CHECK(kAudioFormatFlagIsSignedInteger, 4);
CHECK(kAudioFormatFlagIsPacked, 8);
CHECK(kAudioFormatFlagIsAlignedHigh, 16);
CHECK(kAudioFormatFlagIsNonInterleaved, 32);
CHECK(kAudioFormatFlagIsNonMixable, 64);

void localtake_mac_inventory_abi(void) {
    OSStatus (*size)(AudioObjectID, const AudioObjectPropertyAddress *, UInt32,
                     const void *, UInt32 *) = AudioObjectGetPropertyDataSize;
    OSStatus (*data)(AudioObjectID, const AudioObjectPropertyAddress *, UInt32,
                     const void *, UInt32 *, void *) = AudioObjectGetPropertyData;
    CFTypeID (*type_id)(CFTypeRef) = CFGetTypeID;
    CFTypeID (*string_type_id)(void) = CFStringGetTypeID;
    CFIndex (*length)(CFStringRef) = CFStringGetLength;
    void (*characters)(CFStringRef, CFRange, UniChar *) = CFStringGetCharacters;
    void (*release)(CFTypeRef) = CFRelease;
    (void)size; (void)data; (void)type_id; (void)string_type_id;
    (void)length; (void)characters; (void)release;
}
