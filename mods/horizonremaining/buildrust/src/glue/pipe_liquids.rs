//! Waterproof pipes in the world (`PipeTransportLiquids`, `PipeLiquidsWood`).

use super::mj;
use super::pipes::{At, pipe_at};
use bc::transport::connect::{Family, Material};
use bc::transport::liquid::{Action, Around, CAPACITY_MB, LiquidPipe, Setup};
use bc::transport::liquid_kinds;
use bc::{Direction, FluidStack, power};
use mod_api::*;
use rekkit_hooks::model_box::block_box;
use rekkit_hooks::page::fluid_sprite;
use rekkit_hooks::{Entity, Game, game, machine};
use std::cell::RefCell;

/// `renderCache`: the fluid and the mB the clients draw in each section, sides first.
const SHOWN: &str = "liquid";
/// `tracker.markTimeIfDelay(updateFactor)`.
const SHOW_EVERY: i64 = 10;

type Shown = (String, [u32; 7]);

/// The fluid in it.
pub fn held(nbt: &Compound) -> Option<String> {
    read(nbt).map(|(fluid, _)| fluid)
}

pub fn busy(nbt: &Compound) -> bool {
    nbt.contains_key(&SHOWN.into())
}

struct Beside<'a, 'g> {
    game: RefCell<&'a mut Game<'g>>,
    at: &'a At,
}

impl Around for Beside<'_, '_> {
    fn joined(&self, side: Direction) -> bool {
        self.at.joins(side)
    }

    /// Every pipe's `inputOpen` is true.
    fn open(&self, side: Direction) -> bool {
        self.at.joins(side)
    }

    fn room(&self, side: Direction, fluid: &str, amount: u32) -> u32 {
        let mut game = self.game.borrow_mut();
        fill(&mut game, self.at, side, fluid, amount, false)
    }

    fn stock(&self, side: Direction, max: u32) -> Option<FluidStack> {
        let mut game = self.game.borrow_mut();
        let from = self.at.beside(side);
        let (fluid, mb) = game.drain_fluid(from, game::face(side.opposite()), max, false)?;
        Some(FluidStack::new(fluid, mb))
    }
}

/// What the neighbour on `side` takes, or would take.
fn fill(game: &mut Game, at: &At, side: Direction, fluid: &str, mb: u32, commit: bool) -> u32 {
    let (to, from) = (at.beside(side), side.opposite());
    match pipe_at(game, to) {
        Some(pipe) if pipe.family == Family::Liquids => pour(game, to, from, fluid, mb, commit),
        Some(_) => 0,
        None => game.fill_fluid(to, game::face(from), fluid, mb, commit),
    }
}

/// Into the pipe at `pos` through its face `from`; what it takes, or would take.
fn pour(
    game: &mut Game,
    pos: [i32; 3],
    from: Direction,
    fluid: &str,
    mb: u32,
    commit: bool,
) -> u32 {
    let Some(at) = At::read(game, pos) else {
        return 0;
    };
    let setup = setup(&at);
    let taken = game.native_with_mod_block_entity(pos, |entity| {
        let state = machine::load(&entity.nbt);
        let mut state = state.unwrap_or_else(|| LiquidPipe::new(setup.material));
        if !commit {
            return state.room(setup, from, fluid, mb);
        }
        let taken = state.fill(setup, from, fluid, mb);
        machine::store(&mut entity.nbt, &state);
        taken
    });
    taken.unwrap_or(0)
}

/// What a machine pushes into the pipe at `pos` through its face `from`: what it took.
/// Sandstone takes from pipes only.
pub fn push(game: &mut Game, pos: [i32; 3], from: Direction, fluid: &str, mb: u32) -> u32 {
    match pipe_at(game, pos) {
        Some(pipe) if pipe.family == Family::Liquids && pipe.material != Material::Sandstone => {
            pour(game, pos, from, fluid, mb, true)
        }
        _ => 0,
    }
}

fn setup(at: &At) -> Setup {
    Setup {
        material: at.pipe.material,
        facing: at.facing,
    }
}

