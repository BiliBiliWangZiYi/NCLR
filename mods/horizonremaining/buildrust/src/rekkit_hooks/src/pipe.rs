//! Drawing what travels through a pipe of the BuildCraft kind (`rekkit_core::pipe`), for every mod
//! that has such pipes.

use crate::model_box::block_box;
use crate::page::fluid_sprite;
use crate::{bridge, game};
use mod_api::{BlockEntityDrawContext, ClientHost, Identifier, ItemDisplayContext};
use rekkit_core::pipe::items::Travelling;
use rekkit_core::pipe::liquid::CAPACITY_MB;
use rekkit_core::side::Direction;

/// `RenderPipe.renderSolids`: the items, moved on by `after` ticks since the picture was taken.
pub fn draw_items(
    host: &dyn ClientHost,
    items: &[Travelling],
    after: f32,
    draw: &mut dyn BlockEntityDrawContext,
) {
    for item in items {
        let mut along = item.progress + item.speed * after;
        if along > 0.5 && item.to.is_none() {
            along = 0.5;
        }
        if along > 1.0 {
            continue;
        }
        let toward = if along < 0.5 {
            Some(item.from)
        } else {
            item.to
        };
        let out = (along - 0.5).abs();
        let place = toward.map_or([0; 3], Direction::offset);
        let stack = bridge::engine_stack(&item.stack);
        let key = Identifier::parse(&stack.item).ok();
        let key = key.and_then(|id| host.item_key(&id));
        let Some(shown) = key.and_then(|key| game::build(key, &stack)) else {
            continue;
        };
        draw.push();
        // On the floor of the pipe; the ground pose lifts an item by two texels.
        draw.translate([0, 1, 2].map(|i| {
            let middle = if i == 1 { 0.4 - 2.5 / 16.0 } else { 0.5 };
            middle + place[i] as f32 * out
        }));
        draw.item(&shown, ItemDisplayContext::Ground, None, 0);
        draw.pop();
    }
}

/// `computeLiquidUpdate`: the shown amounts (six sides, then the centre) creep to the real ones, a
/// fifth of the way each time.
pub fn creep(shown: [u32; 7], real: [u32; 7]) -> [u32; 7] {
    let mut next = [0; 7];
    for i in 0..7 {
        let crept = (shown[i] * 4 + real[i]) / 5;
        next[i] = match (real[i], shown[i], crept) {
            (0, ..) => 0,
            (_, 0, _) | (.., 0) => real[i],
            _ => crept.min(CAPACITY_MB),
        };
    }
    next
}

/// `RenderPipe.renderLiquids`: `shown` is the six sides in `Direction` order, then the centre.
pub fn draw_liquid(fluid: &str, shown: [u32; 7], draw: &mut dyn BlockEntityDrawContext) {
    let (sprite, tint) = fluid_sprite(fluid);
    // `getDisplayLiquidLists`: forty stages, the last one never reached.
    let part = |mb: u32| (mb * 39 / CAPACITY_MB) as f32 / 40.0;
    let level = |low: [f32; 3], high: [f32; 3], part: f32| {
        let top = low[1] + 0.48 * part;
        (low, [high[0], top, high[2]])
    };
    let column = |low: f32, high: f32, half: f32| {
        let (a, b) = (0.5 - half, 0.5 + half);
        ([a, low, a], [b, high, b])
    };
    let mut boxes = Vec::new();
    let (mut above, mut around) = (false, false);
    for side in Direction::ALL {
        let mb = shown[side as usize];
        if mb == 0 {
            continue;
        }
        let part = part(mb);
        boxes.push(match side {
            Direction::Up => {
                above = true;
                column(0.74, 1.0, 0.24 * part)
            }
            Direction::Down => column(0.0, 0.26, 0.24 * part),
            _ => {
                around = true;
                let out = side.offset();
                let low = out.map(|along| [0.0, 0.26, 0.74][(along + 1) as usize]);
                let high = out.map(|along| [0.26, 0.74, 1.0][(along + 1) as usize]);
                level(low, high, part)
            }
        });
    }
    if shown[6] > 0 {
        let part = part(shown[6]);
        if above {
            boxes.push(column(0.26, 0.74, 0.23 * part));
        }
        if !above || around {
            boxes.push(level([0.26; 3], [0.74; 3], part));
        }
    }
    for (low, high) in boxes {
        for (corners, uv) in block_box(low, high) {
            draw.quad(&sprite, corners, uv, tint.unwrap_or(0x00FF_FFFF));
        }
    }
}
