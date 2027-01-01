//! Travel through dawn gates, between the End and the Dawn.
use crate::items::add_block;
use crate::util::*;
use mod_api::{BlockState, BlockUpdateFlags, Host, LevelRef, PlayerRef, ServerHost, SoundSource};
use std::collections::HashMap;
use std::sync::Mutex;

const END: &str = "minecraft:the_end";
const DAWN: &str = "papillon_end:dawn";
const WAIT: i32 = 50;
const SEARCH: i32 = 8;

/// Ticks each player has stood in a gate; `ARRIVED` after a journey, until they step out.
static STANDING: Mutex<Option<HashMap<u128, i32>>> = Mutex::new(None);
const ARRIVED: i32 = i32::MIN;

/// Who is on the way through a gate, and the block they left from: a level can only be searched
/// and built in once somebody is there.
static ARRIVING: Mutex<Option<HashMap<u128, [i32; 3]>>> = Mutex::new(None);

pub fn forget_player(player: u128) {
    if let Some(standing) = lock(&STANDING).as_mut() {
        standing.remove(&player);
    }
}

pub fn tick(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(level) = player.level(host) else { return };
    let target = match level.dimension_id() {
        END => DAWN,
        DAWN => END,
        _ => return,
    };
    let Some(at) = player.entity().position(host) else { return };
    let feet = block_of(at);
    let uuid = player.uuid();
    let arriving = lock(&ARRIVING).as_mut().and_then(|a| a.remove(&uuid));
    if let Some(from) = arriving {
        arrive(host, player, level, from);
        return;
    }
    if !is_gate(host, level, feet) && !is_gate(host, level, add_block(feet, [0, 1, 0])) {
        forget_player(uuid);
        return;
    }
    let ready = {
        let mut standing = lock(&STANDING);
        let ticks = standing.get_or_insert_default().entry(uuid).or_insert(0);
        if *ticks == ARRIVED {
            return;
        }
        *ticks += 1;
        *ticks
    };
    if ready < if player.is_creative(host) == Some(true) { 1 } else { WAIT } {
        return;
    }
    lock(&STANDING).get_or_insert_default().insert(uuid, ARRIVED);
    let above = [at[0], at[1].max(100.0), at[2]];
    if player.entity().teleport_to_level(host, target, above, Some([90.0, 0.0])) {
        lock(&ARRIVING).get_or_insert_default().insert(uuid, feet);
    }
}

/// Puts who just came through a gate beside the one on this side, new if there is none.
fn arrive(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, from: [i32; 3]) {
    // Every chunk the gate or its search can touch.
    for cx in (from[0] - SEARCH) >> 4..=(from[0] + SEARCH) >> 4 {
        for cz in (from[2] - SEARCH) >> 4..=(from[2] + SEARCH) >> 4 {
            level.load_chunk(host, [cx, cz]);
        }
    }
    let Some(gate) =
        find_gate(host, level, from[0], from[2]).or_else(|| build_gate(host, level, from[0], from[2], level.dimension_id() == DAWN))
    else {
        return;
    };
    let spot = centre(standing_spot(host, level, gate));
    if player.entity().teleport_to(host, spot, Some([90.0, 0.0])) {
        player.entity().reset_fall_distance(host);
        player.play_sound(host, "minecraft:block.portal.travel", SoundSource::Ambient, 0.25, 1.0);
    }
}

fn is_gate(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_some_and(|b| Some(b) == host.block_key("papillon_end:dawn_portal"))
}
fn is_air(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).is_none_or(|b| Some(b) == host.block_key("minecraft:air"))
}

/// The first block above the ground at x/z, or none over the void.
fn surface(host: &dyn Host, level: LevelRef, x: i32, z: i32) -> Option<i32> {
    let (bottom, height) = level.height(host)?;
    let top = bottom + level.logical_height(host).unwrap_or(height).min(height);
    (bottom..top).rev().find(|&y| !is_air(host, level, [x, y, z])).map(|y| y + 1)
}

/// The columns within `SEARCH` blocks, nearest first.
fn columns() -> impl Iterator<Item = [i32; 2]> {
    (0..=SEARCH)
        .flat_map(|r| (-r..=r).flat_map(move |dx| (-r..=r).map(move |dz| [dx, dz])).filter(move |[dx, dz]| dx.abs().max(dz.abs()) == r))
}
/// The lowest block of a gate near x/z, looked for around the ground.
fn find_gate(host: &dyn Host, level: LevelRef, x: i32, z: i32) -> Option<[i32; 3]> {
    let (bottom, height) = level.height(host)?;
    let ground = surface(host, level, x, z).unwrap_or(64);
    let (low, high) = ((ground - 40).max(bottom), (ground + 8).min(bottom + height - 1));
    columns().find_map(|[dx, dz]| (low..=high).map(|y| [x + dx, y, z + dz]).find(|&p| is_gate(host, level, p)))
}

