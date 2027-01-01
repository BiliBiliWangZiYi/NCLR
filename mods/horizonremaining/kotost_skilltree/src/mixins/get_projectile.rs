fn skill_get_projectile(game: &crate::game::Game<'_>, player: Option<u128>, weapon: &horizon_client::items::ItemStack, projectile: &mut Option<horizon_client::items::ItemStack>) {
    crate::game::kotost_skilltree::get_projectile(
                    game,
                    player,
                    weapon,
                    projectile,
                );
}
