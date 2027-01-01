// Puts back what `entity_hide` took.
fn tm_entity_restore(
    value: (Vec<Vertex>, Arc<[StaticSectionSnapshot]>, Vec<[i32; 3]>, StaticCacheFrameStats,),
    game: &mut Game<'_>,
) -> (Vec<Vertex>, Arc<[StaticSectionSnapshot]>, Vec<[i32; 3]>, StaticCacheFrameStats,) {
    macro_rules! back {
        ($($key:literal $list:expr;)*) => {
            $(if let Some(saved) = mod_tweakermore::stash::take($key) { $list = saved; })*
        };
    }
    back! {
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
    if let Some(dying) = mod_tweakermore::stash::take::<Vec<(usize, _, _)>>("dying") {
        for (i, death, hurt) in dying {
            if let Some(m) = game.mobs.get_mut(i) {
                (m.death_time, m.hurt_time) = (death, hurt);
            }
        }
    }
    value
}