fn standing_spot(host: &dyn Host, level: LevelRef, gate: [i32; 3]) -> [i32; 3] {
    let clear = |p| open(host, level, p) && !is_gate(host, level, p);
    [[2, 0, 0], [-2, 0, 0], [0, 0, 2], [0, 0, -2]]
        .map(|side| add_block(gate, side))
        .into_iter()
        .find(|&p| clear(p) && clear(add_block(p, [0, 1, 0])) && !open(host, level, add_block(p, [0, -1, 0])))
        .unwrap_or(add_block(gate, [0, 4, 0]))
}

/// The blocks of a new gate whose lowest portal block is the origin, in the order they are set:
/// a round floor, the air above it, a cone below when it floats, and the arch.
fn gate_blocks(floating: bool) -> Vec<([i32; 3], Piece)> {
    let mut blocks = vec![];
    for dx in -3..=3 {
        for dz in -3..=3 {
            let d = f64::from(dx * dx + dz * dz).sqrt();
            if d > 3.5 {
                continue;
            }
            blocks.push(([dx, -1, dz], if d > 2.5 { Piece::Trim } else { Piece::Floor }));
            blocks.extend((0..=5).map(|h| ([dx, h, dz], Piece::Air)));
            if floating {
                blocks.extend((2..=6).filter(|&k| d <= 3.5 - f64::from(k - 1) * 0.7).map(|k| ([dx, -k, dz], Piece::Rock)));
            }
        }
    }
    blocks.extend((0..=2).flat_map(|h| [-1, 1].map(|z| ([0, h, z], Piece::Frame))));
    blocks.push(([0, 2, 0], Piece::Frame));
    blocks.extend([-1, 1].map(|z| ([0, 3, z], Piece::Light)));
    blocks.extend([0, 1].map(|h| ([0, h, 0], Piece::Portal)));
    blocks
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Piece {
    Air,
    Portal,
    Floor,
    Trim,
    Rock,
    Frame,
    Light,
}
const DAWN_GATE: [&str; 7] = ["minecraft:air", "dawn_portal", "dawnstone_bricks", "opal_planks", "dawnstone", "sunstone", "solarite_block"];
const END_GATE: [&str; 7] = [
    "minecraft:air",
    "dawn_portal",
    "builder_bricks",
    "polished_veiled_obsidian",
    "minecraft:end_stone",
    "chiseled_builder_bricks",
    "aurorite_lamp",
];

fn build_gate(host: &mut dyn ServerHost, level: LevelRef, x: i32, z: i32, dawn: bool) -> Option<[i32; 3]> {
    let ground = surface(host, level, x, z);
    let wet = ground.is_some_and(|y| level.fluid_height(host, [x, y - 1, z]).is_some_and(|h| h > 0.0));
    let floating = ground.is_none() || wet;
    let least = if dawn { level.sea_level(host).unwrap_or(62) + 2 } else { 64 };
    let y = if floating { ground.map_or(least, |y| (y + 1).max(least)) } else { ground? };
    let states: Vec<BlockState> = (if dawn { DAWN_GATE } else { END_GATE })
        .iter()
        .map(|name| host.block_key(&id(name)).and_then(|key| host.block_state_default(key)))
        .collect::<Option<_>>()?;
    for (offset, piece) in gate_blocks(floating) {
        let _ = level.set_block(host, add_block([x, y, z], offset), states[piece as usize], BlockUpdateFlags::CLIENTS);
    }
    Some([x, y, z])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_gate_ends_with_an_open_doorway_in_a_closed_arch() {
        let blocks: HashMap<_, _> = gate_blocks(false).into_iter().collect();
        for (at, piece) in [([0, 0, 0], Piece::Portal), ([0, 1, 0], Piece::Portal), ([0, 2, 0], Piece::Frame), ([0, 3, 1], Piece::Light)] {
            assert_eq!(blocks[&at], piece, "{at:?}");
        }
        // Where the traveller lands: a floor under two free blocks.
        assert_eq!((blocks[&[2, -1, 0]], blocks[&[2, 0, 0]], blocks[&[2, 1, 0]]), (Piece::Floor, Piece::Air, Piece::Air));
        assert!(blocks.keys().all(|p| p[1] >= -1), "a gate on the ground digs nothing below its floor");
    }

    #[test]
    fn the_nearest_gate_is_found_first() {
        let all: Vec<_> = columns().collect();
        assert_eq!((all[0], all.len()), ([0, 0], 17 * 17));
        assert!(all.windows(2).all(|w| w[0][0].abs().max(w[0][1].abs()) <= w[1][0].abs().max(w[1][1].abs())));
    }
}
