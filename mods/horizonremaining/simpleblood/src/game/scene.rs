// `SceneRenderer`: the settings' little scenes, drawn where the game would draw a scene of blocks.

use horizon_client::hud::{HudBatch, OverlayDepth};
use mod_simpleblood::gui::figure::Quad;
use mod_simpleblood::gui::scene;

use crate::game::Game;

/// False when the scene is not one of the mod's.
pub(crate) fn draw(game: &Game<'_>, batch: &mut HudBatch, [x0, y0, x1, y1]: [f32; 4]) -> bool {
    let Some(painted) = scene::take() else { return false };
    let white = horizon_client::gfx::lightning::white_uv(&game.gui.atlas.font.white());
    let dim = game.renderer.as_ref().map(|r| &r.lightmap_pixels).filter(|p| p[3] != 0).map_or([255; 3], |p| {
        let at = (2 * 16 + 2) * 4;
        [p[at], p[at + 1], p[at + 2]]
    });
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let start = batch.vertices.len();
    let put = |batch: &mut HudBatch, q: &Quad| {
        let uv = if q.texture.is_empty() {
            [white; 4]
        } else {
            let sprites = &game.gui.atlas.sprites;
            let bare = || sprites.get(q.texture.strip_prefix("simpleblood:particle/")?);
            let particle = || game.particles.atlas.get(q.texture.as_str()).map(|(rect, _)| rect);
            let Some(r) = particle().or_else(|| sprites.get(q.texture.as_str())).or_else(bare) else { return };
            q.uv.map(|[u, v]| [r.u0 + (r.u1 - r.u0) * u, r.v0 + (r.v1 - r.v0) * v])
        };
        let light = if q.dim { dim } else { [255; 3] };
        let c = |shift: u32, k: usize| (q.argb >> shift & 0xff) * u32::from(light[k]) / 255;
        let color = q.argb & 0xFF00_0000 | c(0, 2) << 16 | c(8, 1) << 8 | c(16, 0);
        batch.quad_3d(q.p.map(|[x, y, z]| [cx + x, cy + y, z]), uv, color);
    };
    painted.solid.iter().for_each(|q| put(batch, q));
    let over = batch.vertices.len();
    painted.over.iter().for_each(|q| put(batch, q));
    let end = batch.vertices.len();
    let runs = (end > over).then_some((end, OverlayDepth::Tested));
    batch.depth_overlays_since(start, over, [x0, y0, x1, y1], runs);
    true
}
