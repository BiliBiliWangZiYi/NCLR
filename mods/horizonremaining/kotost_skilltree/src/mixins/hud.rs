fn skill_hud(game: &mut crate::game::Game<'_>, batch: &mut horizon_client::hud::HudBatch) {
    let mut corners = horizon_client::extras_hud::Corners::new(batch.width,batch.height,game.effect_rows_height());
 crate::game::kotost_skilltree::hud(game,batch,&mut corners);
}
