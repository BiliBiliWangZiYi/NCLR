// playerListScale: where the player list's own vertices start.
fn tm_tab_list_mark(batch: &mut HudBatch) {
    mod_tweakermore::stash::put("tab_list", batch.vertices.len());
}
