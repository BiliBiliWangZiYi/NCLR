//! What a machine leaves to clean up when it is gone. No hook that hears of a removal may change
//! the world, so each machine says every tick that it is there, and the level's tick looks for the
//! ones that are not any more.

use super::{mining_well, quarry};
use bc::factory::quarry_area::Area;
use mod_api::{DimensionKey, LevelRef, ServerHost};
use rekkit_hooks::Game;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

#[derive(Clone, Copy, Debug)]
pub enum Left {
    /// The quarry's frame, and the chunks it holds.
    Quarry(Area),
    /// The mining well's column of pipes.
    Pipes,
}

type Machines = HashMap<(DimensionKey, [i32; 3]), (&'static str, Left)>;

static HERE: LazyLock<Mutex<Machines>> = LazyLock::new(Mutex::default);

/// The machine `block` stands at `pos`.
pub fn here(level: LevelRef, pos: [i32; 3], block: &'static str, left: Left) {
    if let Ok(mut here) = HERE.lock() {
        here.insert((level.dimension(), pos), (block, left));
    }
}

pub fn stopped() {
    if let Ok(mut here) = HERE.lock() {
        here.clear();
    }
}

pub fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let mut game = Game::at(host, level);
    let mut gone = Vec::new();
    if let Ok(mut here) = HERE.lock() {
        here.retain(|&(dimension, pos), &mut (block, left)| {
            let stands = dimension != level.dimension()
                || !game.is_loaded(pos)
                || game.native_block(pos) == block;
            if !stands {
                gone.push((pos, left));
            }
            stands
        });
    }
    for (pos, left) in gone {
        match left {
            Left::Quarry(area) => quarry::gone(&mut game, pos, area),
            Left::Pipes => mining_well::gone(&mut game, pos),
        }
    }
}
