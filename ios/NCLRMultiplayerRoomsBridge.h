#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

FOUNDATION_EXPORT BOOL NCLRRoomCanRequireMicrosoft(void);

/// Main-thread room context shared by SwiftUI and the Objective-C launch
/// lifecycle. Nothing is written to disk until a game launch starts.
FOUNDATION_EXPORT BOOL NCLRRoomActivateHost(NSString *roomID, NSString *roomToken, NSString *seat, NSString *world,
                                            NSString *instanceID, NSString *instanceHome,
                                            NSString *gameVersion, NSString *accountOwner, BOOL allowOffline);
FOUNDATION_EXPORT BOOL NCLRRoomActivateGuest(NSString *roomID, NSString *seat, NSString *code,
                                             NSString *ticket, NSString *hostName,
                                             NSString *instanceID, NSString *instanceHome,
                                             NSString *gameVersion, NSString *accountOwner,
                                             NSArray<NSDictionary *> *requiredMods);
FOUNDATION_EXPORT void NCLRRoomSessionReset(void);
FOUNDATION_EXPORT void NCLRRoomLaunchCleanup(void);
FOUNDATION_EXPORT BOOL NCLRRoomSessionIsActive(void);
FOUNDATION_EXPORT NSDictionary<NSString *, id> * _Nullable NCLRRoomActiveContext(void);

NS_ASSUME_NONNULL_END
