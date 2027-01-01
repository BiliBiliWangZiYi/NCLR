fn skill_anvil(player: u128, value: &mut crate::menu::AnvilUpdate) {
    crate::game::kotost_skilltree::anvil_update(player,&value.left,value.right.as_ref(),&mut value.output,&mut value.xp_cost,&mut value.material_cost);
}
