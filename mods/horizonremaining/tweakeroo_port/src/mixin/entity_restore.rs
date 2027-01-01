// Puts back the lists `entity_hide` set aside.
fn tw_entity_restore(
    value: (Vec<Vertex>, Arc<[StaticSectionSnapshot]>, Vec<[i32; 3]>, StaticCacheFrameStats,),
    game: &mut Game<'_>,
) -> (Vec<Vertex>, Arc<[StaticSectionSnapshot]>, Vec<[i32; 3]>, StaticCacheFrameStats,) {
    macro_rules! back {
        ($key:literal, $list:expr) => {
            if let Some(saved) = mod_tweakeroo_port::stash::take($key) {
                $list = saved;
            }
        };
    }
    back!("projectiles", game.creatures.projectiles);
    back!("dropped", game.dropped);
    back!("orbs", game.orbs);
    back!("falling", game.falling);
    back!("tnts", game.tnts);
    back!("paintings", game.paintings);
    back!("frames", game.item_frames);
    back!("armor_stands", game.armor_stands);
    back!("cushions", game.cushions);
    back!("boats", game.boats);
    back!("carts", game.carts);
    back!("hook", game.hook);
    back!("remote_hooks", game.remote_hooks);
    back!("tridents", game.tridents);
    back!("rockets", game.rockets);
    back!("thrown", game.potions.thrown);
    back!("fangs", game.fangs.list);
    back!("spawners", game.ominous_spawners);
    back!("dragons", game.dragon);
    back!("crystals", game.crystals);
    back!("eyes", game.end.eyes);
    back!("displays", game.text_displays);
    macro_rules! more {
        ($key:literal, $list:expr) => {
            // The list only says which type to expect.
            let mut kept = std::mem::take(&mut $list);
            let mut hidden = kept.extract_if(|_| false).collect::<Vec<_>>();
            if let Some(saved) = mod_tweakeroo_port::stash::take($key) {
                hidden = saved;
            }
            hidden.into_iter().for_each(|e| kept.push(e));
            $list = kept;
        };
    }
    if mod_tweakeroo_port::selective::view().is_some() {
        more!("tridents_hidden", game.tridents);
        more!("rockets_hidden", game.rockets);
        let mut hidden = game.text_displays.extract_if(|_, _| false).collect::<Vec<_>>();
        if let Some(saved) = mod_tweakeroo_port::stash::take("displays_hidden") {
            hidden = saved;
        }
        game.text_displays.extend(hidden);
    }
    value
}
