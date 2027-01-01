fn skill_key(game: &mut crate::game::Game<'_>, key: &str, action: mod_api::KeyAction) {
    if !matches!(action,mod_api::KeyAction::Repeat) {
  crate::game::kotost_skilltree::key(game,key,matches!(action,mod_api::KeyAction::Press));
 }
}
