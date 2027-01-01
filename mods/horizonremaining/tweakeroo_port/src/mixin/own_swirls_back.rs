// Puts back the effects `own_swirls` set aside.
fn tw_own_swirls_back(value: (), game: &mut Game<'_>) -> () {
    if let Some(list) = mod_tweakeroo_port::stash::take("effects") {
        game.potions.effects.list = list;
    }
    value
}
