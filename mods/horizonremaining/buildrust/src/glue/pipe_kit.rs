//! What players fix onto pipes: wires, a gate and facades (`Pipe#updateSignalState`,
//! `Pipe#resolveActions`, `BlockGenericPipe#a`, `ItemFacade`).

use super::kept::Kept;
use super::pipes::{At, next, pipe_at};
use super::{fluids, mj, pipe_items, pipe_liquids, pipe_power, tables};
use bc::builders::filler;
use bc::factory::mining_well::MiningWell;
use bc::factory::quarry::{Quarry, Stage};
use bc::oil::refinery::Refinery;
use bc::silicon::assembly::Assembly;
use bc::transport::connect::{Family, Material, Pipe};
use bc::transport::facade::{self, Facades};
use bc::transport::gate::{
    Action, Around, Beside, Contents, Control, Fill, Gate, GateKind, Heat, ROWS, Trigger,
};
use bc::transport::wire::{Nearby, WireColor, Wires, wire_joins};
use bc::{Direction, power};
use mod_api::*;
use rekkit_hooks::{Entity, Game, Stack, game, machine};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const KIT: &str = "kit";
/// On pipes with a wire or a gate, which have something to do every tick.
const LIVE: &str = "kit_live";
/// What a gate tells the filler beside it, a [`Control`] by number.
pub const MODE: &str = "gate_mode";
/// `actionTracker.markTimeIfDelay(worldObj, 10)`.
const RESOLVE_EVERY: i64 = 10;
pub const FACADE: &str = "buildrust:pipe_facade";

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kit {
    pub gate: Option<Gate>,
    /// By colour: whether the wire is there, carries a signal, and is fed by the gate.
    wires: [bool; 4],
    lit: [bool; 4],
    fed: [bool; 4],
    /// The sides each wire goes on to, and those the pipe is joined on: a bit a side.
    links: [u8; 4],
    joined: u8,
    pub facades: Facades,
    /// `broadcastRedstone`.
    redstone: bool,
    /// The rows whose trigger is on, a bit a row.
    pub rows: u8,
}

/// The kit and its wires' strengths, which the original does not save either.
static KITS: Kept<(Kit, Wires)> = Kept::new();

/// The pipes that give a redstone signal, by dimension and place, and the sides they are joined on.
/// shortcut: all dimensions of mods count as one, name them if pipes there light each other up.
static POWERED: LazyLock<Mutex<Powered>> = LazyLock::new(Mutex::default);
type Powered = HashMap<(u8, [i32; 3]), u8>;

const fn wire_item(color: WireColor) -> &'static str {
    match color {
        WireColor::Red => "buildrust:pipe_wire_red",
        WireColor::Blue => "buildrust:pipe_wire_blue",
        WireColor::Green => "buildrust:pipe_wire_green",
        WireColor::Yellow => "buildrust:pipe_wire_yellow",
    }
}

pub fn register(r: &mut dyn Registrar) {
    let gates = (0..7).filter_map(GateKind::from_meta);
    let gates = gates.flat_map(|kind| [kind.item_id(false), kind.item_id(true)]);
    let wires = WireColor::ALL.map(wire_item);
    for id in gates.chain(wires) {
        game::remember(id, r.item_key(id));
    }
    let facade = r.item_key(FACADE);
    game::remember(FACADE, facade);
    r.item_part(facade, FacadeItem);
}

pub fn load(nbt: &Compound) -> Option<Kit> {
    match nbt.get(&KIT.into()) {
        Some(Tag::String(text)) => ::serde_json::from_str(&text.to_string_lossy()).ok(),
        _ => None,
    }
}

fn store(nbt: &mut Compound, kit: &Kit) {
    let live = kit.gate.is_some() || kit.wires.contains(&true);
    if live {
        nbt.insert(LIVE.into(), Tag::Byte(1));
    } else {
        nbt.remove(&LIVE.into());
    }
    if !live && kit.facades == Facades::default() {
        nbt.remove(&KIT.into());
    } else if let Ok(text) = ::serde_json::to_string(kit) {
        nbt.insert(KIT.into(), Tag::String(text.as_str().into()));
    }
}

