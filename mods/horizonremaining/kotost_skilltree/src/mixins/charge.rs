fn skill_charge(stack: &horizon_client::items::ItemStack, vanilla: u32) -> u32 {
    crate::game::kotost_skilltree::charge_time(stack,vanilla)
}
