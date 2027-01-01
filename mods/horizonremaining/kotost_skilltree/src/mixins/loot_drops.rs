fn skill_loot_drops(game: &crate::game::Game<'_>, context: &crate::game::kst_types::NativeLootDrops<'_>, drops: &mut Vec<horizon_client::items::ItemStack>) {
    crate::game::kotost_skilltree::loot_drops(game.res.items(),context, drops);
}