pub fn live(nbt: &Compound) -> bool {
    nbt.contains_key(&LIVE.into())
}

pub fn sent(nbt: &Compound, sent: &mut Compound) {
    if let Some(kit) = nbt.get(&KIT.into()) {
        sent.insert(KIT.into(), kit.clone());
    }
}

/// Changes the kit of the pipe at `pos`; `f` answers whether it did.
pub fn change(game: &mut Game, pos: [i32; 3], f: impl FnOnce(&mut Kit) -> bool) -> bool {
    let changed = game.native_with_mod_block_entity(pos, |entity| {
        let mut kit = load(&entity.nbt).unwrap_or_default();
        let changed = f(&mut kit);
        if changed {
            store(&mut entity.nbt, &kit);
        }
        changed
    });
    if changed != Some(true) {
        return false;
    }
    KITS.forget(game.level, pos);
    if let Some(at) = At::read(game, pos) {
        shape(game, &at);
    }
    game.sync(pos);
    true
}

/// `addCollidingBlockToList`: facades are solid too. Without one the pipe has its block's own shape.
pub fn shape(game: &mut Game, at: &At) {
    let _ = (game, at);
    // Custom collision shapes are not exposed by this WASM ABI version.
}

/// From the middle of a pipe to `side`.
fn arm(side: Direction) -> [f64; 6] {
    let to = side.offset();
    std::array::from_fn(|i| match (i / 3, to[i % 3]) {
        (0, 1) | (1, 0) => 0.75,
        (0, -1) => 0.0,
        (1, 1) => 1.0,
        _ => 0.25,
    })
}

fn read(game: &Game, pos: [i32; 3]) -> Option<Kit> {
    let entity = game.host.block_entity(game.level, pos)?;
    load(&entity.data(&*game.host)?)
}

pub fn has_gate(game: &Game, pos: [i32; 3]) -> bool {
    read(game, pos).is_some_and(|kit| kit.gate.is_some())
}

/// Puts the wire or gate `item` on the pipe; None if it is neither or there is one already.
pub fn attach(game: &mut Game, pos: [i32; 3], item: &str) -> Option<()> {
    let wire = WireColor::ALL
        .into_iter()
        .find(|&color| wire_item(color) == item);
    let gate = GateKind::from_item(item);
    let done = change(game, pos, |kit| {
        if let Some(color) = wire {
            !std::mem::replace(&mut kit.wires[color.index()], true)
        } else if let (Some((kind, autarchic)), None) = (gate, &kit.gate) {
            kit.gate = Some(Gate::new(kind, autarchic));
            true
        } else {
            false
        }
    });
    done.then(|| {
        game.consume_held();
    })
}

/// `BptBlockPipe`: the wires and gate of a pipe as a blueprint keeps them, and the items they take.
pub fn plan(nbt: &Compound) -> Option<(String, Vec<String>)> {
    let kit = load(nbt)?;
    let wires = WireColor::ALL.into_iter();
    let wires = wires.filter(|color| kit.wires[color.index()]);
    let mut needs: Vec<_> = wires.map(|color| wire_item(color).to_string()).collect();
    if let Some(gate) = &kit.gate {
        needs.push(gate.kind.item_id(gate.pulser.is_some()).to_string());
    }
    let own = Kit {
        gate: kit.gate,
        wires: kit.wires,
        ..Kit::default()
    };
    Some((::serde_json::to_string(&own).ok()?, needs))
}

/// Puts a blueprint's wires and gate on a pipe just built.
pub fn equip(game: &mut Game, pos: [i32; 3], plan: &str) {
    if let Ok(own) = ::serde_json::from_str(plan) {
        change(game, pos, |kit| {
            *kit = own;
            true
        });
    }
}

