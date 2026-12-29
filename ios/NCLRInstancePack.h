#import <Foundation/Foundation.h>

// The store takes a snapshot before leaving the main thread. The pack never
// reads the global selection, which may be a different instance.
typedef NSDictionary *(*NCLRPackModReader)(NSString *path);
typedef NSDictionary *(*NCLRPackMenuReader)(NSString *folder);

NSURL *NCLRCreateInstancePack(NSString *home, NSString *sharedHome, NSDictionary *instance,
                              BOOL compatibility, NCLRPackModReader readMod, NCLRPackMenuReader readMenu, NSError **error);

// Creates a new, private staging directory. The caller moves it into the
// catalog only after every file has been extracted and checked.
NSDictionary *NCLRStageInstancePack(NSURL *url, NSString *stage, NSString *fallbackProfile,
                                    NCLRPackModReader readMod, NCLRPackMenuReader readMenu, NSError **error);

// Menu drafts are private to the editor until Save succeeds.
NSString *NCLRGameMenuDirectory(NSString *home);
BOOL NCLRCommitGameMenu(NSString *home, NSDictionary *change);
