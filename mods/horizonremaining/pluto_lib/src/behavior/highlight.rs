//! The highlight family — the port of production's
//! `world_primitives` receiver (hooks.rs 4347–4399, pin 441f49d5).
//!
//! Production rode a pack-adjacent primitives event; on this API
//! the same work lands on `render_level_stage`: the draw surface
//! is `WorldDrawContext::lines` (vocab `src/host/draw.rs:461`),
//! and the view facts production read through its client host
//! exist here as `ClientHost::crosshair_target`
//! (`src/host/client_view.rs:141`), `ClientHost::local_player`
//! (`src/host/menus.rs:67`) and `LevelRef::world_border`
//! (generated host impl L1719: `[min_x, min_z, max_x, max_z]`,
//! `src/host/levels.rs:197`). Two production facts change shape,
//! recorded:
//!
//! - The block reach: production took the mode from a pack-side
//!   recorder (`pluto_highlight_mode`) because no host read
//!   stated it; here the local player's own `game_mode` read
//!   states it, and the same `block_reach_for_mode` mapping
//!   applies.
//! - The target distance: production's view hit carried it;
//!   `CrosshairTarget` carries the hit point instead, so the
//!   distance is the eye-to-point length, the same quantity.
//!
//! The outlines are drawn at the `AfterLevel` stage (where the
//! debug renderers draw, `src/client/world_draw.rs:101`), each
//! highlighted block as the twelve edges of its unit cube through
//! `WorldLine` with production's colour and width and depth
//! testing on — production's `box_outline` over the primitives
//! batch. `hardness_at` is `&|_| None`: production never passed
//! a hardness read either (its facts literal omits the field's
//! clause source — the vendored pure's default answer), so the
//! default block predicate's hardness clause compares against
//! None exactly as it did.

use super::{convert, keys};
use crate::pure::base::Identifier;
use crate::pure::highlight_api_v1::{self, HighlightFacts, HighlightTarget};

/// The twelve edges of the unit cube at `pos`, production's
/// `box_outline` spelled out as lines.
fn box_lines(pos: [i32; 3], lines: &mut Vec<mod_api::WorldLine>) {
    let min = [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])];
    let max = [min[0] + 1.0, min[1] + 1.0, min[2] + 1.0];
    let corner = |x: f64, y: f64, z: f64| [x, y, z];
    let edges: [([f64; 3], [f64; 3]); 12] = [
        (corner(min[0], min[1], min[2]), corner(max[0], min[1], min[2])),
        (corner(min[0], min[1], min[2]), corner(min[0], max[1], min[2])),
        (corner(min[0], min[1], min[2]), corner(min[0], min[1], max[2])),
        (corner(max[0], max[1], max[2]), corner(min[0], max[1], max[2])),
        (corner(max[0], max[1], max[2]), corner(max[0], min[1], max[2])),
        (corner(max[0], max[1], max[2]), corner(max[0], max[1], min[2])),
        (corner(max[0], min[1], min[2]), corner(max[0], max[1], min[2])),
        (corner(max[0], min[1], min[2]), corner(max[0], min[1], max[2])),
        (corner(min[0], max[1], min[2]), corner(min[0], max[1], max[2])),
        (corner(min[0], max[1], min[2]), corner(max[0], max[1], min[2])),
        (corner(min[0], min[1], max[2]), corner(min[0], max[1], max[2])),
        (corner(min[0], min[1], max[2]), corner(max[0], min[1], max[2])),
    ];
    for (from, to) in edges {
        lines.push(mod_api::WorldLine::new(
            from,
            to,
            highlight_api_v1::OUTLINE_ARGB,
            highlight_api_v1::OUTLINE_WIDTH,
            mod_api::WorldDepth::Tested,
        ));
    }
}

/// The `render_level_stage` body: production's outline pass.
pub fn render_level_stage(
    host: &dyn mod_api::ClientHost,
    event: &mut mod_api::RenderLevelStageEvent<'_>,
) {
    if event.stage != mod_api::RenderLevelStage::AfterLevel {
        return;
    }
    let host_ref: &dyn mod_api::Host = host;
    let Some(player) = host.local_player() else { return };
    let entity = player.entity();
    let Some(level) = player.level(host_ref) else { return };
    // The stack in the main hand.
    let main_hand = host_ref
        .living(entity)
        .and_then(|living| living.hand_item(host_ref, mod_api::Hand::Main))
        .and_then(|stack| convert::slot_of(host_ref, &stack));
    // The block the view rests on.
    let target = match host.crosshair_target() {
        Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) => {
            let pos = [pos.x, pos.y, pos.z];
            let block = level
                .block(host_ref, pos)
                .map(|key| keys::block_id(host_ref, key))
                .and_then(|id| Identifier::parse(&id).ok());
            let eye = entity.eye_position(host_ref).unwrap_or(hit.point);
            let distance = ((hit.point[0] - eye[0]).powi(2)
                + (hit.point[1] - eye[1]).powi(2)
                + (hit.point[2] - eye[2]).powi(2))
            .sqrt() as f32;
            block.map(|block| HighlightTarget { pos, face: hit.face, block, distance })
        }
        _ => None,
    };
    let (yaw, pitch) = entity
        .rotation(host_ref)
        .map(|rotation| (rotation[0], rotation[1]))
        .unwrap_or((0.0, 0.0));
    let block_reach = player
        .game_mode(host_ref)
        .map(|mode| highlight_api_v1::block_reach_for_mode(mode.id()))
        .unwrap_or(highlight_api_v1::SURVIVAL_BLOCK_REACH);
    let border = level.world_border(host_ref);
    let in_world_border = move |pos: [i32; 3]| {
        let Some([min_x, min_z, max_x, max_z]) = border else { return true };
        (f64::from(pos[0]) + 1.0) > min_x
            && f64::from(pos[0]) < max_x
            && (f64::from(pos[2]) + 1.0) > min_z
            && f64::from(pos[2]) < max_z
    };
    let block_at = |pos: [i32; 3]| {
        level
            .block(host_ref, pos)
            .map(|key| keys::block_id(host_ref, key))
            .and_then(|id| Identifier::parse(&id).ok())
    };
    let in_tag_at = |pos: [i32; 3], tag: &Identifier| {
        let Some(key) = level.block(host_ref, pos) else { return false };
        host_ref.block_in_tag(key, &tag.to_string()).unwrap_or(false)
    };
    let facts = HighlightFacts {
        main_hand: main_hand.as_ref(),
        target,
        yaw,
        pitch,
        block_reach,
        in_world_border: &in_world_border,
        block_at: &block_at,
        in_tag_at: &in_tag_at,
        hardness_at: &|_| None,
    };
    let positions = highlight_api_v1::highlight_positions(&facts);
    if positions.is_empty() {
        return;
    }
    let mut lines = Vec::new();
    for pos in positions {
        box_lines(pos, &mut lines);
    }
    let _ = event.draw.lines(&lines);
}