/// The game time of the pipe's last `doWork` (`SafeTimeTracker`), as a long.
const PULLED: &str = "pulled";

pub fn tick(game: &mut Game, at: &At, entity: &mut Entity) {
    let now = game.game_time();
    let setup = setup(at);
    let state = machine::load(&entity.nbt);
    let mut state = state.unwrap_or_else(|| LiquidPipe::new(setup.material));
    if let Some(config) =
        power::config(at.pipe.id()).filter(|_| liquid_kinds::pulls(setup.material))
    {
        let mut power = mj::load(&entity.nbt);
        // `doWork` runs once per latency, and only when the MJ is there (`PowerProvider.update`).
        let mut last = match entity.nbt.get(&PULLED.into()) {
            Some(Tag::Long(last)) => *last,
            _ => 0,
        };
        let latency = power::latency(at.pipe.id());
        if power.works(&config) && power::due(&mut last, now, latency) {
            state.charge(setup, &mut power, at.facing.is_some());
        }
        entity.nbt.insert(PULLED.into(), Tag::Long(last));
        power.fade(&config, now);
        mj::store(&mut entity.nbt, &power);
    }
    let around = Beside {
        game: RefCell::new(&mut *game),
        at,
    };
    for action in state.tick(now, setup, &around) {
        match action {
            Action::Push { side, fluid, mb } => {
                fill(game, at, side, &fluid, mb, true);
            }
            Action::Drain { side, mb } => {
                game.drain_fluid(at.beside(side), game::face(side.opposite()), mb, true);
            }
        }
    }
    let turn = i64::from(at.pos[0] ^ at.pos[1] ^ at.pos[2]);
    if (now + turn).rem_euclid(SHOW_EVERY) == 0 {
        show(game, at.pos, entity, &state);
    }
    if state.is_idle() {
        entity.nbt.remove(&"state".into());
    } else {
        machine::store(&mut entity.nbt, &state);
    }
}

/// `computeLiquidUpdate`: the shown amounts creep to the real ones, a fifth of the way each time.
fn show(game: &mut Game, pos: [i32; 3], entity: &mut Entity, state: &LiquidPipe) {
    let before = read(&entity.nbt);
    let old = before.as_ref().map_or([0; 7], |(_, mb)| *mb);
    let sections = || state.sides.iter().chain([&state.centre]);
    let mut shown = [0; 7];
    for (i, section) in sections().enumerate() {
        let mb = section.tank.amount_mb();
        let crept = (old[i] * 4 + mb) / 5;
        shown[i] = match (mb, old[i], crept) {
            (0, ..) => 0,
            (_, 0, _) | (.., 0) => mb,
            _ => crept.min(CAPACITY_MB),
        };
    }
    let fluid = sections().find_map(|section| section.tank.fluid_id());
    let after = fluid.map(|fluid| (fluid.to_string(), shown));
    if after == before {
        return;
    }
    match after.and_then(|after| ::serde_json::to_string(&after).ok()) {
        Some(text) => {
            entity
                .nbt
                .insert(SHOWN.into(), Tag::String(text.as_str().into()));
        }
        None => {
            entity.nbt.remove(&SHOWN.into());
        }
    }
    game.sync(pos);
}

fn read(nbt: &Compound) -> Option<Shown> {
    match nbt.get(&SHOWN.into()) {
        Some(Tag::String(text)) => ::serde_json::from_str(&text.to_string_lossy()).ok(),
        _ => None,
    }
}

pub fn sent(nbt: &Compound, sent: &mut Compound) {
    if let Some(shown) = nbt.get(&SHOWN.into()) {
        sent.insert(SHOWN.into(), shown.clone());
    }
}

/// `RenderPipe.renderLiquids`.
pub fn draw(nbt: &Compound, draw: &mut dyn BlockEntityDrawContext) {
    let Some((fluid, shown)) = read(nbt) else {
        return;
    };
    let (sprite, tint) = fluid_sprite(&fluid);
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