/// `stripEquipment`: takes off the last wire, or the gate once there is none.
pub fn strip(game: &mut Game, pos: [i32; 3]) -> bool {
    let mut off = None;
    let mut dark = false;
    let done = change(game, pos, |kit| {
        let mut colors = WireColor::ALL.into_iter().rev();
        if let Some(color) = colors.find(|color| kit.wires[color.index()]) {
            kit.wires[color.index()] = false;
            kit.lit[color.index()] = false;
            off = Some(wire_item(color));
        } else if let Some(gate) = kit.gate.take() {
            off = Some(gate.kind.item_id(gate.pulser.is_some()));
            dark = std::mem::take(&mut kit.redstone);
            kit.fed = [false; 4];
        }
        off.is_some()
    });
    if let Some(item) = off {
        game.pop_resource(pos, one(item));
    }
    if dark {
        signal(game, pos, None);
    }
    done
}

fn one(item: &str) -> Stack {
    Stack {
        item: item.to_string(),
        count: 1,
        damage: 0,
        extra: None,
    }
}

/// `onBlockRemoval`.
pub fn drops(nbt: &Compound) -> Vec<ItemStack> {
    let Some(kit) = load(nbt) else {
        return Vec::new();
    };
    let wires = WireColor::ALL.into_iter();
    let wires = wires.filter(|color| kit.wires[color.index()]);
    let mut all: Vec<_> = wires.map(|color| one(wire_item(color))).collect();
    if let Some(gate) = &kit.gate {
        all.push(one(gate.kind.item_id(gate.pulser.is_some())));
    }
    let facades = kit.facades.drops();
    all.extend(facades.iter().map(|block| tables::facade(block, 1)));
    let build = |stack: &Stack| game::build(game::known_key(&stack.item)?, stack);
    all.iter().filter_map(build).collect()
}

/// The pipe at `pos` is gone from every dimension's list; one that is still there puts itself back.
pub fn forget(pos: [i32; 3]) {
    if let Ok(mut powered) = POWERED.lock() {
        powered.retain(|(_, at), _| *at != pos);
    }
}

/// Notes the redstone signal of the pipe at `pos` (its joined sides, or None) and tells around.
fn key(game: &mut Game, pos: [i32; 3]) -> (u8, [i32; 3]) {
    let dimension = match game.level.dimension().id(&*game.host).as_deref() {
        Some("minecraft:overworld") => 0,
        Some("minecraft:the_nether") => 1,
        Some("minecraft:the_end") => 2,
        _ => 3,
    };
    (dimension, pos)
}

/// Java's `resolveActions` clears `broadcastRedstone` before its triggers read the world, so the pipe's own
/// output does not come back to them through a block beside it. `reveal` puts the output back, telling no one.
fn hide(game: &mut Game, pos: [i32; 3]) -> Option<((u8, [i32; 3]), u8)> {
    let key = key(game, pos);
    let value = POWERED.lock().ok()?.remove(&key)?;
    Some((key, value))
}

fn reveal(hidden: Option<((u8, [i32; 3]), u8)>) {
    if let Some((key, value)) = hidden
        && let Ok(mut powered) = POWERED.lock()
    {
        powered.insert(key, value);
    }
}

fn signal(game: &mut Game, pos: [i32; 3], on: Option<u8>) {
    let key = key(game, pos);
    let Ok(mut powered) = POWERED.lock() else {
        return;
    };
    let before = match on {
        Some(joined) => powered.insert(key, joined),
        None => powered.remove(&key),
    };
    drop(powered);
    if before != on {
        game.native_update_signal_neighbors(pos);
        // It powers what is behind a block too.
        for side in Direction::ALL {
            game.native_update_signal_neighbors(next(pos, side));
        }
    }
}

