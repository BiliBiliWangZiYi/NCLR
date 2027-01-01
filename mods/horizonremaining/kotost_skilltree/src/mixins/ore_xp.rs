fn skill_ore_xp(pos: BlockPos, value: BlockDrops) -> BlockDrops {
    let mut result=value;
 if !result.canceled {crate::game::kotost_skilltree::block_exp([pos.x,pos.y,pos.z],&mut result.experience);}
 result
}
