//! Conductive pipes in the world (`PipeTransportPower`, `PipePowerWood`).

use super::pipes::{At, pipe_at};
use super::{burst, mj};
use bc::Direction;
use bc::transport::connect::{Family, Material};
use bc::transport::power::{Action, Around, PowerPipe, Receiver};
use bc::transport::power_wood::WoodPipe;
use mod_api::*;
use rekkit_hooks::model_box::block_box;
use rekkit_hooks::power::MjReceiver;
use rekkit_hooks::{Entity, Game, machine, power};

/// What the clients draw: 7 bits a side, then whether it is overloaded.
const SHOWN: &str = "shown";
const OVERLOAD: i64 = 1 << 42;
/// `tracker.markTimeIfDelay(2 * updateFactor)`.
const SHOW_EVERY: i64 = 20;
/// `World.createExplosion(..., 3.0F)`, after which the pipe is gone.
const BLAST: f32 = 3.0;

struct Beside {
    pipes: [bool; 6],
    machines: [Option<(Capability<dyn MjReceiver>, Receiver)>; 6],
}

impl Around for Beside {
    fn pipe(&self, side: Direction) -> bool {
        self.pipes[side as usize]
    }

    fn receiver(&self, side: Direction) -> Option<Receiver> {
        self.machines[side as usize].as_ref().map(|(_, ask)| *ask)
    }
}

fn look(game: &mut Game, at: &At) -> Beside {
    let mut beside = Beside {
        pipes: [false; 6],
        machines: Default::default(),
    };
    for side in Direction::ALL.into_iter().filter(|&side| at.joins(side)) {
        let to = at.beside(side);
        if pipe_at(game, to).is_some_and(|pipe| pipe.family == Family::Power) {
            beside.pipes[side as usize] = true;
        } else if let Some(machine) = power::receiver(game, at.pos, side) {
            // `TileEngine.powerRequest` is 0: engines feed pipes and ask them for nothing.
            let engine = game.native_block(to).starts_with("buildrust:engine_");
            let max = machine.store(game.host).max_in;
            let ask = if engine { 0 } else { max as i32 };
            beside.machines[side as usize] = Some((machine, Receiver { ask, takes: true }));
        }
    }
    beside
}

/// The power pipe at `pos`, changed by `f` and saved.
fn with<R>(game: &mut Game, pos: [i32; 3], f: impl FnOnce(&mut PowerPipe, i64) -> R) -> Option<R> {
    let pipe = pipe_at(game, pos).filter(|pipe| pipe.family == Family::Power)?;
    let now = game.game_time();
    game.native_with_mod_block_entity(pos, |entity| {
        if pipe.material == Material::Wood {
            let mut wood = machine::load(&entity.nbt).unwrap_or_else(|| WoodPipe::new(now));
            let out = f(&mut wood.pipe, now);
            machine::store(&mut entity.nbt, &wood);
            out
        } else {
            let state = machine::load(&entity.nbt);
            let mut state = state.unwrap_or_else(|| PowerPipe::new(pipe.material, now));
            let out = f(&mut state, now);
            machine::store(&mut entity.nbt, &state);
            out
        }
    })
}

pub fn tick(game: &mut Game, at: &At, entity: &mut Entity) {
    let now = game.game_time();
    let beside = look(game, at);
    let (done, pipe) = if at.pipe.material == Material::Wood {
        let mut wood = machine::load(&entity.nbt).unwrap_or_else(|| WoodPipe::new(now));
        wood.store = mj::load(&entity.nbt);
        let done = wood.tick(now, &beside);
        mj::store(&mut entity.nbt, &wood.store);
        mj::shut(&mut entity.nbt, !wood.takes());
        machine::store(&mut entity.nbt, &wood);
        (done, wood.pipe)
    } else {
        let state = machine::load(&entity.nbt);
        let mut state = state.unwrap_or_else(|| PowerPipe::new(at.pipe.material, now));
        let done = state.tick(now, &beside);
        if state.is_idle() {
            entity.nbt.remove(&"state".into());
        } else {
            machine::store(&mut entity.nbt, &state);
        }
        (done, state)
    };
    show(game, at.pos, entity, &pipe, now);
    for action in done {
        match action {
            Action::ToPipe { side, mj } => {
                let (to, from) = (at.beside(side), side.opposite());
                if with(game, to, |pipe, now| pipe.receive(now, from, mj)) == Some(true) {
                    explode(game, to);
                }
            }
            Action::ToMachine { side, mj } => {
                if let Some((machine, _)) = &beside.machines[side as usize] {
                    machine.receive(game.host, mj.into());
                }
            }
            Action::Request { side, mj } => {
                let (to, from) = (at.beside(side), side.opposite());
                with(game, to, |pipe, now| pipe.request(now, from, mj));
            }
            Action::Explode => explode(game, at.pos),
        }
    }
}

fn explode(game: &mut Game, pos: [i32; 3]) {
    burst(game, pos, BLAST);
    game.set_block(pos, "minecraft:air");
}

fn show(game: &mut Game, pos: [i32; 3], entity: &mut Entity, pipe: &PowerPipe, now: i64) {
    let bars = pipe.display.iter().enumerate();
    let mut shown = bars.fold(0, |all, (i, &bar)| {
        all | i64::from(bar.clamp(0, 100)) << (7 * i)
    });
    if pipe.overload {
        shown |= OVERLOAD;
    }
    let turn = i64::from(pos[0] ^ pos[1] ^ pos[2]);
    let due = (now + turn).rem_euclid(SHOW_EVERY) == 0;
    if due && shown != read(&entity.nbt) {
        entity.nbt.insert(SHOWN.into(), Tag::Long(shown));
        game.sync(pos);
    }
}

fn read(nbt: &Compound) -> i64 {
    match nbt.get(&SHOWN.into()) {
        Some(Tag::Long(shown)) => *shown,
        _ => 0,
    }
}

/// Whether any power shows in it.
pub fn flows(nbt: &Compound) -> bool {
    read(nbt) & !OVERLOAD != 0
}

pub fn sent(nbt: &Compound, sent: &mut Compound) {
    if let Some(shown) = nbt.get(&SHOWN.into()) {
        sent.insert(SHOWN.into(), shown.clone());
    }
}

/// `RenderPipe.renderPower`: a beam to each side, as thick as the power that went there.
pub fn draw(nbt: &Compound, draw: &mut dyn BlockEntityDrawContext) {
    let shown = read(nbt);
    let sprite = if shown & OVERLOAD != 0 {
        "buildrust:block/blocks_006"
    } else {
        "buildrust:block/blocks_004"
    };
    for side in Direction::ALL {
        let bar = shown >> (7 * side as i64) & 0x7F;
        if bar == 0 {
            continue;
        }
        // `initializeDisplayPowerList`: from 0.005 to half a block, in 100 stages.
        let half = 0.0025 + 0.495 / 200.0 * bar.min(99) as f32;
        let out = side.offset();
        let low = out.map(|along| if along < 0 { 0.0 } else { 0.5 - half });
        let high = out.map(|along| if along > 0 { 1.0 } else { 0.5 + half });
        for (corners, uv) in block_box(low, high) {
            draw.quad(sprite, corners, uv, 0x00FF_FFFF);
        }
    }
}
