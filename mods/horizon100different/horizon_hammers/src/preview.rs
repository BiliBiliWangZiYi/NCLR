use mod_api::{ClientHost, EquipmentSlot, SubmitCustomGeometryEvent, WorldDepth, WorldLine};

use crate::items::hammer_tier;
use crate::logic::{Pos, positions};

pub(crate) fn draw(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Some(player) = host.local_player() else { return };
    if player.entity().is_crouching(host) != Some(false) {
        return;
    }
    let Some(tool) = host.living(player.entity()).and_then(|living| living.equipment(host, EquipmentSlot::MainHand)) else { return };
    let Some((radius, depth)) = hammer_tier(&tool.item().id(host)) else { return };
    let Some((_, hit)) = host.view_hit() else { return };
    let Some(level) = player.level(host) else { return };
    let origin = [hit.block_x, hit.block_y, hit.block_z];
    let point = [hit.x, hit.y, hit.z];
    let Some(state) = level.block_state(host, origin) else { return };
    if host.block_in_tag(state.block(), "minecraft:mineable/pickaxe") != Some(true)
        || player.has_correct_tool_for_drops(host, state) != Some(true)
    {
        return;
    }

    let hit = std::array::from_fn::<_, 3, _>(|axis| point[axis] - f64::from(origin[axis]));
    let Some((axis, sign, _)) = (0..3).flat_map(|axis| {
        [(axis, 1, hit[axis].abs()), (axis, -1, (hit[axis] - 1.0).abs())]
    }).min_by(|a, b| a.2.total_cmp(&b.2)) else { return };
    let mut lines = Vec::new();
    for pos in positions(origin, axis, sign, radius, depth) {
        if let Some(state) = level.block_state(host, pos)
            && host.block_in_tag(state.block(), "minecraft:mineable/pickaxe") == Some(true)
            && host.state_fluid_state(state).is_some_and(|fluid| fluid.is_empty())
            && player.has_correct_tool_for_drops(host, state) == Some(true)
        {
            outline(pos, &mut lines);
        }
    }
    let _ = event.draw.lines(&lines);
}

fn outline(pos: Pos, lines: &mut Vec<WorldLine>) {
    let corners: [[f64; 3]; 8] = std::array::from_fn(|i| {
        std::array::from_fn(|axis| f64::from(pos[axis]) +
            if i & (1 << axis) == 0 { -0.003 } else { 1.003 })
    });
    for axis in 0..3 {
        for start in 0..8 {
            let end = start | (1 << axis);
            if start != end {
                lines.push(WorldLine::new(corners[start], corners[end], 0xC93D3D3D, 1.0, WorldDepth::Tested));
            }
        }
    }
}
