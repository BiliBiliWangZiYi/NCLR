// `InputBackend.controllers` and `read`.
fn read_pads(game: &mut Game<'_>) {
    let _ = game;
    hardware::fpvfreecam_pads::read();
}
