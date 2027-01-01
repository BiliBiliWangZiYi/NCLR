fn wrap_screen_render(
    batch: &mut HudBatch,
    atlas: &horizon_client::hud::HudAtlas,
    draws: &Vec<horizon_client::screen_draw::Draw>,
    original: impl FnOnce(&mut HudBatch, &horizon_client::hud::HudAtlas, &Vec<horizon_client::screen_draw::Draw>) -> Option<usize>,
) -> Option<usize> {
    // wrapBackgroundFill + wrapScreenRender: the background fill and the widgets (the first
    // `wrapped` draws) under `pose().translate(0, displacement)`; the rest as drawn.
    let displacement = mod_chatanimation::mixin::chat_screen_mixin::displacement();
    // Both lie in the bottom 14 pixels; the command suggestions, drawn after them, are all above.
    let top = batch.height as i32 - 14;
    let wrapped = draws
        .iter()
        .position(|d| {
            use horizon_client::screen_draw::Draw as D;
            matches!(d, D::Fill { y0: y, .. } | D::Highlight { y0: y, .. } | D::Text { y, .. } | D::Sprite { y, .. } | D::Blit { y, .. } if *y < top)
        })
        .unwrap_or(draws.len());
    if displacement == 0.0 || wrapped == 0 || wrapped > draws.len() {
        return original(batch, atlas, draws);
    }
    let start = batch.vertices.len();
    let first = horizon_client::screen_draw::paint(batch, atlas, &draws[..wrapped]);
    for v in &mut batch.vertices[start..] {
        v.pos[1] += displacement;
    }
    let rest = draws[wrapped..].to_vec();
    let second = original(batch, atlas, &rest);
    first.or(second.map(|i| i + wrapped))
}
