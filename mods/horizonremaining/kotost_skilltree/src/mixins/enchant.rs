fn skill_enchant(game: &crate::game::Game<'_>, gi: usize, result: Option<horizon_client::items::ItemStack>) -> Option<horizon_client::items::ItemStack> {
    let mut value=result;
 if let Some(st)=value.as_mut() && let Some(host)=game.lan.as_ref() {crate::game::kotost_skilltree::amplify(host.hub.guests[gi].uuid,st);}
 value
}
