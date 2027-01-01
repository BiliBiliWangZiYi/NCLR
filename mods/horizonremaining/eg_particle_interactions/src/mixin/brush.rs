// `mixin/client/items/BrushItem`
fn brush(game: &mut Game<'_>, hit: &Hit, off_hand: bool) -> ::core::ops::ControlFlow<()> {
    crate::game::client_ambient::pi_events_eg_particle_interactions::brush(game, hit, off_hand)
}
