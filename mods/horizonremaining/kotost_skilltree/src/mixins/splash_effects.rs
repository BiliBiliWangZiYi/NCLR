fn skill_splash_effects(game: &crate::game::Game<'_>, item: horizon_client::items::ItemStack) -> horizon_client::items::ItemStack {
    crate::game::kotost_skilltree::thrown(game.lan_acting_uuid,item)
}
