fn render(game: &Game<'_>, batch: &mut HudBatch, can_hurt: bool) -> ::core::ops::ControlFlow<()> {
    crate::game::stations::fnr_hit::render(game, batch, can_hurt);
    ::core::ops::ControlFlow::Break(())
}
