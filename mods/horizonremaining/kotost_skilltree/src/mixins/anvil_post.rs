fn skill_anvil_post(game: &mut crate::game::Game<'_>, player: u128, craft: &mod_api::item::menu::AnvilCraft) {
    use crate::game::api_values::TryIntoEngine;
 let left=craft.left.as_ref().and_then(|v|v.try_into_engine(game.res.items()).ok());
 let right=craft.right.as_ref().and_then(|v|v.try_into_engine(game.res.items()).ok());
 crate::game::kotost_skilltree::anvil_taken(player,left.as_ref(),right.as_ref());
}
