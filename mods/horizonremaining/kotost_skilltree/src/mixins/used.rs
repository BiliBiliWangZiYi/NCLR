fn skill_used(stack: &horizon_client::items::ItemStack, entity: Option<i32>) {
    crate::game::kotost_skilltree::used(stack, entity);
}
