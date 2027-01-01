// `BeehiveBlockMixin`: a bottle about to take a full hive's honey.
fn honey(game: &mut Game<'_>, pos: [i32; 3], held: Option<&ItemStack>) {
    if held.is_some_and(|stack| &*stack.item == "minecraft:glass_bottle") {
        crate::game::client_ambient::pi_events_eg_particle_interactions::bottled_honey(game, pos);
    }
}
