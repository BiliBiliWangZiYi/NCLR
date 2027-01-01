//! No Chat Restrictions for Horizon. Direct translation of Aizistral's No Chat Restrictions
//! (WTFPL, github.com/Aizistral-Studios/No-Chat-Restrictions), Fabric sources:
//!
//! | Java | Rust |
//! |---|---|
//! | `NoChatRestrictions.java` | this file (`onInitialize` → `client_setup`) |
//! | `core/NCRCore.java` | `core/ncr_core.rs` |
//! | `core/NCRMixinPlugin.java` | `core/ncr_mixin_plugin.rs` |
//! | `core/WrappedUserApiService.java` | `core/wrapped_user_api_service.rs` |
//! | `core/WrappedUserProperties.java` | `core/wrapped_user_properties.rs` |
//! | `config/NCRConfig.java` | `config/ncr_config.rs` |
//! | `mixins/MixinMinecraft.java` | `[[native.mixin]]` rows in `horizon-mod.toml`, helpers in `mixins/mixin_minecraft/` |

pub mod config;
pub mod core;

use mod_api::{self, ClientHost, ClientSetupEvent, Hooks};

#[derive(Default)]
struct NoChatRestrictions;

#[mod_api::horizon_mod]
impl Hooks for NoChatRestrictions {
    /// `onInitialize`.
    fn client_setup(&self, _host: &mut dyn ClientHost, _event: &mut ClientSetupEvent) {
        // The mixin plugin's `shouldApplyMixin` reads the config while the game loads, before `onInitialize`.
        core::ncr_mixin_plugin::should_apply_mixin();
        core::ncr_core::LOGGER.info("NoChatRestrictions Fabric mod initialized!");
    }
}
