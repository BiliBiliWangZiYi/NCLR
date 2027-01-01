// bossBarMaxEntry: without the game's own limit of a third of the screen.
fn tm_boss_height(h: i32) -> i32 {
    if mod_tweakermore::flags::number("bossBarMaxEntry") >= 0.0 { i32::MAX } else { h }
}