/// `isPoweringTo`: to every side but the pipes it is joined to.
pub fn powers(level: &dyn LevelHost, event: &BlockSignalEvent) -> bool {
    let BlockPos { x, y, z } = event.pos;
    let Ok(powered) = POWERED.lock() else {
        return false;
    };
    let dimension = match event.dimension {
        LevelDimension::Overworld => 0,
        LevelDimension::Nether => 1,
        LevelDimension::End => 2,
        LevelDimension::Custom(_) => 3,
    };
    let key = (dimension, [x, y, z]);
    let Some(joined) = powered.get(&key) else {
        return false;
    };
    let side = Direction::ALL
        .into_iter()
        .find(|&side| game::face(side) == event.face);
    let Some(side) = side.filter(|side| joined & side.bit() != 0) else {
        return true;
    };
    let beside = level.block_state(next([x, y, z], side));
    let block = beside.and_then(|state| level.state_block(state));
    block.and_then(Pipe::from_id).is_none()
}

/// The world beside a pipe, as its gate sees it.
struct World<'a, 'g> {
    game: RefCell<&'a mut Game<'g>>,
    at: &'a At,
    nbt: &'a Compound,
    lit: [bool; 4],
}

/// `ActionManager.getNeighborTriggers`: the fluid a filled container holds.
fn fluid_in(item: &str) -> Option<String> {
    let (space, name) = item.split_once(':')?;
    let fluid = name
        .strip_suffix("_bucket")
        .or_else(|| name.strip_prefix("bucket_"))?;
    Some(format!("{space}:{fluid}"))
}

/// `IMachine.isActive`; None for a block that is no machine.
fn active(game: &mut Game, pos: [i32; 3], block: &str) -> Option<bool> {
    let machine = matches!(
        block,
        "buildrust:quarry"
            | "buildrust:mining_well"
            | "buildrust:pump"
            | "buildrust:refinery"
            | "buildrust:filler"
            | "buildrust:builder"
            | "buildrust:assembly_table"
            | "buildrust:advanced_crafting_table"
    );
    if !machine {
        return None;
    }
    let entity = game.host.block_entity(game.level, pos);
    let nbt = entity.and_then(|entity| entity.data(&*game.host));
    let nbt = nbt.unwrap_or_default();
    let done = nbt.get(&"done".into()) == Some(&Tag::Byte(1));
    Some(match block {
        "buildrust:quarry" => {
            machine::load(&nbt).is_some_and(|quarry: Quarry| quarry.stage != Stage::Idle)
        }
        "buildrust:mining_well" => machine::load(&nbt).is_some_and(|well: MiningWell| well.digging),
        "buildrust:pump" => fluids::pumping(game, pos),
        "buildrust:refinery" => {
            machine::load(&nbt).is_some_and(|refinery: Refinery| refinery.animation_speed > 1.0)
        }
        "buildrust:assembly_table" => {
            machine::load(&nbt).is_some_and(|table: Assembly| table.current.is_some())
        }
        "buildrust:advanced_crafting_table" => tables::has_work(game, pos),
        "buildrust:filler" => !done && nbt.get(&MODE.into()) != Some(&Tag::Byte(2)),
        _ => !done,
    })
}

impl World<'_, '_> {
    /// The place on `side` and its block; None for a pipe (`!(tile instanceof TileGenericPipe)`).
    fn other(&self, side: Direction) -> Option<([i32; 3], String)> {
        let pos = self.at.beside(side);
        let block = self.game.borrow().native_block(pos);
        (block != "minecraft:air" && Pipe::from_id(&block).is_none()).then_some((pos, block))
    }

    /// `TriggerInventory.isTriggerActive`.
    fn inventory(&self, side: Direction, fill: Fill, filter: Option<&str>) -> bool {
        let Some((pos, _)) = self.other(side) else {
            return false;
        };
        let (mut game, face) = (self.game.borrow_mut(), game::face(side.opposite()));
        let slots = game.native_container_slots(pos, face).unwrap_or_default();
        if slots.is_empty() {
            return false;
        }
        let stacks = slots.iter().filter_map(|slot| slot.stack.as_ref());
        let mut stacks = stacks.filter(|stack| filter.is_none_or(|item| item == stack.item));
        let holds = stacks.next().is_some();
        let mut space = slots.iter().any(|slot| slot.stack.is_none());
        if let Some(item) = filter.filter(|_| !space && holds) {
            space = game.native_fits(pos, face, &one(item));
        }
        match fill {
            Fill::Empty => !holds,
            Fill::Contains => holds,
            Fill::Space => space,
            Fill::Full => !space,
        }
    }

