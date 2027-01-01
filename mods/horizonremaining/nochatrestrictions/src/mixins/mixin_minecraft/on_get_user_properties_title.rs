// The same where the title screen asks: `SERVERS_ALLOWED` and no banned scopes keep Multiplayer open
// (`allowsMultiplayer`), and `onCheckNameBan` answers that the name is not banned, so of the notices the
// title queued for the account only the ban ones are skipped.
fn on_get_user_properties_title(value: (), game: &mut Game<'_>) {
    if !mod_nochatrestrictions::core::ncr_mixin_plugin::should_apply_mixin() {
        return value;
    }
    horizon_client::social::set_chat_friends_only(false);
    horizon_client::social::set_chat_allowed(true);
    if let Some(title) = game.title.as_mut() {
        title.allows_multiplayer = true;
    }
    value
}
