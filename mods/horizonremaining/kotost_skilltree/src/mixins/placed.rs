fn skill_placed(game: &mut crate::game::Game<'_>, placed: [i32; 3]) {
    if game.lan_acting_uuid.is_some() && let Some(stack)=game.held().cloned() {
   crate::game::kotost_skilltree::placed(game,&stack,placed);
 }
}
