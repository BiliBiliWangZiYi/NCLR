// disableEntityModelRendering, and disableEntityDeathTilting: what the frame's entity pass finds.
fn tm_entity_hide(game: &mut Game<'_>) {
    use mod_tweakermore::flags::on;
    use mod_tweakermore::stash::put;
    if on("disableEntityModelRendering") {
        macro_rules! aside {
            ($($key:literal $list:expr;)*) => { $(put($key, std::mem::take(&mut $list));)* };
        }
        aside! {
            "mobs" game.mobs;
            "projectiles" game.creatures.projectiles;
            "dropped" game.dropped;
            "orbs" game.orbs;
            "falling" game.falling;
            "tnts" game.tnts;
            "paintings" game.paintings;
            "frames" game.item_frames;
            "armor_stands" game.armor_stands;
            "cushions" game.cushions;
            "boats" game.boats;
            "carts" game.carts;
            "hook" game.hook;
            "remote_hooks" game.remote_hooks;
            "tridents" game.tridents;
            "rockets" game.rockets;
            "thrown" game.potions.thrown;
            "fangs" game.fangs.list;
            "spawners" game.ominous_spawners;
            "dragons" game.dragon;
            "crystals" game.crystals;
            "eyes" game.end.eyes;
            "displays" game.text_displays;
        }
    } else if on("disableEntityDeathTilting") {
        // Still red (`hasRedOverlay`), but not falling over.
        let mut dying = Vec::new();
        for (i, m) in game.mobs.iter_mut().enumerate() {
            if m.death_time > 0 {
                dying.push((i, m.death_time, m.hurt_time));
                m.hurt_time = m.hurt_time.max(1);
                m.death_time = 0;
            }
        }
        if !dying.is_empty() {
            put("dying", dying);
        }
    }
}
