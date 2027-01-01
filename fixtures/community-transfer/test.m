#import <Foundation/Foundation.h>
#import "NCLRCommunityTransfer.h"
#include <assert.h>
#include <stdbool.h>

bool nclr_community_asset_redirect(const char *start, const char *target) {
    (void)start;
    (void)target;
    return false;
}

static NSMutableArray<NSString *> *observedEncodingHeaders;

@interface NCLRCommunityTransfer (Testing)
+ (NSURLSessionConfiguration *)configurationForTimeout:(NSTimeInterval)timeout;
+ (void)transferURL:(NSString *)address limit:(NSUInteger)size exact:(BOOL)exact
           intoFile:(NSURL *)file timeout:(NSTimeInterval)timeout
      configuration:(NSURLSessionConfiguration *)config
         completion:(NCLRCommunityTransferResult)completion;
@end

@interface NCLRTransferStub : NSURLProtocol
@end

@implementation NCLRTransferStub
+ (BOOL)canInitWithRequest:(NSURLRequest *)request { return YES; }
+ (NSURLRequest *)canonicalRequestForRequest:(NSURLRequest *)request { return request; }
- (void)startLoading {
    NSString *path = self.request.URL.path;
    NSString *encoding = self.request.allHTTPHeaderFields[@"Accept-Encoding"];
    @synchronized (observedEncodingHeaders) {
        [observedEncodingHeaders addObject:encoding ?: @""];
    }
    if ([path isEqualToString:@"/hang"]) return;
    NSInteger status = [path isEqualToString:@"/unavailable"] ? 503 : 200;
    NSData *body = [path isEqualToString:@"/long"]
        ? [@"hello!" dataUsingEncoding:NSUTF8StringEncoding]
        : [@"hello" dataUsingEncoding:NSUTF8StringEncoding];
    if ([path isEqualToString:@"/short"]) body = [body subdataWithRange:NSMakeRange(0, 4)];
    NSDictionary *headers = @{@"Content-Type": @"application/octet-stream",
                              @"Content-Length": @(body.length).stringValue};
    NSHTTPURLResponse *response = [[NSHTTPURLResponse alloc] initWithURL:self.request.URL
        statusCode:status HTTPVersion:@"HTTP/1.1" headerFields:headers];
    [self.client URLProtocol:self didReceiveResponse:response cacheStoragePolicy:NSURLCacheStorageNotAllowed];
    [self.client URLProtocol:self didLoadData:body];
    [self.client URLProtocolDidFinishLoading:self];
}
- (void)stopLoading {}
@end

typedef void (^Result)(NSData *, NSString *);

static void Transfer(NSString *path, NSUInteger limit, BOOL exact, NSURL *file,
                     NSTimeInterval timeout, Result result) {
    NSURLSessionConfiguration *config = [NCLRCommunityTransfer configurationForTimeout:timeout];
    config.protocolClasses = @[NCLRTransferStub.class];
    NCLRCommunityTransferResult completion = ^(NSData *data, NSString *error) {
        result(data, error);
    };
    [NCLRCommunityTransfer transferURL:[@"https://nclauncher.top" stringByAppendingString:path]
        limit:limit exact:exact intoFile:file timeout:timeout configuration:config completion:completion];
}

int main(int argc, char **argv) {
    assert(argc == 2);
    @autoreleasepool {
        observedEncodingHeaders = [NSMutableArray array];
        assert(NCLRCommunityRegistryTransferTimeout >= 90);
        assert(NCLRCommunityArtifactTransferTimeout >= 900);
        assert(NCLRCommunityTransferIdleTimeout >= 60);

        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        __block NSData *data = nil;
        __block NSString *failure = nil;
        Transfer(@"/ok", 5, YES, nil, 2, ^(NSData *value, NSString *error) {
            data = value; failure = error; dispatch_semaphore_signal(done);
        });
        assert(!dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC)));
        assert(!failure && [data isEqualToData:[@"hello" dataUsingEncoding:NSUTF8StringEncoding]]);
        NSString *encoding = observedEncodingHeaders.firstObject;
        assert(![encoding.lowercaseString isEqualToString:@"identity"]);

        done = dispatch_semaphore_create(0); data = nil; failure = nil;
        Transfer(@"/short", 5, YES, nil, 2, ^(NSData *value, NSString *error) {
            data = value; failure = error; dispatch_semaphore_signal(done);
        });
        assert(!dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC)));
        assert(!data && [failure containsString:@"未达到记录的文件大小"]);

        done = dispatch_semaphore_create(0); data = nil; failure = nil;
        Transfer(@"/long", 5, YES, nil, 2, ^(NSData *value, NSString *error) {
            data = value; failure = error; dispatch_semaphore_signal(done);
        });
        assert(!dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC)));
        assert(!data && [failure containsString:@"超过允许的大小"]);

        done = dispatch_semaphore_create(0); data = nil; failure = nil;
        Transfer(@"/hang", 5, YES, nil, 0.35, ^(NSData *value, NSString *error) {
            data = value; failure = error; dispatch_semaphore_signal(done);
        });
        assert(!dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC)));
        assert(!data && [failure containsString:@"超时"] && [failure containsString:@"检查网络"]);

        done = dispatch_semaphore_create(0); data = nil; failure = nil;
        Transfer(@"/unavailable", 5, YES, nil, 2, ^(NSData *value, NSString *error) {
            data = value; failure = error; dispatch_semaphore_signal(done);
        });
        assert(!dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC)));
        assert(!data && [failure containsString:@"HTTP 503"]);

        NSString *folder = [NSString stringWithUTF8String:argv[1]];
        NSURL *file = [NSURL fileURLWithPath:[folder stringByAppendingPathComponent:@"verified.hmod"]];
        done = dispatch_semaphore_create(0); data = nil; failure = nil;
        Transfer(@"/file", 5, YES, file, 2, ^(NSData *value, NSString *error) {
            data = value; failure = error; dispatch_semaphore_signal(done);
        });
        assert(!dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC)));
        assert(!failure);
        NSData *saved = [NSData dataWithContentsOfURL:file];
        assert([saved isEqualToData:[@"hello" dataUsingEncoding:NSUTF8StringEncoding]]);
        puts("PASS compressed requests, limits, timeout, HTTP errors, and file output");
    }
    return 0;
}
