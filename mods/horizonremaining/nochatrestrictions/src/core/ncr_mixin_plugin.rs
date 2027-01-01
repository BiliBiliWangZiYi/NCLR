//! `NCRMixinPlugin.java`: the mixins apply only while the mod is enabled.

use crate::config::ncr_config::NCRConfig;

/// `shouldApplyMixin`.
pub fn should_apply_mixin() -> bool {
    NCRConfig::get_instance().enable_mod
}
