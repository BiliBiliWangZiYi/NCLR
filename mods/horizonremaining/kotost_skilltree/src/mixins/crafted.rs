fn skill_crafted(player: u128, stack: &horizon_client::items::ItemStack) {
    crate::game::kotost_skilltree::item_crafted(player, stack);
}