    /// `TriggerLiquidContainer.isTriggerActive`.
    fn tank(&self, side: Direction, fill: Fill, filter: Option<&str>) -> bool {
        let Some((pos, _)) = self.other(side) else {
            return false;
        };
        let (mut game, face) = (self.game.borrow_mut(), game::face(side.opposite()));
        let game = &mut **game;
        let tanks = game.level.capability(game.host, &FLUIDS, pos, Some(face));
        let Some(tanks) = tanks.filter(|tanks| tanks.size(game.host) > 0) else {
            return false;
        };
        let wanted = filter.and_then(fluid_in);
        let (mut holds, mut space) = (false, false);
        for i in 0..tanks.size(game.host) {
            let mb = tanks.amount(game.host, i);
            let Some(fluid) = tanks.resource(game.host, i).filter(|_| mb > 0) else {
                space = true;
                continue;
            };
            let id = fluid.fluid().key().map(|key| key.id(&*game.host));
            holds |= wanted.is_none() || wanted == id;
            space |= mb < tanks.capacity(game.host, i, &fluid);
        }
        if let Some(fluid) = wanted {
            space = game.fill_fluid(pos, face, &fluid, 1, false) > 0;
        }
        match fill {
            Fill::Empty => !holds,
            Fill::Contains => holds,
            Fill::Space => space,
            Fill::Full => !space,
        }
    }

    /// `TriggerPipeContents.isTriggerActive`.
    fn contents(&self, what: Contents, filter: Option<&str>) -> bool {
        match self.at.pipe.family {
            Family::Items => {
                let mut items = pipe_items::held(self.nbt).into_iter();
                match what {
                    Contents::Empty => items.next().is_none(),
                    Contents::Items => items.any(|item| filter.is_none_or(|want| want == item)),
                    _ => false,
                }
            }
            Family::Liquids => {
                let fluid = pipe_liquids::held(self.nbt);
                let wanted = filter.and_then(fluid_in);
                match (what, fluid) {
                    (Contents::Empty, fluid) => fluid.is_none(),
                    (_, Some(fluid)) => wanted.is_none_or(|want| want == fluid),
                    _ => false,
                }
            }
            Family::Power => pipe_power::flows(self.nbt) != (what == Contents::Empty),
            Family::Structure => false,
        }
    }
}

impl Around for World<'_, '_> {
    fn beside(&self, side: Direction) -> Option<Beside> {
        let (pos, block) = self.other(side)?;
        let (mut game, face) = (self.game.borrow_mut(), game::face(side.opposite()));
        let slots = game.native_container_slots(pos, face);
        let game = &mut **game;
        let tanks = game.level.capability(game.host, &FLUIDS, pos, Some(face));
        Some(Beside {
            inventory: slots.is_some_and(|slots| !slots.is_empty()),
            tank: tanks.is_some_and(|tanks| tanks.size(game.host) > 0),
            machine: active(game, pos, &block).is_some(),
            machine_control: matches!(
                block.as_str(),
                "buildrust:filler" | "buildrust:advanced_crafting_table"
            ),
            engine: block.starts_with("buildrust:engine_"),
        })
    }

    fn lit(&self, trigger: Trigger, filter: Option<&str>) -> bool {
        let any = |test: &dyn Fn(Direction) -> bool| Direction::ALL.into_iter().any(test);
        match trigger {
            Trigger::Redstone { active } => {
                active == (self.game.borrow().native_neighbor_signal(self.at.pos) > 0)
            }
            Trigger::Signal { color, active } => active == self.lit[color.index()],
            Trigger::Contents(what) => self.contents(what, filter),
            Trigger::Inventory(fill) => any(&|side| self.inventory(side, fill, filter)),
            Trigger::Liquid(fill) => any(&|side| self.tank(side, fill, filter)),
            Trigger::Machine { active: wanted } => any(&|side| {
                self.other(side).is_some_and(|(pos, block)| {
                    active(&mut self.game.borrow_mut(), pos, &block) == Some(wanted)
                })
            }),
            Trigger::EngineHeat(heat) => any(&|side| {
                self.other(side).is_some_and(|(pos, block)| {
                    let stage = self.game.borrow().native_block_property(pos, "stage");
                    let name = match heat {
                        Heat::Blue => "blue",
                        Heat::Green => "green",
                        Heat::Yellow => "yellow",
                        Heat::Red => "red",
                    };
                    block.starts_with("buildrust:engine_") && stage.as_deref() == Some(name)
                })
            }),
        }
    }
}

