// bossBarMaxEntry: the first bars only.
fn tm_boss_max(mut value: Vec<horizon_client::hud_overlays::BossBar>) -> Vec<horizon_client::hud_overlays::BossBar> {
    if let Ok(max) = usize::try_from(mod_tweakermore::flags::number("bossBarMaxEntry") as i64) {
        value.truncate(max);
    }
    value
}
