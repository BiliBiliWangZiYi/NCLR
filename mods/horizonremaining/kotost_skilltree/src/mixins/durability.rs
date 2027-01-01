fn skill_durability(game: &mut crate::game::Game<'_>, stack: &horizon_client::items::ItemStack, loss: u32) -> u32 {
    if loss>0 && let Some(uuid)=game.lan_acting_uuid {
   let mut cancel=false;
   crate::game::kotost_skilltree::item_damaged(game,uuid,&stack.item,&mut cancel);
   if cancel {return 0}
 }
 loss
}