/// The wires beside a pipe: the sides each goes on to and what comes from there.
struct Joined([[Option<u8>; 6]; 4]);

impl Joined {
    fn read(game: &Game, at: &At, now: i64) -> Self {
        let mut all = [[None; 6]; 4];
        for side in Direction::ALL {
            let pos = at.beside(side);
            let Some(pipe) = pipe_at(game, pos) else {
                continue;
            };
            if !wire_joins(at.pipe, pipe, false) {
                continue;
            }
            // One that has not ticked yet has its wires, without a signal.
            let seen = KITS.look(game.level, pos, now, |(kit, wires)| {
                (kit.wires, wires.strength)
            });
            let (wires, strength) = seen.unwrap_or_else(|| {
                let kit = read(game, pos).unwrap_or_default();
                (kit.wires, [0; 4])
            });
            for (i, sides) in all.iter_mut().enumerate() {
                sides[side as usize] = wires[i].then_some(strength[i]);
            }
        }
        Self(all)
    }
}

impl Nearby for Joined {
    fn wire(&self, side: Direction, color: WireColor) -> Option<u8> {
        self.0[color.index()][side as usize]
    }
}

pub fn tick(game: &mut Game, at: &At, entity: &mut Entity) {
    let (now, level, pos) = (game.game_time(), game.level, at.pos);
    let kept = KITS.take(level, pos, now);
    let fresh = kept.is_none();
    let (mut kit, mut wires) =
        kept.unwrap_or_else(|| (load(&entity.nbt).unwrap_or_default(), Wires::default()));
    let before = kit.clone();
    kit.joined = at.joined;

    let turn = i64::from(pos[0] ^ pos[1] ^ pos[2]);
    if (now + turn).rem_euclid(RESOLVE_EVERY) == 0
        && let Some(gate) = &mut kit.gate
    {
        let hidden = hide(game, pos);
        let world = World {
            game: RefCell::new(&mut *game),
            at,
            nbt: &entity.nbt,
            lit: kit.lit,
        };
        let done = gate.resolve(&world);
        let on = |row: &usize| {
            gate.triggers[*row]
                .is_some_and(|trigger| world.lit(trigger, gate.filters[*row].as_deref()))
        };
        kit.rows = (0..ROWS).filter(on).fold(0, |all, row| all | 1 << row);
        reveal(hidden);
        kit.redstone = done.redstone;
        kit.fed = done.wires;
        for action in done.active {
            if let Action::Machine(mode) = action {
                command(game, at, mode);
            }
        }
    }
    if fresh || before.redstone != kit.redstone || kit.redstone && before.joined != kit.joined {
        signal(game, pos, kit.redstone.then_some(kit.joined));
    }

    if kit.wires.contains(&true) {
        let near = Joined::read(game, at, now);
        for color in WireColor::ALL {
            let i = color.index();
            if !kit.wires[i] {
                wires.strength[i] = 0;
                continue;
            }
            // Each pipe reads its neighbours every tick, so there is nothing to send them.
            let _ = wires.update(color, kit.fed[i], &near);
            kit.lit[i] = wires.strength[i] > 0;
            let on = Direction::ALL
                .into_iter()
                .filter(|&side| near.wire(side, color).is_some());
            kit.links[i] = on.fold(0, |all, side| all | side.bit());
        }
    }

    if let Some(gate) = &mut kit.gate
        && let Some(pulse) = gate.tick(has_store(at.pipe))
        && let Some(config) = power::config(at.pipe.id())
    {
        let mut power = mj::load(&entity.nbt);
        power.receive(&config, pulse.mj);
        mj::store(&mut entity.nbt, &power);
    }

    let (seen, saw) = (still(&kit), still(&before));
    if seen != saw || fresh {
        store(&mut entity.nbt, &seen);
    }
    if seen != saw {
        game.sync(pos);
    }
    KITS.put(level, pos, now, (kit, wires));
}

