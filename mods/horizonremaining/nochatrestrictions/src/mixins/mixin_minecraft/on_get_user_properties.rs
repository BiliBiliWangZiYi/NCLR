// `onGetUserProperties`: `userProperties()` returns `WrappedUserProperties.of(properties)`, which always
// has the `CHAT_ALLOWED` flag and never `CHAT_FRIENDS_ONLY`.
fn on_get_user_properties() {
    if mod_nochatrestrictions::core::ncr_mixin_plugin::should_apply_mixin() {
        horizon_client::social::set_chat_friends_only(false);
        horizon_client::social::set_chat_allowed(true);
    }
}
