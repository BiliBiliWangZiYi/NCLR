// `modifyFadeInAnim`, `modifyFadeOutAnim` for a resource reload, before each frame: the overlay gets
// a start and finish moved to the modified values (`fade.rs`). Its eased progress is read back from
// one more ease and put in again.
fn reload_fade(game: &mut Game<'_>) {
    use mod_dark_loading_screen::fade;
    let Some(reload) = &mut game.pack_reload else {
        fade::set_reload_clock(Default::default());
        return;
    };
    let (now, second) = (std::time::Instant::now(), std::time::Duration::from_secs(1));
    let later = now + second * 3;
    if !reload.overlay.ready_to_finish(later) && !reload.overlay.complete(later) {
        // A new overlay, not drawn yet.
        fade::set_reload_clock(Default::default());
        return;
    }
    let mut clock = fade::reload_clock();
    // The overlay keeps its times to itself, but says when a time since them is over.
    let since = |over: &dyn Fn(std::time::Instant) -> bool, length: std::time::Duration| {
        let (mut early, mut late) = (now.checked_sub(second * 600).unwrap_or(now), later);
        if !over(late) {
            return None;
        }
        while late.duration_since(early) > std::time::Duration::from_micros(10) {
            let middle = early + late.duration_since(early) / 2;
            if over(middle) { late = middle } else { early = middle }
        }
        late.checked_sub(length)
    };
    if clock.fade_in_start.is_none() {
        // The first draw.
        clock.fade_in_start = since(&|t| reload.overlay.ready_to_finish(t), second);
    }
    if clock.fade_out_start.is_none() {
        clock.fade_out_start = since(&|t| reload.overlay.complete(t), second * 2);
    }
    fade::set_reload_clock(clock);
    let (Some(start), finish) = fade::modified(clock, now, &mod_dark_loading_screen::DarkLoadingScreen::config()) else { return };
    let progress = reload.overlay.frame(now, 0.0, fade::ONE_EASE).progress / 0.95;
    let mut overlay = horizon_client::level_loading::ReloadOverlay::default();
    let _ = overlay.frame(start, progress / (1.0 - 0.95), fade::ONE_EASE);
    if let Some(finish) = finish {
        overlay.finish(finish);
    }
    reload.overlay = overlay;
}
