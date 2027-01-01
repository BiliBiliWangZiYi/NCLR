// For Horizon: see the manifest.
fn armorposer_tick_pre(game: &mut Game<'_>) {
    crate::game::remote::armorposer_native::tick(game);
}
