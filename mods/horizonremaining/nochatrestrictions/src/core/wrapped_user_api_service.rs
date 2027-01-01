//! `WrappedUserApiService.java`.
//!
//! Horizon has no `UserApiService` object: the account's properties are fetched once per launch
//! (`horizon_client::title::poll_account`) and applied by `title::apply_fetched_account_properties`;
//! the wrap of `fetchProperties` is the mixins right after it (`mixins/mixin_minecraft/`). `isBlockedPlayer`, `refreshBlockList`,
//! `getKeyPair`, `reportAbuse`, `canSendReports` and `getAbuseReportLimits` only passed through.
//! `newTelemetrySession`: Horizon starts no Mojang telemetry session, so there is nothing to
//! replace with `TelemetrySession.DISABLED`.

use crate::config::ncr_config::NCRConfig;

/// `newTelemetrySession`'s choice: whether the service's own session would be kept.
pub fn telemetry_session_allowed() -> bool {
    NCRConfig::get_instance().allow_telemetry
}
