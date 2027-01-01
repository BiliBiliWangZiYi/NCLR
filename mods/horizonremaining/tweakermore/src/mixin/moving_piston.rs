// movingPistonBlockSelectable: a moving piston's outline is a full cube.
fn tm_moving_piston(value: Vec<[f64; 6]>, game: &Game<'_>, world: &World, pos: [i32; 3], player: bool) -> Vec<[f64; 6]> {
    if !player || !mod_tweakermore::flags::MOVING_PISTON.load(std::sync::atomic::Ordering::Relaxed) {
        return value;
    }
    if mod_tweakermore::flags::on("movingPistonBlockSelectableCreativeOnly") && !game.creative {
        return value;
    }
    let state = world.block(pos[0], pos[1], pos[2]);
    if &*game.res.facts().get(state).name != "minecraft:moving_piston" {
        return value;
    }
    let [x, y, z] = pos.map(f64::from);
    vec![[x, y, z, x + 1.0, y + 1.0, z + 1.0]]
}
