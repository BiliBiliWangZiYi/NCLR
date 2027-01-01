// `NameRenderer.renderLabel` and `RenderUtils.drawTextWithBackground`: a styled name on a dark
// ground, facing the camera. The mod submits a world text whose string only names the label.

use super::*;
use horizon_client::hud::HudBatch;
use horizon_gameplay::api_values::TryIntoEngine;
use mod_api::WorldDepth;
use std::ops::ControlFlow;

pub(in crate::game) fn draw(
    game: &Game<'_>,
    draw: &mut WorldGeometry,
    text: &WorldText,
) -> ControlFlow<Result<(), DrawError>> {
    let Some(label) = mod_chesttracker::world_label(&text.text) else { return ControlFlow::Continue(()) };
    let Ok(line) = label.text.try_into_engine(&()) else { return ControlFlow::Break(Ok(())) };
    ControlFlow::Break(quads(game, draw, text, &line, label.background))
}

fn quads(
    game: &Game<'_>,
    draw: &mut WorldGeometry,
    text: &WorldText,
    line: &Text,
    background: WorldDepth,
) -> Result<(), DrawError> {
    let offset = DVec3::from(text.at) - DVec3::from(draw.camera());
    let atlas = &game.gui.atlas;
    let width = atlas.font.width_text(line).ceil();
    let x = -width / 2.0;
    let mut layer = |depth: WorldDepth, fill: Option<u32>, glyphs: bool| {
        let mut batch = HudBatch::scratch([1, 1]);
        if let Some(colour) = fill {
            batch.fill(atlas, x - 1.0, -1.0, width + 1.0, 11.0, colour);
        }
        let behind = batch.vertices.len();
        if glyphs {
            batch.text_styled(atlas, line, x, 0.0, 0xFFFF_FFFF, false);
        }
        let mut out = Vec::new();
        game.project_name_tag_quads(offset, 0.0, text.scale, &batch.vertices, behind, &mut out);
        game.text_patches.borrow_mut().extend(std::mem::take(&mut batch.patches));
        draw.atlas_quads(depth, &out)
    };
    let colour = game.settings.text_background(0.25);
    let fill = (colour != 0).then_some(colour);
    if background == text.depth {
        return layer(text.depth, fill, true);
    }
    if fill.is_some() {
        layer(background, fill, false)?;
    }
    layer(text.depth, None, true)
}
