#import <UIKit/UIKit.h>
#import "NCLRMultiplayerRoomsBridge.h"

NS_ASSUME_NONNULL_BEGIN

@class NCLRAccountPalette;

@interface NCLRMultiplayerRoomsController : UIViewController
+ (void)verifyLaunch:(void (^)(NSString * _Nullable problem))completion;
+ (void)finishRoom;
- (instancetype)initWithGameHome:(NSString *)gameHome
                      instanceID:(NSString *)instanceID
                    instanceName:(NSString *)instanceName
                     gameVersion:(NSString *)gameVersion
                             mods:(NSArray<NSDictionary *> *)mods
                   launchHandler:(void (^)(void))launchHandler
                          palette:(NCLRAccountPalette *)palette;
@end

NS_ASSUME_NONNULL_END
