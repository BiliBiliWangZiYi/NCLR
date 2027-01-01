#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

typedef void (^NCLRCommunityTransferResult)(NSData * _Nullable data, NSString * _Nullable error);

// Registry metadata is much larger than the signed root and can be slow on
// cellular connections. Package transfers keep a longer total budget while
// sharing a bounded idle timeout.
FOUNDATION_EXPORT const NSTimeInterval NCLRCommunityRegistryTransferTimeout;
FOUNDATION_EXPORT const NSTimeInterval NCLRCommunityArtifactTransferTimeout;
FOUNDATION_EXPORT const NSTimeInterval NCLRCommunityTransferIdleTimeout;

@interface NCLRCommunityTransfer : NSObject

+ (void)transferURL:(NSString *)address limit:(NSUInteger)size exact:(BOOL)exact
           intoFile:(nullable NSURL *)file timeout:(NSTimeInterval)timeout
         completion:(NCLRCommunityTransferResult)completion;

@end

NS_ASSUME_NONNULL_END
