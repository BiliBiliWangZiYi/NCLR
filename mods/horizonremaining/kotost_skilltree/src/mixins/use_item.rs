fn skill_use_item(game: &mut crate::game::Game<'_>, click: &BlockClick<'_>) {
    use crate::game::api_values::TryIntoEngine;
 if let Some(st)=click.stack.and_then(|s|s.try_into_engine(game.res.items()).ok()){crate::game::kotost_skilltree::use_item_on(game,&st);}
}