/// The kit without the pulser's progress, which changes every tick and is worth no message.
fn still(kit: &Kit) -> Kit {
    let mut kit = kit.clone();
    if let Some(pulser) = kit.gate.as_mut().and_then(|gate| gate.pulser.as_mut()) {
        (pulser.progress, pulser.part) = (0.0, 0);
    }
    kit
}

/// The pipes with a power store of their own (`IPowerReceptor`).
fn has_store(pipe: Pipe) -> bool {
    matches!(
        pipe.material,
        Material::Wood | Material::Emerald | Material::Obsidian
    )
}

/// `IActionReceptor.actionActivated`, which only the filler has.
fn command(game: &mut Game, at: &At, mode: Control) {
    let mode = match mode {
        Control::On => 1,
        Control::Off => 2,
        Control::Loop => 3,
    };
    for side in Direction::ALL {
        let pos = at.beside(side);
        if game.native_block(pos) == filler::ID {
            game.native_with_mod_block_entity(pos, |entity| {
                entity.nbt.insert(MODE.into(), Tag::Byte(mode));
            });
        }
    }
}

/// What the gate of the pipe at `pos` offers: its triggers and its actions.
pub fn offers(game: &mut Game, pos: [i32; 3]) -> Option<(Vec<Trigger>, Vec<Action>)> {
    let kit = read(game, pos)?;
    let gate = kit.gate?;
    let at = At::read(game, pos)?;
    let world = World {
        game: RefCell::new(game),
        at: &at,
        nbt: &Compound::default(),
        lit: kit.lit,
    };
    let (wires, autarchic) = (&kit.wires, gate.pulser.is_some());
    Some((
        bc::transport::gate::triggers(gate.kind, at.pipe.family, wires, &world),
        bc::transport::gate::actions(gate.kind, autarchic, wires, &world),
    ))
}

struct FacadeItem;

#[mod_api::horizon_part]
impl ItemPart for FacadeItem {
    /// `ItemFacade.getItemDisplayName`.
    fn item_name(&self, _: &dyn Host, event: &mut ItemNameEvent<'_>) {
        let Some(block) = tables::facade_of(event.stack) else {
            return;
        };
        let block = block.replace(':', ".");
        let own = Text::translate("item.buildrust.pipe_facade", Vec::new());
        let block = Text::translate(format!("block.{block}"), Vec::new());
        *event.name = Some(own.append(Text::literal(": ")).append(block));
    }

    /// `ItemFacade.onItemUseFirst`.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let game = Game::new(host)?;
        let mut game = game.with_player(event.player, Some(event.stack));
        let (pos, face) = (event.pos, event.face);
        pipe_at(&game, pos)?;
        let side = Direction::ALL
            .into_iter()
            .find(|&side| side.offset() == face)?;
        let mut off = None;
        let done = if game.is_sneaking() {
            change(&mut game, pos, |kit| {
                off = kit.facades.remove(side);
                off.is_some()
            })
        } else {
            let block = tables::facade_of(event.stack)?;
            let done = change(&mut game, pos, |kit| {
                let old = kit.facades.add(side, &block);
                off = old.clone().ok().flatten();
                old.is_ok()
            });
            if done {
                game.consume_held();
            }
            done
        };
        if let Some(block) = off {
            game.pop_resource(pos, tables::facade(&block, 1));
        }
        done.then_some(InteractionResult::Success)
    }
}

/// Every full block's sprite on each side, from the models of the resource packs in use.
static SPRITES: LazyLock<Mutex<HashMap<String, [String; 6]>>> = LazyLock::new(Mutex::default);

