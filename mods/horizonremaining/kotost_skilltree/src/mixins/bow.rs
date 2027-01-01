fn skill_bow(stack: &horizon_client::items::ItemStack, charge: &mut i32) {
    *charge=crate::game::kotost_skilltree::bow_ticks(stack,*charge);
}
