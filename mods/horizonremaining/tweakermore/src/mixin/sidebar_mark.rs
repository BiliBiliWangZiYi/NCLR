// scoreboardSideBarScale: where the side bar's own vertices start.
fn tm_sidebar_mark(batch: &mut HudBatch) {
    mod_tweakermore::stash::put("sidebar", batch.vertices.len());
}
