//! Our redstone ores light up when stepped on or clicked, and give off dust, as the game's do. Being hit, going
//! out again and dropping their experience come with the block they copy.
use std::sync::{Mutex, OnceLock, PoisonError};

use mod_api::{
    BlockAnimateTickEvent, BlockKey, BlockPart, BlockState, BlockStepOnEvent, BlockUpdateFlags, ClientHost, Host,
    HostBlockStates, InteractionResult, LevelRef, ParticleKey, ParticleOptions, RandomSource, Registrar, ServerHost,
    UseItemOnEvent,
};

use crate::pairs::REDSTONE;

struct Ores {
    blocks: Vec<BlockKey>,
    dust: ParticleKey,
}

static ORES: OnceLock<Ores> = OnceLock::new();
/// What was stepped on since the last tick: the level, and where. The step itself may not change blocks.
static STEPS: Mutex<Vec<(String, [i32; 3])>> = Mutex::new(Vec::new());

pub fn register(registrar: &mut dyn Registrar) {
    let blocks: Vec<BlockKey> = REDSTONE.iter().map(|id| registrar.block_key(id)).collect();
    for block in &blocks {
        registrar.block_part(*block, Redstone);
    }
    let dust = registrar.particle_key("minecraft:dust");
    let _ = ORES.set(Ores { blocks, dust });
}

fn is_ours(state: BlockState) -> bool {
    ORES.get().is_some_and(|ores| ores.blocks.contains(&state.block()))
}

fn is_lit(host: &dyn Host, state: BlockState) -> bool {
    state.property(&host.block_states(), "lit").is_ok_and(|lit| lit == Some("true"))
}

fn light(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(state) = level.block_state(&*host, pos).filter(|state| is_ours(*state)) else {
        return;
    };
    if is_lit(&*host, state) {
        return;
    }
    let lit = state.with(&host.block_states(), "lit", "true");
    if let Ok(lit) = lit {
        let _ = level.set_block(host, pos, lit.into(), BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
}

struct Redstone;

#[mod_api::horizon_mod]
impl BlockPart for Redstone {
    /// Lights the ore, and lets the held item do what it does: a block is placed on it.
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let level = host.player(event.click.player)?.level(&*host)?;
        light(host, level, event.click.pos);
        Some(InteractionResult::Pass)
    }
}

pub fn stepped_on(event: &BlockStepOnEvent<'_>) {
    if is_ours(event.state) {
        let mut steps = STEPS.lock().unwrap_or_else(PoisonError::into_inner);
        steps.push((event.dimension.to_owned(), event.position));
    }
}

/// Lights what was stepped on in the last tick.
pub fn tick(host: &mut dyn ServerHost) {
    let steps = std::mem::take(&mut *STEPS.lock().unwrap_or_else(PoisonError::into_inner));
    for (dimension, pos) in steps {
        if let Some(level) = host.level(&dimension) {
            light(host, level, pos);
        }
    }
}

/// Dust on the open sides of a lit ore.
pub fn sparkle(host: &mut dyn ClientHost, event: &mut BlockAnimateTickEvent<'_>) {
    if !is_ours(event.state) || !is_lit(&*host, event.state) {
        return;
    }
    let (Some(ores), Some(level)) = (ORES.get(), host.client_session().client_level()) else {
        return;
    };
    let dust = ParticleOptions::dust(ores.dust, [1.0, 0.0, 0.0], 1.0);
    for axis in 0..3 {
        for step in [-1, 1] {
            let mut beside = event.pos;
            beside[axis] += step;
            let open = level.block_state(&*host, beside).and_then(|state| host.block_states().is_solid_render(state));
            if open != Some(false) {
                continue;
            }
            let mut at = event.pos.map(|edge| f64::from(edge) + f64::from(event.random.next_float()));
            at[axis] = f64::from(event.pos[axis]) + 0.5 + 0.5625 * f64::from(step);
            host.add_particle(&dust, at, [0.0; 3]);
        }
    }
}
