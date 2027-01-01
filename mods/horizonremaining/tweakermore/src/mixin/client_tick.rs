// maxChatHudHeight: in place of the 160 in `floor(height * 160 + 20)`. The options are read again at each
// change of a setting, so the chat's own copy gets the height that comes to the same.
fn tm_client_tick(this: &mut Game<'_>) {
    static CHANGED: ::std::sync::atomic::AtomicBool = ::std::sync::atomic::AtomicBool::new(false);
    let max = mod_tweakermore::flags::modified("maxChatHudHeight");
    if CHANGED.swap(max.is_some(), ::std::sync::atomic::Ordering::Relaxed) || max.is_some() {
        let part = f64::from(max.unwrap_or(160.0)) / 160.0;
        this.ui.chat.options.height_focused = f64::from(this.settings.chat_height_focused) * part;
        this.ui.chat.options.height_unfocused = f64::from(this.settings.chat_height_unfocused) * part;
    }
    crate::game::client_tick::tweakermore_more::tick(this);
}
