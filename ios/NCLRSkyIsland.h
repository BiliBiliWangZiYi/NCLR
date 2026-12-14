#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>

/// Render off the main thread. A missing client archive uses the built-in palette.
/// left and top extend the scene behind navigation and system insets, in output pixels.
FOUNDATION_EXPORT CGImageRef NCLRCreateSkyIsland(NSString *clientJar, int width, int height,
                                               int left, int top, BOOL icon) CF_RETURNS_RETAINED;
