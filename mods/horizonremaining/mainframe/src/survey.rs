//! Looking at the land for the maps.

use std::collections::HashMap;

use mod_api::{Heightmap, HostBlockStates, ServerHost};

use crate::ground::{self, Chunk, Land};

/// A chunk's columns from above. None if it isn't loaded.
pub fn sample(host: &dyn ServerHost, chunk: Chunk, colours: &mut HashMap<mod_api::BlockState, u8>) -> Option<Land> {
    const WATER: u8 = 12;
    let level = host.level(chunk.dimension)?;
    let whole = level.chunk_ref(host, [chunk.x, chunk.z]).filter(|c| c.loaded(host))?;
    let tops = whole.heightmap(host, Heightmap::WorldSurface).filter(|t| t.len() == 256)?;
    let states = host.block_states();
    let mut colour = |x: usize, y: i32, z: usize| {
        let state = level.block_state(host, [chunk.x * 16 + x as i32, y, chunk.z * 16 + z as i32])?;
        Some(*colours.entry(state).or_insert_with(|| states.map_color(state).unwrap_or(0) & 63))
    };
    let mut land = Land { colours: vec![0; 256], heights: vec![0; 256] };
    for (i, top) in tops.iter().enumerate() {
        let (x, z) = (i % 16, i / 16);
        let mut y = chunk.under.map_or(i32::from(*top) - 1, |y| (y + 2).min(i32::from(*top) - 1));
        if chunk.under.is_some() && colour(x, y, z).unwrap_or(0) != 0 {
            (land.colours[i], land.heights[i]) = (ground::WALL, y as i16);
            continue;
        }
        // Down through what a map doesn't show, such as glass and torches.
        for _ in 0..48 {
            let Some(c) = colour(x, y, z) else { break };
            if c != 0 {
                let mut deep = 0;
                if c == WATER {
                    while deep < 12 && colour(x, y - deep - 1, z) == Some(WATER) {
                        deep += 1;
                    }
                }
                land.colours[i] = c | (match deep { 0..=1 => 0, 2..=4 => 1, 5..=9 => 2, _ => 3 }) << 6;
                land.heights[i] = y as i16;
                break;
            }
            y -= 1;
        }
    }
    Some(land)
}