/// Notes the sprites a facade of each block shows.
pub fn models_baked(context: &RegistrationContext, models: &BakedModels<'_>) {
    let Ok(blocks) = context.registry("minecraft:block") else {
        return;
    };
    // The properties full blocks have, in the state one is placed in.
    let states: [&[(&str, &str)]; 5] = [
        &[],
        &[("axis", "y")],
        &[("snowy", "false")],
        &[("lit", "false")],
        &[("facing", "north")],
    ];
    let mut all = HashMap::new();
    for block in blocks.iter() {
        let mut sides: [Option<String>; 6] = Default::default();
        for state in states {
            let found = models.visit_block_state(block, state, |_, model| {
                for quad in model.quads() {
                    let side = Direction::ALL
                        .into_iter()
                        .find(|&side| Some(game::face(side)) == quad.cull_face);
                    if let Some(side) = side {
                        sides[side as usize].get_or_insert_with(|| quad.sprite.to_string());
                    }
                }
            });
            if found {
                break;
            }
        }
        if let [Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)] = sides {
            all.insert(block.clone(), [a, b, c, d, e, f]);
        }
    }
    if let Ok(mut sprites) = SPRITES.lock() {
        *sprites = all;
    }
}

/// `PipeWorldRenderer.renderPipe`, all but the pipe itself.
pub fn draw(nbt: &Compound, draw: &mut dyn BlockEntityDrawContext) {
    let Some(kit) = load(nbt) else {
        return;
    };
    for color in WireColor::ALL.into_iter().filter(|c| kit.wires[c.index()]) {
        let sprite = 5 + 2 * color.index() + usize::from(kit.lit[color.index()]);
        for bounds in color.boxes(kit.links[color.index()]) {
            fill(draw, &sheet(sprite), bounds);
        }
    }
    if let Some(gate) = &kit.gate {
        let pulsing = gate.pulser.is_some_and(|pulser| pulser.active);
        let on = kit.redstone || kit.fed.contains(&true) || pulsing;
        let sprite = sheet(gate.kind.sprite(gate.pulser.is_some(), on).into());
        for side in Direction::ALL {
            if kit.joined & side.bit() == 0 && kit.facades.block(side).is_none() {
                let ([low, high], out) = ([0.3, 0.7], side.offset());
                let far = |along: i32, [near, mid, far]: [f32; 3]| match along {
                    0 => mid,
                    1 => far,
                    _ => near,
                };
                let from = out.map(|along| far(along, [0.15, low, 0.75]));
                let to = out.map(|along| far(along, [0.25, high, 0.85]));
                fill(draw, &sprite, join(from, to));
            }
        }
    }
    let sprites = SPRITES.lock();
    for side in Direction::ALL {
        let Some(block) = kit.facades.block(side) else {
            continue;
        };
        let known = sprites.as_ref().ok().and_then(|all| all.get(block));
        let known = known.map_or("minecraft:block/stone", |sides| &sides[side as usize]);
        let joined = kit.joined & side.bit() != 0;
        for (i, bounds) in facade::pieces(side, joined).into_iter().enumerate() {
            // Without a pipe through it, the second piece is the stub that holds it.
            let stub = !joined && i == 1;
            fill(
                draw,
                if stub {
                    "buildrust:block/blocks_125"
                } else {
                    known
                },
                bounds,
            );
        }
    }
}

fn sheet(sprite: usize) -> String {
    format!("buildrust:block/blocks_{sprite:03}")
}

fn join([a, b, c]: [f32; 3], [d, e, f]: [f32; 3]) -> [f32; 6] {
    [a, b, c, d, e, f]
}

fn fill(draw: &mut dyn BlockEntityDrawContext, sprite: &str, [a, b, c, d, e, f]: [f32; 6]) {
    for (corners, uv) in rekkit_hooks::model_box::block_box([a, b, c], [d, e, f]) {
        draw.quad(sprite, corners, uv, 0x00FF_FFFF);
    }
}
