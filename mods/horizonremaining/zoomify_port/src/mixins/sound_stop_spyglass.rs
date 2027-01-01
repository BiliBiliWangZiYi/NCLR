// SpyglassItemMixin.zoomify$shouldPlaySpyglassSound, `stopUsing`: the sound is the function's last step.
fn sound_stop_spyglass(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    let _ = game;
    if mod_zoomify_port::hooks::spyglass_item_sound() {
        ::core::ops::ControlFlow::Continue(())
    } else {
        ::core::ops::ControlFlow::Break(())
    }
}
