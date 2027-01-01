// The pad flies the drone, not the player.
fn keep_pad(game: &mut Game<'_>, value: PadState) -> PadState {
    hardware::fpvfreecam_pads::keep(game, value)
}
