// Skeleton helper for [[native.mixin]] pluto-entity-particle-host-event
// (handle_mob_events, MODIFY_VARIABLE on the `e` load). The real body
// lets the item-particle seam consume a custom event once before the
// native enum consumer sees it, and forwards every event unchanged.
fn pluto_entity_particle_event(value: MobEvent, game: &mut Game<'_>) -> MobEvent {
    value
}
