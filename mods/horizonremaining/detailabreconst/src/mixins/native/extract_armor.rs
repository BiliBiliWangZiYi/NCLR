// `Hud.extractArmor` draws no armor of its own, and the detailed bar is there instead.
fn extract_armor(
    game: &Game<'_>,
    i: &horizon_client::hud_layout::HealthInputs,
    out: &mut Vec<horizon_client::hud_layout::GuiDraw>,
) {
    use horizon_client::hud_layout::GuiDraw;
    let Some(bar) = mod_detailabreconst::mixins::armor_bar_mixin::take_bar() else {
        return;
    };
    let armor = |draw: &GuiDraw| matches!(draw, GuiDraw::Sprite { sprite, .. } if sprite.starts_with("hud/armor_"));
    let start = out.iter().position(armor).unwrap_or(0);
    out.retain(|draw| !armor(draw));
    // `numHealthRows` as the layout has just computed it (it counts the health still shown).
    let max_health = i.max_health.max(game.health_hud.display_health.max(i.health.ceil() as i32) as f32);
    let rows = ((max_health + i.absorption.ceil()) / 2.0 / 10.0).ceil() as i32;
    let row_height = (10 - (rows - 2)).max(3);
    // The mod's draws (`Texture`, `Fill`, `Push`, `Pop` are all the armor bar emits) as the game's
    // own, before the hearts as in vanilla.
    let draws: Vec<GuiDraw> = bar.place(rows, row_height).into_iter().filter_map(|draw| match draw {
        mod_api::GuiDraw::Texture { id, x, y, w, h, uv, src, tex, color } => {
            Some(GuiDraw::Texture { id, x, y, w, h, uv, src, tex, color })
        }
        mod_api::GuiDraw::Fill { x0, y0, x1, y1, color } => Some(GuiDraw::Fill { x0, y0, x1, y1, color }),
        mod_api::GuiDraw::Push(ops) => Some(GuiDraw::Push(ops)),
        mod_api::GuiDraw::Pop => Some(GuiDraw::Pop),
        _ => None,
    }).collect();
    out.splice(start..start, draws);
}
