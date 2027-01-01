// playerListScale: about the middle of the list's top edge, 10 below the screen's.
fn tm_tab_list_scale(layer: &str, batch: &mut HudBatch) {
    if layer != "minecraft:tab_list" {
        return;
    }
    let Some(from) = mod_tweakermore::stash::take::<usize>("tab_list") else { return };
    let Some(scale) = mod_tweakermore::flags::modified("playerListScale").map(|s| s as f32) else { return };
    let x = batch.width.trunc() / 2.0;
    for v in batch.vertices.iter_mut().skip(from) {
        v.pos = [x + (v.pos[0] - x) * scale, 10.0 + (v.pos[1] - 10.0) * scale];
    }
}
