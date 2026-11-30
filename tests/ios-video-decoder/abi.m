// Same shared decode bridge, checked against actual device and simulator SDKs.
// The normal iOS application has a 17.0 minimum; both hardware keys need 17.0.
#include <TargetConditionals.h>
#include "../macos-video-decoder/abi.c"
#if !TARGET_OS_IOS
#error Use an actual iOS SDK for this fixture.
#endif
_Static_assert(__IPHONE_OS_VERSION_MIN_REQUIRED >= 170000, "iOS decoder requires 17.0");
