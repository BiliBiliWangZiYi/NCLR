fn skill_prepare_craft(player: u128, result: &mut Option<horizon_client::items::ItemStack>) {
    crate::game::kotost_skilltree::prepare_craft(player, result);
}
