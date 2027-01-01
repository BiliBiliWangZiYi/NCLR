// scoreboardSideBarScale: about the screen's right edge, at the height of the list's bottom.
fn tm_sidebar_scale(value: (), batch: &mut HudBatch) {
    let _ = value;
    let Some(from) = mod_tweakermore::stash::take::<usize>("sidebar") else { return };
    let Some(scale) = mod_tweakermore::flags::modified("scoreboardSideBarScale").map(|s| s as f32) else { return };
    let x = batch.width.trunc();
    // The entries' background is the lowest thing drawn and ends at `h / 2 + height / 3`.
    let y = batch.vertices.iter().skip(from).map(|v| v.pos[1]).fold(0.0f32, f32::max);
    for v in batch.vertices.iter_mut().skip(from) {
        v.pos = [x + (v.pos[0] - x) * scale, y + (v.pos[1] - y) * scale];
    }
}
