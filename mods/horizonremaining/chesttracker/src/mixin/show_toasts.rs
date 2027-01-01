// Chest Tracker for Horizon: its toasts look as JackFredLib draws them.
fn chesttracker_show_toasts(
    toasts: &mut ModToasts,
    multiplier: f64,
    atlas: &HudAtlas,
    batch: &mut HudBatch,
    hidden: bool,
) -> ::core::ops::ControlFlow<Option<bool>> {
    match chesttracker_toast::show(toasts, multiplier, atlas, batch, hidden) {
        Some(sound) => ::core::ops::ControlFlow::Break(sound),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
