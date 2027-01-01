// `MixinEntityRenderDispatcher.shouldRender` for the entities that have their own lists (mobs go
// through `render_living_pre`): a list that isn't drawn is set aside for the entity pass, so its
// models, shadows and name tags go with it. Also `tweakRenderLimitEntities` for items and orbs.
fn tw_entity_hide(game: &mut Game<'_>) {
    use mod_tweakeroo_port::flags::{disabled, int, tweak};
    use mod_tweakeroo_port::options::{dis, tw};
    use mod_tweakeroo_port::stash::put;
    let all = disabled(dis::ENTITY_RENDERING);
    let falling = all || disabled(dis::FALLING_BLOCK_ENTITY_RENDERING);
    let stands = all || disabled(dis::ARMOR_STAND_RENDERING);
    let dragon = all || disabled(dis::DEAD_MOB_RENDERING) && game.dragon.as_ref().is_some_and(|d| d.death_time > 0);
    let limit = |name: &str| {
        if tweak(tw::RENDER_LIMIT_ENTITIES) { usize::try_from(int(name)).ok() } else { None }
    };
    let (item_limit, orb_limit) = (limit("renderLimitItem"), limit("renderLimitXPOrb"));
    macro_rules! aside {
        ($key:literal, $hidden:expr, $list:expr) => {
            if $hidden {
                put($key, std::mem::take(&mut $list));
            }
        };
    }
    // A limited list is drawn from a copy of its first entries.
    macro_rules! aside_or_limit {
        ($key:literal, $limit:expr, $list:expr) => {
            if all {
                put($key, std::mem::take(&mut $list));
            } else if let Some(max) = $limit.filter(|&max| max < $list.len()) {
                let mut few = $list.clone();
                let mut seen = 0;
                few.retain(|_| {
                    seen += 1;
                    seen <= max
                });
                put($key, std::mem::replace(&mut $list, few));
            }
        };
    }
    aside!("projectiles", all, game.creatures.projectiles);
    aside_or_limit!("dropped", item_limit, game.dropped);
    aside_or_limit!("orbs", orb_limit, game.orbs);
    aside!("falling", falling, game.falling);
    aside!("tnts", all, game.tnts);
    aside!("paintings", all, game.paintings);
    aside!("frames", all, game.item_frames);
    aside!("armor_stands", stands, game.armor_stands);
    aside!("cushions", all, game.cushions);
    aside!("boats", all, game.boats);
    aside!("carts", all, game.carts);
    aside!("hook", all, game.hook);
    aside!("remote_hooks", all, game.remote_hooks);
    aside!("tridents", all, game.tridents);
    aside!("rockets", all, game.rockets);
    aside!("thrown", all, game.potions.thrown);
    aside!("fangs", all, game.fangs.list);
    aside!("spawners", all, game.ominous_spawners);
    aside!("dragons", dragon, game.dragon);
    aside!("crystals", all, game.crystals);
    aside!("eyes", all, game.end.eyes);
    aside!("displays", all, game.text_displays);
    // `isPositionValidForRendering`: what hangs in a hidden place, and with `selectiveBlocksHideEntities` everything there.
    if all || mod_tweakeroo_port::selective::view().is_none() {
        return;
    }
    macro_rules! aside_where {
        ($key:literal, $list:expr, $e:ident => $at:expr) => {
            if $list.iter().any(|$e| mod_tweakeroo_port::selective::hides_at($at)) {
                let mut few = $list.clone();
                few.retain(|$e| !mod_tweakeroo_port::selective::hides_at($at));
                let whole = std::mem::replace(&mut $list, few);
                if !mod_tweakeroo_port::stash::has($key) {
                    put($key, whole);
                }
            }
        };
    }
    aside_where!("paintings", game.paintings, e => e.pos.map(f64::from));
    aside_where!("frames", game.item_frames, e => e.pos.map(f64::from));
    if mod_tweakeroo_port::flags::bool("selectiveBlocksHideEntities") {
        aside_where!("projectiles", game.creatures.projectiles, e => [e.position.x, e.position.y, e.position.z]);
        aside_where!("dropped", game.dropped, e => [e.position.x, e.position.y, e.position.z]);
        aside_where!("orbs", game.orbs, e => [e.position.x, e.position.y, e.position.z]);
        aside_where!("falling", game.falling, e => [e.position.x, e.position.y, e.position.z]);
        aside_where!("tnts", game.tnts, e => [e.position.x, e.position.y, e.position.z]);
        aside_where!("armor_stands", game.armor_stands, e => [e.position.x, e.position.y, e.position.z]);
        aside_where!("cushions", game.cushions, e => [e.position.x, e.position.y, e.position.z]);
        aside_where!("boats", game.boats, e => [e.position.x, e.position.y, e.position.z]);
        aside_where!("carts", game.carts, e => [e.position.x, e.position.y, e.position.z]);
        let hidden: Vec<_> = game.tridents.extract_if(|e| mod_tweakeroo_port::selective::hides_at([e.position.x, e.position.y, e.position.z])).collect();
        if !hidden.is_empty() {
            put("tridents_hidden", hidden);
        }
        let hidden: Vec<_> = game.rockets.extract_if(|e| mod_tweakeroo_port::selective::hides_at([e.position.x, e.position.y, e.position.z])).collect();
        if !hidden.is_empty() {
            put("rockets_hidden", hidden);
        }
        aside_where!("thrown", game.potions.thrown, e => [e.position.x, e.position.y, e.position.z]);
        aside_where!("crystals", game.crystals, e => [e.position.x, e.position.y, e.position.z]);
        let ids: Vec<i32> = game.text_displays.iter().filter(|(_, e)| mod_tweakeroo_port::selective::hides_at(e.position().to_array())).map(|(id, _)| *id).collect();
        let hidden: Vec<_> = ids.into_iter().filter_map(|id| Some((id, game.text_displays.remove(&id)?))).collect();
        if !hidden.is_empty() {
            put("displays_hidden", hidden);
        }
    }
}
