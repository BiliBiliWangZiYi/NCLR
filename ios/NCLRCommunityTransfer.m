#import "NCLRCommunityTransfer.h"
#include <stdbool.h>

extern bool nclr_community_asset_redirect(const char *start, const char *target);

const NSTimeInterval NCLRCommunityRegistryTransferTimeout = 90;
const NSTimeInterval NCLRCommunityArtifactTransferTimeout = 900;
const NSTimeInterval NCLRCommunityTransferIdleTimeout = 60;

static NSString *CommunityTransferFailure(NSError *error) {
    if (!error) return nil;
    if ([error.domain isEqualToString:NSURLErrorDomain]) {
        switch (error.code) {
            case NSURLErrorTimedOut:
                return @"连接模组服务器超时，请检查网络后重试。";
            case NSURLErrorNotConnectedToInternet:
            case NSURLErrorInternationalRoamingOff:
            case NSURLErrorDataNotAllowed:
                return @"当前网络不可用，请联网后重试。";
            case NSURLErrorNetworkConnectionLost:
                return @"网络连接中断，请检查网络后重试。";
            case NSURLErrorCannotFindHost:
            case NSURLErrorCannotConnectToHost:
            case NSURLErrorDNSLookupFailed:
                return @"无法连接模组服务器，请检查网络后重试。";
            default:
                break;
        }
    }
    return error.localizedDescription ?: @"网络请求失败，请稍后重试。";
}

@interface NCLRCommunityTransfer () <NSURLSessionDataDelegate>
@property (nonatomic, strong) NSURLSession *session;
@property (nonatomic, copy) NSString *original;
@property (nonatomic, strong) NSFileHandle *sink;
@property (nonatomic, strong) NSMutableData *body;
@property (nonatomic, assign) NSUInteger cap;
@property (nonatomic, assign) NSUInteger count;
@property (nonatomic, assign) NSUInteger redirects;
@property (nonatomic, assign) BOOL exact;
@property (nonatomic, copy) NSString *failure;
@property (nonatomic, copy) NCLRCommunityTransferResult completion;
@end

@implementation NCLRCommunityTransfer
+ (NSURLSessionConfiguration *)configurationForTimeout:(NSTimeInterval)timeout {
    NSURLSessionConfiguration *config = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    config.requestCachePolicy = NSURLRequestReloadIgnoringLocalCacheData;
    config.HTTPShouldSetCookies = NO;
    config.HTTPCookieStorage = nil;
    config.URLCredentialStorage = nil;
    config.URLCache = nil;
    config.timeoutIntervalForRequest = MIN(NCLRCommunityTransferIdleTimeout, timeout);
    config.timeoutIntervalForResource = timeout;
    return config;
}

+ (void)transferURL:(NSString *)address limit:(NSUInteger)size exact:(BOOL)exact
           intoFile:(NSURL *)file timeout:(NSTimeInterval)timeout
         completion:(NCLRCommunityTransferResult)completion {
    [self transferURL:address limit:size exact:exact intoFile:file timeout:timeout
        configuration:[self configurationForTimeout:timeout] completion:completion];
}

+ (void)transferURL:(NSString *)address limit:(NSUInteger)size exact:(BOOL)exact
           intoFile:(NSURL *)file timeout:(NSTimeInterval)timeout
      configuration:(NSURLSessionConfiguration *)config
         completion:(NCLRCommunityTransferResult)completion {
    NSURL *url = [NSURL URLWithString:address ?: @""];
    if (![url.scheme isEqualToString:@"https"] || !url.host.length || !size || timeout <= 0) {
        completion(nil, @"下载地址、文件大小或超时设置无效。");
        return;
    }
    NCLRCommunityTransfer *transfer = [self new];
    transfer.original = address;
    transfer.cap = size;
    transfer.exact = exact;
    transfer.completion = completion;
    if (file) {
        NSError *error = nil;
        NSFileManager *files = NSFileManager.defaultManager;
        if (![files createFileAtPath:file.path contents:nil attributes:@{NSFilePosixPermissions: @0600}] ||
            !(transfer.sink = [NSFileHandle fileHandleForWritingToURL:file error:&error])) {
            completion(nil, error.localizedDescription ?: @"无法建立私有下载文件。");
            return;
        }
    } else {
        transfer.body = [NSMutableData data];
    }
    NSMutableURLRequest *request = [NSMutableURLRequest
        requestWithURL:url cachePolicy:config.requestCachePolicy timeoutInterval:config.timeoutIntervalForRequest];
    if (!exact && !file) [request setValue:@"no-cache" forHTTPHeaderField:@"Cache-Control"];
    // Leave Accept-Encoding to URLSession so it negotiates gzip and exposes the
    // decoded bytes to the delegate. Size and SHA-256 verification still cover
    // the exact signed payload.
    NSString *version = NSBundle.mainBundle.infoDictionary[@"CFBundleShortVersionString"] ?: @"1.0";
    [request setValue:[NSString stringWithFormat:@"NCLR/%@ (https://nclauncher.top; iOS native)", version]
       forHTTPHeaderField:@"User-Agent"];
    NSOperationQueue *delegateQueue = [NSOperationQueue new];
    delegateQueue.maxConcurrentOperationCount = 1;
    transfer.session = [NSURLSession sessionWithConfiguration:config delegate:transfer delegateQueue:delegateQueue];
    [[transfer.session dataTaskWithRequest:request] resume];
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
    completionHandler:(void (^)(NSURLRequest *))completionHandler {
    BOOL allowed = self.sink && ++self.redirects <= 10 &&
        nclr_community_asset_redirect(self.original.UTF8String, request.URL.absoluteString.UTF8String);
    if (!allowed) self.failure = @"服务器重定向超出了允许的下载范围。";
    completionHandler(allowed ? request : nil);
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task
    didReceiveResponse:(NSURLResponse *)response
    completionHandler:(void (^)(NSURLSessionResponseDisposition))completionHandler {
    NSHTTPURLResponse *http = [response isKindOfClass:NSHTTPURLResponse.class] ? (id)response : nil;
    if (http.statusCode != 200) {
        if (!self.failure) self.failure = [NSString stringWithFormat:@"服务器响应 HTTP %ld。", (long)http.statusCode];
    } else if (response.expectedContentLength >= 0 &&
        (uint64_t)response.expectedContentLength > self.cap) {
        self.failure = @"下载内容超过允许的大小。";
    }
    completionHandler(self.failure ? NSURLSessionResponseCancel : NSURLSessionResponseAllow);
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveData:(NSData *)data {
    if (self.failure) return;
    if (data.length > self.cap - self.count) {
        self.failure = @"下载内容超过允许的大小。";
    } else {
        self.count += data.length;
        if (self.sink) {
            NSError *error = nil;
            if (![self.sink writeData:data error:&error]) self.failure = error.localizedDescription ?: @"无法写入下载文件。";
        } else {
            [self.body appendData:data];
        }
    }
    if (self.failure) [task cancel];
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    NSError *closeError = nil;
    [self.sink closeAndReturnError:&closeError];
    NSString *failure = self.failure ?: CommunityTransferFailure(error) ?: closeError.localizedDescription;
    if (!failure && self.exact && self.count != self.cap) failure = @"下载未达到记录的文件大小。";
    self.completion(failure ? nil : self.body, failure);
    [session finishTasksAndInvalidate];
}
@end
