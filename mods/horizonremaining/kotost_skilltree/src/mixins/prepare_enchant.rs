fn skill_prepare_enchant(player: u128, costs: &mut [i32; 3]) {
    crate::game::kotost_skilltree::prepare_enchant(player, costs);
}
