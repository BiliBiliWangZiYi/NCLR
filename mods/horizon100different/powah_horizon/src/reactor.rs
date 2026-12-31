//! The Reactor: upstream's `ReactorBlock`, `ReactorItem`, `Builder`,
//! `ReactorBlockEntity`, `ReactorPartBlockEntity`, `ReactorMenu`,
//! `ReactorScreen`, `SwitchGenModePacket`, the renderers (`ReactorRenderer`,
//! `ReactorPartRenderer`, `ReactorModel`, `ReactorItemRenderer`) and
//! `ReactorOverlayHandler`, seven tiers.
//!
//! The item places a core (`core=true`) once the player carries 36 of it
//! and the 3×4×3 around is free; the core then places the other 35 blocks
//! (`core=false`, the parts) one by one every six ticks, in a shuffled order,
//! and marks five of them extractors. Built, it burns uraninite into energy:
//! hotter with carbon (any furnace fuel) and redstone, cooled by the water in
//! its tank and by solid coolants. The parts hand their energy (extractors
//! only), items and fluid on to the core.
//!
//! Horizon differences:
//! - Breaking a block of a reactor takes the rest down on the next tick
//!   (the core sees a part gone, or a part sees its core gone), not inside the
//!   removal: `pre_remove_side_effects` may not change the world. The blocks
//!   still waiting to be placed drop with a broken core (`block_drops`).
//! - The builder's level event 2001 (break particles and sound) is played as
//!   the sound and the block particles: the API takes no state id.
//! - The model is drawn from sprites with the tier's and the fuel's layers
//!   painted on (the entity model's layers would draw opaque here), without
//!   the fuel layer's pulsing light.

use std::sync::OnceLock;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockKey, BlockSide, BlockState,
    BlockUpdateFlags, Capability, ClientHost, Compound, Direction, ENERGY, EnergyHandler, FLUIDS, FluidResource, Host,
    HostTransaction, ITEMS, InteractionResult, ItemKey, ItemResource, ItemStack, LevelRef, MenuButtonEvent,
    ResourceHandler, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost, Tag,
    Transaction, fluid_util,
};

use crate::compat;
use crate::energy_block;
use crate::machine::{self, BASE_DATA, D_CAPACITY, D_STORED, D_TRANSFER, EXTRACT, PowahEnergy, Spec, pack45, unpack45};
use crate::screen::{self, Layout, Tex};
use crate::tank::{self, Tank};
use crate::tier::{NORMAL, REACTOR_CAPACITY, REACTOR_PRODUCTION, REACTOR_TRANSFER, TIERS, tier_of};

const SLOTS: usize = 5;
const CHARGE_SLOT: usize = 0;
const FUEL_SLOT: usize = 1;
const CARBON_SLOT: usize = 2;
const REDSTONE_SLOT: usize = 3;
const COOLANT_SLOT: usize = 4;
/// `getInternalTankCapacity`: one bucket.
const TANK: u32 = 1000;
const WATER: &str = "minecraft:water";
/// Water's `FluidCoolantConfig` temperature, °C.
const WATER_TEMPERATURE: i32 = 0;
/// `ReactorItem.place`: the blocks a reactor is made of.
const BLOCKS_NEEDED: u32 = 36;

// The core's saved data (`Builder.write`, `writeSync`, `saveServerOnly`).
const BUILT: &str = "built";
const QUEUE: &str = "queue_pos";
/// `Builder.delay`, not saved upstream (it starts over at 5 on load).
const DELAY: &str = "build_delay";
const RUNNING: &str = "running";
const GEN_MODE: &str = "gen_mode";
const GENERATE: &str = "generate";
const SOLID_COOLANT_TEMP: &str = "solid_coolant_temp";
const BASE_TEMP: &str = "base_temp";
const CARBON_TEMP: &str = "carbon_temp";
const REDSTONE_TEMP: &str = "redstone_temp";

// The part's (`ReactorPartBlockEntity.writeSync`).
const EXTRACTOR: &str = "extractor";
const CORE_POS: &str = "core_pos";

/// `Ticker`s, by their saved names, and the max a new one starts with.
const FUEL: usize = 0;
const CARBON: usize = 1;
const REDSTONE: usize = 2;
const SOLID_COOLANT: usize = 3;
const TEMP: usize = 4;
const TICKERS: [(&str, f64); 5] =
    [("fuel", 1000.0), ("carbon", 0.0), ("redstone", 0.0), ("solid_coolant", 0.0), ("temperature", 1000.0)];

// Menu data slots after the base ones. The tank writes its amount at BASE_DATA.
const D_FLUID: usize = BASE_DATA;
/// Bit 0 gen mode on, bit 1 running.
const D_FLAGS2: usize = BASE_DATA + 1;
/// The solid coolant's temperature plus 1000 (slots are 16-bit, unsigned).
const D_SOLID_TEMP: usize = BASE_DATA + 2;
/// Each ticker's ticks and max, times 1000, three slots each.
const D_TICKERS: usize = BASE_DATA + 3;
/// `data/powah/horizon/menu/reactor_*.json` must match.
pub(crate) const DATA_SLOTS: usize = D_TICKERS + TICKERS.len() * 6;
/// The gen mode button (`SwitchGenModePacket`), after the base buttons.
const BTN_GEN_MODE: i32 = 8;

const TEX: &str = "powah:gui/container/reactor";
const BG: Tex = Tex::new(TEX, 176.0, 166.0, 0.0, 0.0);
const GAUGE: Tex = Tex::new(TEX, 14.0, 39.0, 176.0, 0.0);
const GAUGE_URN: Tex = Tex::new(TEX, 5.0, 48.0, 190.0, 16.0);
const GAUGE_CARBON: Tex = Tex::new(TEX, 5.0, 16.0, 190.0, 0.0);
const GAUGE_REDSTONE: Tex = Tex::new(TEX, 5.0, 16.0, 195.0, 0.0);
const GAUGE_COOLANT: Tex = Tex::new(TEX, 5.0, 16.0, 200.0, 0.0);
const GAUGE_TEMP: Tex = Tex::new(TEX, 4.0, 18.0, 205.0, 0.0);
const GEN_MODE_BG: Tex = Tex::new(TEX, 15.0, 16.0, 209.0, 0.0);
const GEN_MODE_OFF: Tex = Tex::new(TEX, 8.0, 8.0, 224.0, 0.0);
const GEN_MODE_ON: Tex = Tex::new(TEX, 8.0, 8.0, 224.0, 8.0);
const GAUGE_AT: [f32; 2] = [5.0, 5.0];
const URN_AT: [f32; 2] = [103.0, 13.0];
const CARBON_AT: [f32; 2] = [51.0, 6.0];
const REDSTONE_AT: [f32; 2] = [51.0, 52.0];
const COOLANT_AT: [f32; 2] = [140.0, 52.0];
const TEMP_AT: [f32; 2] = [114.0, 28.0];
/// `IconButton(leftPos - 11, topPos + 10)`, 8×8.
const GEN_MODE_AT: [f32; 2] = [-11.0, 10.0];
/// `addTankArea(…, 157, 5, 14, 65, …)`.
const TANK_AREA: [f32; 4] = [157.0, 5.0, 14.0, 65.0];
const WATER_SPRITE: &str = "powah:gui/atlases/fluids/minecraft/block/water_still";
const WATER_TINT: u32 = 0xFF3F_76E4;
const LAYOUT: Layout = Layout { width: 176.0, config: true, redstone: true };

/// Each tier's block and item.
static KEYS: OnceLock<Vec<(BlockKey, ItemKey)>> = OnceLock::new();

fn block_id(tier: usize) -> String {
    format!("powah:reactor_{}", TIERS[tier])
}

fn keys(tier: usize) -> Option<(BlockKey, ItemKey)> {
    KEYS.get().and_then(|k| k.get(tier).copied())
}

fn spec(tier: usize) -> Spec {
    Spec {
        capacity: REACTOR_CAPACITY.get(tier),
        transfer: REACTOR_TRANSFER.get(tier),
        transfer_type: EXTRACT,
        creative: false,
        redstone_gates_io: false,
        down_only: false,
    }
}

pub(crate) fn declare(registrar: &mut dyn mod_api::Registrar, context: &mod_api::RegistrationContext) {
    tank::register_fluid(registrar, WATER);
    let mut keys = Vec::new();
    for tier in 0..NORMAL {
        let id = block_id(tier);
        let key = registrar.block_key(&id);
        keys.push((key, registrar.item_key(&id)));
        registrar.block_container(
            &key,
            compat::container(SLOTS, (0..SLOTS).collect(), (0..SLOTS).collect(), (0..SLOTS).collect(), Some(id.clone())),
        );
        let s = spec(tier);
        // The core's own energy; an extractor part's is the core's
        // (`Powah.registerTransfer`).
        compat::provide(
            registrar,
            &ENERGY,
            &key,
            false,
            |asked| {
                let part = asked_part(asked)?;
                match part {
                    Part::Core => Some(part),
                    Part::Of(_) => flag(&asked.data()?, EXTRACTOR).then_some(part),
                }
            },
            move |at, part| match part {
                Part::Core => Box::new(PowahEnergy { side: at, spec: s }) as Box<dyn EnergyHandler>,
                Part::Of(core) => Box::new(CoreEnergy(PowahEnergy { side: at_core(at, core), spec: s })),
            },
        );
        compat::provide(registrar, &FLUIDS, &key, false, asked_part, |at, part| {
            let side = match part {
                Part::Core => at,
                Part::Of(core) => at_core(at, core),
            };
            Box::new(Tank { side, fluid: WATER, capacity: TANK }) as Box<dyn ResourceHandler<FluidResource>>
        });
        // A part's items are the core's, asked ahead of the part's own (empty) slots.
        let part_only = |asked: &compat::Asked<'_>| match asked_part(asked)? {
            Part::Core => None,
            Part::Of(core) => Some(core),
        };
        compat::provide(registrar, &ITEMS, &key, true, part_only, |at, core| {
            Box::new(CoreItems { level: at.level, core }) as Box<dyn ResourceHandler<ItemResource>>
        });
        registrar.block_part(key, ReactorBlock);
        registrar.menu_part(&id, ReactorSlots);
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        if let Err(error) = registrar.block_entity_part(&kind, ReactorPart { tier }) {
            context.refuse(&error.to_string());
        }
        energy_block::register_with(registrar, &id, s, None, Some(after_place));
        let item = registrar.item_key(&id);
        registrar.item_part(item, ReactorItem { tier });
    }
    let _ = KEYS.set(keys);
}

// ---------------------------------------------------------------------------
// Saved data
// ---------------------------------------------------------------------------

fn flag(saved: &Tag, key: &str) -> bool {
    matches!(saved.get(key), Some(Tag::Byte(b)) if *b != 0)
}

fn flag_or(saved: &Tag, key: &str, default: bool) -> bool {
    match saved.get(key) {
        Some(Tag::Byte(b)) => *b != 0,
        _ => default,
    }
}

fn put_flag(saved: &mut Tag, key: &str, value: bool) {
    machine::put(saved, key, Tag::Byte(i8::from(value)));
}

fn double(saved: &Tag, key: &str) -> Option<f64> {
    match saved.get(key) {
        Some(Tag::Double(v)) => Some(f64::from_bits(*v)),
        Some(Tag::Float(v)) => Some(f64::from(f32::from_bits(*v))),
        Some(Tag::Int(v)) => Some(f64::from(*v)),
        _ => None,
    }
}

fn read_pos(tag: &Tag) -> Option<[i32; 3]> {
    match tag {
        Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

fn pos_tag(pos: [i32; 3]) -> Tag {
    Tag::IntArray(pos.to_vec())
}

fn read_queue(saved: &Tag) -> Vec<[i32; 3]> {
    match saved.get(QUEUE) {
        Some(Tag::List(list)) => list.iter().filter_map(read_pos).collect(),
        _ => Vec::new(),
    }
}

fn put_queue(saved: &mut Tag, queue: &[[i32; 3]]) {
    machine::put(saved, QUEUE, Tag::List(queue.iter().map(|p| pos_tag(*p)).collect()));
}

/// `Ticker`: a count up to a max, both doubles (`<key>_ticks`, `<key>_max_ticks`).
#[derive(Clone, Copy, Default)]
struct Ticker {
    ticks: f64,
    max: f64,
}

impl Ticker {
    fn is_empty(self) -> bool {
        self.ticks <= 0.0
    }

    fn add(&mut self, ticks: f64) {
        self.ticks = (self.ticks + ticks).max(0.0).min(self.max);
    }

    fn onward(&mut self) {
        if self.ticks < self.max {
            self.ticks += 1.0;
        }
    }

    fn back(&mut self) {
        if self.ticks > 0.0 {
            self.ticks -= 1.0;
        }
    }

    fn back_by(&mut self, value: f64) {
        if self.ticks > 0.0 {
            self.ticks -= self.ticks.min(value);
        }
    }

    fn set_all(&mut self, ticks: f64) {
        self.max = ticks;
        self.ticks = ticks;
    }

    fn sub_sized(self) -> f32 {
        if self.max > 0.0 { (self.ticks / self.max) as f32 } else { 0.0 }
    }
}

fn read_tickers(saved: &Tag) -> [Ticker; 5] {
    std::array::from_fn(|i| {
        let (key, max) = TICKERS[i];
        Ticker {
            ticks: double(saved, &format!("{key}_ticks")).unwrap_or(0.0),
            max: double(saved, &format!("{key}_max_ticks")).unwrap_or(max),
        }
    })
}

fn put_tickers(saved: &mut Tag, tickers: &[Ticker; 5]) {
    for (i, t) in tickers.iter().enumerate() {
        let key = TICKERS[i].0;
        machine::put(saved, &format!("{key}_ticks"), Tag::Double(t.ticks.to_bits()));
        machine::put(saved, &format!("{key}_max_ticks"), Tag::Double(t.max.to_bits()));
    }
}

// ---------------------------------------------------------------------------
// The multiblock
// ---------------------------------------------------------------------------

fn add(pos: [i32; 3], d: [i32; 3]) -> [i32; 3] {
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

/// `Builder.getPosList`: the 3×4×3 from the core up, the core left out.
fn parts_of(core: [i32; 3]) -> Vec<[i32; 3]> {
    let mut list = Vec::with_capacity(35);
    for x in -1..=1 {
        for y in 0..=3 {
            for z in -1..=1 {
                if (x, y, z) != (0, 0, 0) {
                    list.push(add(core, [x, y, z]));
                }
            }
        }
    }
    list
}

fn state_is_core(host: &dyn Host, state: BlockState) -> bool {
    host.block_state_string(state).is_some_and(|s| s.contains("core=true"))
}

/// What of a reactor a capability is asked of.
enum Part {
    Core,
    /// A part whose core stands at this position.
    Of([i32; 3]),
}

fn asked_part(asked: &compat::Asked<'_>) -> Option<Part> {
    if asked.property("core").as_deref() == Some("true") {
        return Some(Part::Core);
    }
    let core = asked.data()?.get(CORE_POS).and_then(read_pos)?;
    (asked.property_at(core, "core").as_deref() == Some("true")).then_some(Part::Of(core))
}

fn at_core(at: BlockSide, core: [i32; 3]) -> BlockSide {
    BlockSide { level: at.level, pos: core, side: None }
}

fn is_core_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block_property(host, pos, "core").as_deref() == Some("true")
}

/// The part's core, while a core stands there.
fn core_of(host: &dyn Host, level: LevelRef, saved: &Tag) -> Option<[i32; 3]> {
    let core = saved.get(CORE_POS).and_then(read_pos)?;
    is_core_at(host, level, core).then_some(core)
}

fn state_of(host: &dyn Host, block: &str, core: bool) -> Option<BlockState> {
    host.block_state_id(&format!("{block}[core={core}]"))
}

fn update() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}

fn air(host: &dyn Host) -> Option<BlockState> {
    host.block_state_id("minecraft:air")
}

/// `Builder.demolish`: every block of the reactor there (the ones still
/// queued aside) goes, and drops at the core as one stack with the queued
/// ones; the core goes last.
fn demolish(host: &mut dyn ServerHost, level: LevelRef, tier: usize, core: [i32; 3], queue: &[[i32; 3]]) {
    let Some((block, item)) = keys(tier) else {
        return;
    };
    let Some(air) = air(&*host) else {
        return;
    };
    let mut count = 0u32;
    for pos in parts_of(core).into_iter().chain(std::iter::once(core)) {
        if queue.contains(&pos) {
            continue;
        }
        if level.block(&*host, pos) == Some(block) {
            count += 1;
            let _ = level.set_block(host, pos, air, update());
        }
    }
    let total = count + queue.len() as u32;
    if total > 0
        && let Some(stack) = ItemStack::new(item, total)
    {
        let _ = level.pop_resource(host, core, stack);
    }
    let _ = level.set_block(host, core, air, update());
}

/// A part whose core is gone takes the other parts down with it, dropping
/// them at the core (the core's own `preRemoveSideEffects` upstream).
fn demolish_from_part(host: &mut dyn ServerHost, level: LevelRef, tier: usize, core: [i32; 3]) {
    let Some((block, item)) = keys(tier) else {
        return;
    };
    let Some(air) = air(&*host) else {
        return;
    };
    let mut count = 0u32;
    for pos in parts_of(core) {
        if level.block(&*host, pos) == Some(block) && !is_core_at(&*host, level, pos) {
            count += 1;
            let _ = level.set_block(host, pos, air, update());
        }
    }
    if count > 0
        && let Some(stack) = ItemStack::new(item, count)
    {
        let _ = level.pop_resource(host, core, stack);
    }
}

/// Whether a placed part (one not queued) is gone: a block of another kind
/// stands there. An unloaded chunk counts as there.
fn part_missing(host: &dyn Host, level: LevelRef, block: BlockKey, core: [i32; 3], queue: &[[i32; 3]]) -> bool {
    parts_of(core)
        .into_iter()
        .filter(|p| !queue.contains(p))
        .any(|p| level.block(host, p).is_some_and(|b| b != block))
}

/// The level event 2001 of a placed part: its break sound and particles.
fn place_effects(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState) {
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    let _ = level.play_sound(host, "minecraft:block.metal.break", at, mod_api::SoundSource::Blocks, 1.0, 0.8);
    if let Some(particle) = BLOCK_PARTICLE.get() {
        let options = mod_api::ParticleOptions::simple(*particle);
        let _ = level.send_particles(host, &options, Some(state), at, [0.25; 3], 0.0, 32);
    }
}

static BLOCK_PARTICLE: OnceLock<mod_api::ParticleKey> = OnceLock::new();

pub(crate) fn declare_particles(registrar: &mut dyn mod_api::Registrar) {
    let _ = BLOCK_PARTICLE.set(registrar.particle_key("minecraft:block"));
}

enum Build {
    /// Still placing (or nothing to place this tick).
    Building,
    /// The reactor came down: the core is gone.
    Demolished,
}

/// `Builder.isDone` while not built.
fn build(host: &mut dyn ServerHost, level: LevelRef, tier: usize, core: [i32; 3], saved: &mut Tag) -> Build {
    let Some((block, _)) = keys(tier) else {
        return Build::Building;
    };
    let id = block_id(tier);
    let mut queue = read_queue(saved);
    if !queue.is_empty() {
        let delay = match saved.get(DELAY) {
            Some(Tag::Int(d)) => *d,
            _ => 5,
        };
        machine::put(saved, DELAY, Tag::Int(delay - 1));
        if delay > 0 {
            return Build::Building;
        }
        let Some(part_state) = state_of(&*host, &id, false) else {
            return Build::Building;
        };
        let mut i = 0;
        while i < queue.len() {
            let pos = queue[i];
            let replaceable = level
                .block_state(&*host, pos)
                .and_then(|s| mod_api::HostBlockStates::block_states(&*host).replaceable(s))
                .unwrap_or(false);
            if !replaceable {
                demolish(host, level, tier, core, &queue);
                return Build::Demolished;
            }
            let _ = level.set_block(host, pos, part_state, update());
            if let Some(part) = host.block_entity(level, pos) {
                let _ = part.merge_data(host, Compound::from([(CORE_POS.into(), pos_tag(core))]));
                place_effects(host, level, pos, part_state);
                queue.remove(i);
                put_queue(saved, &queue);
                machine::put(saved, DELAY, Tag::Int(5));
                return Build::Building;
            }
            i += 1;
        }
        return Build::Building;
    }
    // Every part placed: the ports by the core and on top extract, all are built.
    for dir in [Direction::Up, Direction::North, Direction::South, Direction::West, Direction::East] {
        let mut pos = add(core, dir.normal());
        if dir == Direction::Up {
            pos[1] += 2;
        }
        if let Some(part) = host.block_entity(level, pos) {
            let _ = part.merge_data(host, Compound::from([(EXTRACTOR.into(), Tag::Byte(1))]));
            let _ = level.invalidate_capabilities(host, pos);
            if let Some(state) = level.block_state(&*host, pos) {
                let _ = level.update_neighbors(host, pos, state, mod_api::NeighbourUpdate::Neighbours);
            }
        }
    }
    for pos in parts_of(core) {
        if level.block(&*host, pos) == Some(block)
            && let Some(part) = host.block_entity(level, pos)
        {
            let _ = part.merge_data(host, Compound::from([(BUILT.into(), Tag::Byte(1))]));
        }
    }
    put_flag(saved, BUILT, true);
    if let Tag::Compound(nbt) = saved {
        nbt.remove(&QUEUE.into());
        nbt.remove(&DELAY.into());
    }
    Build::Building
}

// ---------------------------------------------------------------------------
// Fuels and coolants (the data maps)
// ---------------------------------------------------------------------------

/// `powah:reactor_fuel`: (fuel amount, temperature).
fn reactor_fuel(id: &str) -> Option<(f64, i32)> {
    (id == "powah:uraninite").then_some((100.0, 700))
}

/// `powah:solid_coolant`: (amount, temperature).
fn solid_coolant(id: &str) -> Option<(f64, i32)> {
    match id {
        "minecraft:blue_ice" => Some((568.0, -17)),
        "minecraft:ice" => Some((48.0, -5)),
        "minecraft:packed_ice" => Some((192.0, -8)),
        "minecraft:snow_block" => Some((48.0, -3)),
        "minecraft:snowball" => Some((12.0, -3)),
        "powah:dry_ice" => Some((712.0, -32)),
        _ => None,
    }
    .filter(|(amount, temp)| *amount > 0.0 && *temp < 2)
}

fn in_item_tag(host: &dyn Host, item: ItemKey, tag: &str) -> bool {
    let Ok(id) = mod_api::Identifier::parse(tag) else {
        return false;
    };
    host.tags().key(&id).and_then(|key| host.tags().is_in_tag(item, key)).unwrap_or(false)
}

fn is_redstone_dust(host: &dyn Host, item: ItemKey) -> bool {
    in_item_tag(host, item, "c:dusts/redstone")
}

fn is_redstone_block(host: &dyn Host, item: ItemKey) -> bool {
    in_item_tag(host, item, "c:storage_blocks/redstone")
}

/// `canInsert` for each item, as a bit per slot: worked out once, on a
/// core's first tick, for `can_place_item` (asked without a host).
static SLOT_RULES: OnceLock<std::collections::HashMap<ItemKey, u8>> = OnceLock::new();

fn ensure_slot_rules(host: &dyn Host) {
    if SLOT_RULES.get().is_some() {
        return;
    }
    let mut rules = std::collections::HashMap::new();
    for item in host.item_keys() {
        let stack = ItemStack::of(item);
        let mask = (0..SLOTS).filter(|&slot| can_insert(host, slot, &stack)).fold(0u8, |m, slot| m | (1 << slot));
        if mask != 0 {
            rules.insert(item, mask);
        }
    }
    let _ = SLOT_RULES.set(rules);
}

/// `ReactorBlockEntity.canInsert`.
fn can_insert(host: &dyn Host, slot: usize, stack: &ItemStack) -> bool {
    let item = stack.item();
    let id = item.id(host);
    match slot {
        FUEL_SLOT => reactor_fuel(&id).is_some(),
        CARBON_SLOT => {
            host.item_burn_time(item).is_some_and(|t| t > 0) && host.item_crafting_remainder(stack).is_none()
        }
        REDSTONE_SLOT => is_redstone_dust(host, item) || is_redstone_block(host, item),
        COOLANT_SLOT => solid_coolant(&id).is_some(),
        _ => crate::energy_cell::chargeable_id(&id),
    }
}

// ---------------------------------------------------------------------------
// The core's numbers
// ---------------------------------------------------------------------------

/// `calc`: how hot it runs, 0 to 0.686.
fn calc(t: &[Ticker; 5]) -> f64 {
    let d0 = if t[REDSTONE].is_empty() { 1.0 } else { 1.4 };
    t[TEMP].ticks / 1000.0 * 0.98 / 2.0 * d0
}

/// `calcProduction`: FE this tick.
fn production(t: &[Ticker; 5], generation: i64) -> f64 {
    let d = if t[CARBON].is_empty() { 1.2 } else { 1.0 };
    let d1 = if t[REDSTONE].is_empty() { 1.4 } else { 1.0 };
    (1.0 - calc(t)) * (t[FUEL].ticks / 1000.0) * generation as f64 / d / d1
}

/// `calcConsumption`: fuel (mB) this tick.
fn consumption(t: &[Ticker; 5], running: bool, tier: usize) -> f64 {
    if running { (1.0 + tier as f64 * 0.25) * calc(t) } else { 0.0 }
}

fn data(saved: &Tag, spec: &Spec, energy: i64) -> Vec<i32> {
    let mut data = machine::base_data(saved, spec, energy);
    data.resize(DATA_SLOTS, 0);
    data[D_FLUID] = tank::amount(saved, WATER).min(TANK) as i32;
    data[D_FLAGS2] = i32::from(flag(saved, GEN_MODE)) | (i32::from(flag(saved, RUNNING)) << 1);
    data[D_SOLID_TEMP] = machine::int(saved, SOLID_COOLANT_TEMP) + 1000;
    for (i, t) in read_tickers(saved).iter().enumerate() {
        let at = D_TICKERS + i * 6;
        data[at..at + 3].copy_from_slice(&pack45((t.ticks * 1000.0) as i64));
        data[at + 3..at + 6].copy_from_slice(&pack45((t.max * 1000.0) as i64));
    }
    data
}

fn data_tickers(data: &[i32]) -> [Ticker; 5] {
    std::array::from_fn(|i| {
        let at = D_TICKERS + i * 6;
        if data.len() < at + 6 {
            return Ticker::default();
        }
        Ticker { ticks: unpack45(data, at) as f64 / 1000.0, max: unpack45(data, at + 3) as f64 / 1000.0 }
    })
}

fn data_flag(data: &[i32], bit: i32) -> bool {
    data.get(D_FLAGS2).is_some_and(|f| f & (1 << bit) != 0)
}

// ---------------------------------------------------------------------------
// Capabilities
// ---------------------------------------------------------------------------

/// The core's energy as an extractor part hands it on: out only.
struct CoreEnergy(PowahEnergy);

impl EnergyHandler for CoreEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.0.amount(host)
    }

    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.0.capacity(host)
    }

    fn insert(&self, _: &mut dyn ServerHost, _: &Transaction, _: u32) -> u32 {
        0
    }

    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        self.0.extract(host, tx, amount)
    }
}

/// The core's items as a part hands them on (`getCoreItemHandler`).
struct CoreItems {
    level: LevelRef,
    core: [i32; 3],
}

impl CoreItems {
    fn core(&self, host: &mut dyn ServerHost) -> Option<Capability<dyn ResourceHandler<ItemResource>>> {
        self.level.capability(host, &ITEMS, self.core, None)
    }
}

impl ResourceHandler<ItemResource> for CoreItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.core(host).map_or(0, |c| c.size(host))
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.core(host).and_then(|c| c.resource(host, index))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.core(host).map_or(0, |c| c.amount(host, index))
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        self.core(host).map_or(0, |c| c.capacity(host, index, resource))
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        self.core(host).is_some_and(|c| c.is_valid(host, index, resource))
    }

    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        self.core(host).map_or(0, |c| c.insert(host, tx, index, resource, amount))
    }

    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, index: usize, resource: &ItemResource, amount: u32) -> u32 {
        self.core(host).map_or(0, |c| c.extract(host, tx, index, resource, amount))
    }
}

// ---------------------------------------------------------------------------
// The block
// ---------------------------------------------------------------------------

/// `ReactorBlock`: placed by a player, a core; a built part passes clicks on
/// to its core.
struct ReactorBlock;

impl ReactorBlock {
    /// The built part's core, or none (also for the core itself).
    fn built_core(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
        if is_core_at(&*host, level, pos) {
            return None;
        }
        let saved = Tag::Compound(host.block_entity(level, pos)?.data(&*host)?);
        if !flag(&saved, BUILT) {
            return None;
        }
        core_of(&*host, level, &saved)
    }
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for ReactorBlock {
    fn state_for_placement(
        &self,
        host: &dyn mod_api::LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        host.state_with_property(event.state, "core", "true").map(Some)
    }

    /// `useItemOn`: a bucket fills or empties a built reactor's tank, through
    /// any of its blocks.
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(&*host)?;
        let core = if is_core_at(&*host, level, click.pos) {
            let saved = Tag::Compound(host.block_entity(level, click.pos)?.data(&*host)?);
            flag(&saved, BUILT).then_some(click.pos)?
        } else {
            Self::built_core(host, level, click.pos)?
        };
        fluid_util::interact_with_fluid_handler(host, player, click.hand, level, core, None)
            .then_some(InteractionResult::Success)
    }

    /// `useWithoutItem`: a built part opens its core's screen; a part not
    /// built yet opens nothing.
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(&*host)?;
        if is_core_at(&*host, level, click.pos) {
            return None;
        }
        let Some(core) = Self::built_core(host, level, click.pos) else {
            return Some(InteractionResult::Pass);
        };
        let entity = host.block_entity(level, core)?;
        let _ = player.open_menu(host, entity);
        Some(InteractionResult::Success)
    }
}

/// `ReactorMenu`'s slots take what `canInsert` lets in.
struct ReactorSlots;

#[mod_api::horizon_part]
impl mod_api::MenuPart for ReactorSlots {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        if !can_insert(host, event.slot as usize, event.stack) {
            event.may_place = false;
        }
    }
}

// ---------------------------------------------------------------------------
// The item
// ---------------------------------------------------------------------------

/// `ReactorItem.place`: 36 of it in the inventory (not in creative), a free
/// 3×4×3 and no one standing in it, or nothing is placed.
struct ReactorItem {
    tier: usize,
}

fn count_in_inventory(host: &dyn Host, player: mod_api::PlayerRef, item: ItemKey) -> u32 {
    player
        .inventory(host)
        .unwrap_or_default()
        .iter()
        .filter(|s| s.item() == item)
        .map(ItemStack::count)
        .sum()
}

/// `BlockPlaceContext.getClickedPos`: the clicked block when it can be
/// replaced, else the one against the clicked face.
fn placed_at(host: &dyn Host, level: LevelRef, pos: [i32; 3], face: [i32; 3]) -> [i32; 3] {
    let replaceable = level
        .block_state(host, pos)
        .and_then(|s| mod_api::HostBlockStates::block_states(host).replaceable(s))
        .unwrap_or(false);
    if replaceable { pos } else { add(pos, face) }
}

fn area(pos: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    (-1..=1).flat_map(move |x| (0..=3).flat_map(move |y| (-1..=1).map(move |z| add(pos, [x, y, z]))))
}

fn area_free(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let states = mod_api::HostBlockStates::block_states(host);
    area(pos).all(|p| level.block_state(host, p).and_then(|s| states.replaceable(s)).unwrap_or(false))
}

#[mod_api::horizon_part]
impl mod_api::ItemPart for ReactorItem {
    fn use_on(&self, side: mod_api::HostSide, event: &mut mod_api::UseOnEvent<'_>) -> Option<InteractionResult> {
        let mod_api::HostSide::Server(host) = side else {
            return None;
        };
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let creative = player.is_creative(&*host).unwrap_or(false);
        let item = event.stack.item();
        let have: u32 = player
            .inventory_slots(&*host)
            .unwrap_or_default()
            .iter()
            .filter(|(_, s)| s.item() == item)
            .map(|(_, s)| s.count())
            .sum();
        if have < BLOCKS_NEEDED && !creative {
            let missing = mod_api::Text::literal(format!("§e{}§c", BLOCKS_NEEDED - have));
            let mut red = mod_api::text::TextStyle::default();
            red.color = Some("red".to_owned());
            let text = mod_api::Text::translate("chat.powah.not.enough.blocks", vec![missing]).with_style(red);
            let _ = player.action_bar(host, text);
            return Some(InteractionResult::Fail);
        }
        let pos = placed_at(&*host, level, event.pos, event.face);
        if !area_free(&*host, level, pos) {
            return Some(InteractionResult::Fail);
        }
        let min = [f64::from(pos[0]) - 1.0, f64::from(pos[1]) - 3.0, f64::from(pos[2]) - 1.0];
        let max = [f64::from(pos[0]) + 2.0, f64::from(pos[1]) + 4.0, f64::from(pos[2]) + 2.0];
        let living = level
            .entities_in(&*host, min, max)
            .unwrap_or_default()
            .into_iter()
            .any(|e| host.living(e).is_some());
        if living {
            return Some(InteractionResult::Fail);
        }
        None
    }

    /// `ReactorBlock.additionalEnergyInfo`.
    fn tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::TooltipEvent<'_>) {
        let factor = screen::tr(host, "info.powah.generation.factor", "Generation Factor");
        let per_tick = screen::tr(host, "info.lollipop.fe.pet.tick", "%s FE/t")
            .replacen("%s", &screen::num_format(REACTOR_PRODUCTION.get(self.tier)), 1);
        event.lines.push((mod_api::Text::literal(format!("§7{factor}: §8{per_tick}")), u32::MAX));
    }
}

/// After the core went down: the 35 other blocks come out of the inventory
/// (the held stack first, as `ReactorItem.place` takes them), and the core
/// queues its parts in a shuffled order (`onPlaced`, `Builder.shuffle`).
fn after_place(host: &mut dyn ServerHost, event: &mod_api::OnBlockPlacedByEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let item = event.stack.item();
    if let Some(player) = event.placer
        && !player.is_creative(&*host).unwrap_or(false)
    {
        take_blocks(host, player, item, BLOCKS_NEEDED - 1);
    }
    let mut queue = parts_of(event.pos);
    let seed = level.game_time(&*host).unwrap_or(0) as u64
        ^ (event.pos[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (event.pos[1] as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (event.pos[2] as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
    shuffle(&mut queue, seed);
    if let Some(entity) = host.block_entity(level, event.pos) {
        let mut patch = Tag::Compound(Compound::new());
        put_queue(&mut patch, &queue);
        if let Tag::Compound(patch) = patch {
            let _ = entity.merge_data(host, patch);
        }
    }
}

/// Takes `count` of `item` out: the held stack first (the game takes one
/// more from it, for the block placed), then slot by slot.
fn take_blocks(host: &mut dyn ServerHost, player: mod_api::PlayerRef, item: ItemKey, count: u32) {
    let slots = player.inventory_slots(&*host).unwrap_or_default();
    let selected = player.selected_slot(&*host).map(|s| s as u32);
    let held = selected
        .filter(|s| slots.iter().any(|(i, st)| i == s && st.item() == item))
        .or_else(|| slots.iter().any(|(i, st)| *i == 40 && st.item() == item).then_some(40));
    let mut left = count;
    let mut order: Vec<&(u32, ItemStack)> = slots.iter().filter(|(_, s)| s.item() == item).collect();
    order.sort_by_key(|(i, _)| (Some(*i) != held, *i));
    for (slot, stack) in order {
        if left == 0 {
            break;
        }
        // The held stack keeps one for the game to take.
        let spare = if Some(*slot) == held { stack.count().saturating_sub(1) } else { stack.count() };
        let took = spare.min(left);
        if took == 0 {
            continue;
        }
        left -= took;
        let rest = stack.count() - took;
        if rest == 0 {
            let _ = player.set_inventory_slot(host, *slot, None);
        } else {
            let mut stack = stack.clone();
            if stack.set_count(rest).is_ok() {
                let _ = player.update_inventory_slot(host, *slot, stack);
            }
        }
    }
}

/// `Collections.shuffle`, with a small xorshift.
fn shuffle(list: &mut [[i32; 3]], seed: u64) {
    let mut state = seed | 1;
    for i in (1..list.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state % (i as u64 + 1)) as usize;
        list.swap(i, j);
    }
}

/// A broken core drops the blocks it had not placed yet
/// (`Builder.demolish`'s `queue.size()`).
pub(crate) fn core_drops(host: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) {
    let Some(state) = host.state_string(event.state) else {
        return;
    };
    let block = state.split('[').next().unwrap_or_default();
    let Some(tier) = is_reactor(block).then(|| tier_of(block)).flatten() else {
        return;
    };
    if host.state_property(event.state, "core") != Some("true") {
        return;
    }
    let Some(saved) = event.block_entity.and_then(|e| host.block_entity_data(e)) else {
        return;
    };
    let queued = read_queue(&Tag::Compound(saved)).len() as u32;
    if queued == 0 {
        return;
    }
    let Some((_, item)) = keys(tier) else {
        return;
    };
    if let Some(stack) = ItemStack::new(item, queued) {
        let p = event.pos;
        let at = [f64::from(p.x) + 0.5, f64::from(p.y) + 0.5, f64::from(p.z) + 0.5];
        event.drops.push(mod_api::ItemDrop::new(stack, at, [0.0; 3], 10));
    }
}

/// A part keeps nothing in its item; the core keeps its energy but not its
/// water (`keepFluid`).
pub(crate) fn is_reactor(block: &str) -> bool {
    block.starts_with("powah:reactor_")
}

// ---------------------------------------------------------------------------
// The block entity
// ---------------------------------------------------------------------------

struct ReactorPart {
    tier: usize,
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for ReactorPart {}

impl ReactorPart {
    /// A part: when its core is gone, the reactor comes down.
    fn tick_part(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let saved = Tag::Compound(event.entity.nbt.clone());
        let Some(core) = saved.get(CORE_POS).and_then(read_pos) else {
            return;
        };
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let Some((block, _)) = keys(self.tier) else {
            return;
        };
        let here = level.block(&*host, core);
        let gone = match here {
            None => false,
            Some(b) => b != block || !is_core_at(&*host, level, core),
        };
        if gone {
            demolish_from_part(host, level, self.tier, core);
        }
    }

    /// `postTick`.
    fn tick_core(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let tier = self.tier;
        let spec = spec(tier);
        let pos = event.pos;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let Some((block, _)) = keys(tier) else {
            return;
        };
        ensure_slot_rules(&*host);
        let e = &mut *event.entity;
        if e.items.len() != SLOTS {
            e.items.resize(SLOTS, None);
        }
        let before_items = e.items.clone();
        let mut saved = Tag::Compound(e.nbt.clone());
        let original = saved.clone();
        if saved.get(machine::SIDES_KEY).is_none() {
            let sides = machine::sides(&saved, &spec);
            machine::put_sides(&mut saved, sides);
        }
        let mut energy = machine::energy(&saved, &spec);

        let built = flag(&saved, BUILT);
        let queue = read_queue(&saved);
        if part_missing(&*host, level, block, pos, &queue) {
            demolish(host, level, tier, pos, &queue);
            return;
        }
        if !built {
            if let Build::Demolished = build(host, level, tier, pos, &mut saved) {
                return;
            }
        } else {
            let ticks = level.game_time(&*host).unwrap_or(0);
            energy = self.run(host, level, pos, &spec, &mut e.items, &mut saved, energy, ticks);
        }
        machine::put(&mut saved, machine::ENERGY_KEY, Tag::Long(energy));
        // `sync()`: clients draw from built, the fuel and running.
        if look(&saved) != look(&original) {
            host.block_entity_sync(pos);
        }

        let data = data(&saved, &spec, energy);
        let changed = saved != original || e.items != before_items || e.data != data;
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
        e.data = data;
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    /// The built core's tick: charge, burn, push. Returns the energy.
    #[allow(clippy::too_many_arguments)]
    fn run(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        pos: [i32; 3],
        spec: &Spec,
        items: &mut [Option<ItemStack>],
        saved: &mut Tag,
        mut energy: i64,
        ticks: i64,
    ) -> i64 {
        let tier = self.tier;
        // `chargeItems(1)`: slot 0.
        energy -= machine::charge_items(host, items, CHARGE_SLOT..CHARGE_SLOT + 1, spec.transfer, energy);
        let mut t = read_tickers(saved);
        let running = flag(saved, RUNNING);
        let mut generate = flag_or(saved, GENERATE, true);
        let mut base_temp = machine::int(saved, BASE_TEMP);
        let mut carbon_temp = machine::int(saved, CARBON_TEMP);
        let mut redstone_temp = machine::int(saved, REDSTONE_TEMP);
        let mut solid_temp = machine::int(saved, SOLID_COOLANT_TEMP);
        let water = tank::amount(saved, WATER).min(TANK);
        let mut now_running = false;

        if machine::check_redstone(&*host, level, pos, machine::redstone_mode(saved)) && generate {
            let full = energy > 0 && energy >= spec.capacity;
            let generating = !full && !t[FUEL].is_empty();

            // `processFuel`.
            if let Some(stack) = items[FUEL_SLOT].clone()
                && let Some((amount, temperature)) = reactor_fuel(&stack.item().id(&*host))
                && (t[FUEL].is_empty() || t[FUEL].ticks + amount <= t[FUEL].max)
            {
                t[FUEL].add(amount);
                base_temp = temperature;
                items[FUEL_SLOT] = stack.shrink(1);
            }
            if t[FUEL].is_empty() {
                base_temp = 0;
            }

            // `processCarbon`.
            if t[CARBON].is_empty()
                && let Some(stack) = items[CARBON_SLOT].clone()
            {
                let burn = host.item_burn_time(stack.item()).unwrap_or(0);
                if burn > 0 {
                    t[CARBON].set_all(f64::from(burn));
                    carbon_temp = 180;
                    items[CARBON_SLOT] = stack.shrink(1);
                }
            }
            if !t[CARBON].is_empty() {
                if generating {
                    t[CARBON].back();
                    if t[CARBON].is_empty() {
                        t[CARBON].max = 0.0;
                    }
                }
            } else {
                carbon_temp = 0;
            }

            // `processRedstone`: the slot is taken from (and the heat set)
            // whatever it holds, as upstream's.
            if t[REDSTONE].is_empty() {
                if let Some(stack) = items[REDSTONE_SLOT].clone() {
                    if is_redstone_dust(&*host, stack.item()) {
                        t[REDSTONE].set_all(18.0);
                    } else if is_redstone_block(&*host, stack.item()) {
                        t[REDSTONE].set_all(162.0);
                    }
                    items[REDSTONE_SLOT] = stack.shrink(1);
                }
                redstone_temp = 120;
            }
            if !t[REDSTONE].is_empty() {
                if generating && ticks % 40 == 0 {
                    t[REDSTONE].back();
                    if t[REDSTONE].is_empty() {
                        t[REDSTONE].max = 0.0;
                    }
                }
            } else {
                redstone_temp = 0;
            }

            // `processTemperature`.
            if t[SOLID_COOLANT].is_empty()
                && let Some(stack) = items[COOLANT_SLOT].clone()
                && let Some((amount, temperature)) = solid_coolant(&stack.item().id(&*host))
            {
                t[SOLID_COOLANT].set_all(amount);
                solid_temp = temperature;
                items[COOLANT_SLOT] = stack.shrink(1);
            }
            if !t[SOLID_COOLANT].is_empty() {
                if water > 0 && generating && ticks % 40 == 0 {
                    t[SOLID_COOLANT].back();
                    if t[SOLID_COOLANT].is_empty() {
                        t[SOLID_COOLANT].max = 0.0;
                    }
                }
            } else {
                solid_temp = 0;
            }
            let mut target = f64::from(base_temp + carbon_temp + redstone_temp).min(t[TEMP].max);
            if water > 0 {
                let coldness = -WATER_TEMPERATURE;
                target /= f64::from((coldness + solid_temp).abs() + 1);
            }
            if t[TEMP].ticks < target {
                t[TEMP].onward();
            }
            let every = if water == 0 {
                5
            } else if t[SOLID_COOLANT].is_empty() {
                3
            } else {
                1
            };
            if ticks % every == 0 && t[TEMP].ticks > target {
                t[TEMP].back();
            }

            if generating {
                let used = consumption(&t, running, tier);
                t[FUEL].back_by(used);
                let made = production(&t, REACTOR_PRODUCTION.get(tier)) as i64;
                energy += (spec.capacity - energy).min(made.max(0));
                now_running = true;
            }
        }

        // `checkGenMode`.
        if flag(saved, GEN_MODE) {
            if energy > 0 && energy >= spec.capacity {
                generate = false;
            } else if spec.capacity > 0 && (energy as f64 / spec.capacity as f64 * 100.0) as i64 <= 70 {
                generate = true;
            }
        }

        // Out on every side that extracts, past the reactor: two blocks out on
        // the sides, four up, one down.
        let sides = machine::sides(saved, spec);
        for dir in Direction::ALL {
            let amount = spec.transfer.min(energy);
            if amount <= 0 {
                break;
            }
            if !machine::can_extract(sides[machine::dir_index(dir)]) {
                continue;
            }
            let reach = match dir {
                Direction::Up => 4,
                Direction::Down => 1,
                _ => 2,
            };
            let n = dir.normal();
            let at = add(pos, [n[0] * reach, n[1] * reach, n[2] * reach]);
            let Some(target) = level.capability(host, &ENERGY, at, Some(dir.opposite())) else {
                continue;
            };
            let amount = u32::try_from(amount).unwrap_or(u32::MAX);
            let went = host.transaction(|host, tx| Ok::<u32, ()>(target.insert(host, tx, amount))).unwrap_or(0);
            energy -= i64::from(went);
        }

        put_tickers(saved, &t);
        put_flag(saved, RUNNING, now_running);
        put_flag(saved, GENERATE, generate);
        machine::put(saved, BASE_TEMP, Tag::Int(base_temp));
        machine::put(saved, CARBON_TEMP, Tag::Int(carbon_temp));
        machine::put(saved, REDSTONE_TEMP, Tag::Int(redstone_temp));
        machine::put(saved, SOLID_COOLANT_TEMP, Tag::Int(solid_temp));
        energy
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ReactorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        if is_core_at(&*host, level, event.pos) {
            self.tick_core(host, event);
        } else {
            self.tick_part(host, event);
        }
    }

    /// What clients draw with: built, and the core's fuel and running.
    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let nbt = &event.entity.nbt;
        let mut tag = Compound::new();
        for key in [BUILT, "fuel_ticks", RUNNING] {
            if let Some(v) = nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    /// `canInsert` for what pipes put in the core; a part's own slots take nothing.
    fn can_place_item(&self, event: &mut mod_api::CanPlaceItemEvent<'_>) -> Option<bool> {
        if event.entity.nbt.contains_key(&CORE_POS.into()) {
            return Some(false);
        }
        let rules = SLOT_RULES.get()?;
        Some(rules.get(&event.stack.item()).is_some_and(|mask| event.slot < 8 && mask & (1 << event.slot) != 0))
    }

    fn menu_button(&self, _host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let spec = spec(self.tier);
        let e = &mut *event.entity;
        let mut saved = Tag::Compound(e.nbt.clone());
        if event.context.id == BTN_GEN_MODE {
            let on = flag(&saved, GEN_MODE);
            put_flag(&mut saved, GEN_MODE, !on);
        } else if !machine::menu_button(&mut saved, &spec, event.context.id) {
            return;
        }
        let energy = machine::energy(&saved, &spec);
        e.data = data(&saved, &spec, energy);
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
    }

    fn block_entity_render_bounding_box(
        &self,
        _: &dyn ClientHost,
        event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        // `inflate(1, 3, 1)`.
        *event.bounds = [-1.0, -3.0, -1.0, 2.0, 4.0, 2.0];
    }

    /// `ReactorRenderer`/`ReactorPartRenderer`: a block not built yet is a
    /// plain cube; the built core draws the whole 3×4×3.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        let host: &dyn Host = host;
        let nbt = Tag::Compound(event.entity.nbt.clone());
        let built = flag(&nbt, BUILT);
        let core = state_is_core(host, event.state);
        let name = TIERS[self.tier];
        let draw = &mut *event.draw;
        if !built {
            let sprite = format!("powah:block/reactor/block_{name}");
            draw_box(draw, [0.0; 3], [1.0; 3], [&sprite, &sprite, &sprite]);
            return;
        }
        if !core {
            return;
        }
        let filled = if double(&nbt, "fuel_ticks").unwrap_or(0.0) > 0.0 { "_filled" } else { "" };
        let side = format!("powah:block/reactor/side_{name}{filled}");
        let top = format!("powah:block/reactor/top_{name}{filled}");
        let bottom = format!("powah:block/reactor/bottom_{name}{filled}");
        draw_box(draw, [-1.0, 0.0, -1.0], [2.0, 4.0, 2.0], [&side, &top, &bottom]);
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: 176.0,
            height: 166.0,
            // `ReactorMenu`.
            slots: vec![compat::slot(4.0, 54.0), compat::slot(73.0, 29.0), compat::slot(31.0, 6.0), compat::slot(31.0, 52.0), compat::slot(120.0, 52.0)],
            inventory_x: 8.0,
            inventory_y: 84.0,
            own_background: true,
            own_labels: true,
            ..Screen::default()
        })
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let origin = event.origin;
        let data = event.data;
        let draw = &mut *event.draw;
        let o = |at: [f32; 2]| [origin[0] + at[0], origin[1] + at[1]];
        BG.draw(draw, origin);
        LAYOUT.draw(draw, origin, data);
        let fluid = data.get(D_FLUID).copied().unwrap_or(0).max(0) as f32;
        let [x, y, w, h] = TANK_AREA;
        screen::draw_fluid(draw, WATER_SPRITE, Some(WATER_TINT), WATER_TINT, o([x, y]), w, h, fluid / TANK as f32);
        let capacity = unpack45(data, D_CAPACITY);
        let fill = if capacity > 0 { unpack45(data, D_STORED) as f32 / capacity as f32 } else { 0.0 };
        let t = data_tickers(data);
        GAUGE.draw_scalable_h(draw, fill, o(GAUGE_AT));
        GAUGE_URN.draw_scalable_h(draw, t[FUEL].sub_sized(), o(URN_AT));
        GAUGE_CARBON.draw_scalable_h(draw, t[CARBON].sub_sized(), o(CARBON_AT));
        GAUGE_REDSTONE.draw_scalable_h(draw, t[REDSTONE].sub_sized(), o(REDSTONE_AT));
        GAUGE_COOLANT.draw_scalable_h(draw, t[SOLID_COOLANT].sub_sized(), o(COOLANT_AT));
        GAUGE_TEMP.draw_scalable_h(draw, t[TEMP].sub_sized(), o(TEMP_AT));
        GEN_MODE_BG.draw(draw, o([GEN_MODE_AT[0] - 4.0, GEN_MODE_AT[1] - 4.0]));
        let icon = if data_flag(data, 0) { GEN_MODE_ON } else { GEN_MODE_OFF };
        icon.draw(draw, o(GEN_MODE_AT));
        screen::draw_title(host, draw, origin, 176.0, event.block);
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        if hit(event.at, GEN_MODE_AT, 8.0, 8.0) {
            return Some(BTN_GEN_MODE);
        }
        LAYOUT.click(event.at)
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        if let Some(lines) = LAYOUT.tooltip(host, event.at, event.data) {
            event.lines.extend(lines);
            return;
        }
        let data = event.data;
        let at = event.at;
        let tier = tier_of(event.block).unwrap_or(0);
        let tr = |key: &str, fallback: &str| screen::tr(host, key, fallback);
        let stored_label = tr("info.lollipop.stored", "Stored");
        let gen_mode_line = || {
            let on = data_flag(data, 0);
            let state = if on { format!("§a{}", tr("info.lollipop.on", "On")) } else { format!("§c{}", tr("info.lollipop.off", "Off")) };
            format!("§7{}: {state}", tr("info.powah.gen.mode", "Auto Mode"))
        };
        let mb = |ticks: String, max: String| {
            tr("info.lollipop.mb.stored", "%s/%s mB").replacen("%s", &ticks, 1).replacen("%s", &max, 1)
        };
        let t = data_tickers(data);
        let lines = &mut event.lines;

        if hit(at, GEN_MODE_AT, 8.0, 8.0) {
            lines.push(gen_mode_line());
            for line in tr("info.powah.gen.mode.desc", "").lines() {
                lines.push(format!("§8{line}"));
            }
            return;
        }
        let [x, y, w, h] = TANK_AREA;
        if hit(at, [x, y], w, h) {
            let amount = i64::from(data.get(D_FLUID).copied().unwrap_or(0).max(0));
            let coolant = tr("info.lollipop.coolant", "Coolant");
            if amount > 0 {
                let fluid = tr("block.minecraft.water", "Water");
                let stored = tr("info.lollipop.mb.stored", "%s/%s mB")
                    .replacen("%s", &screen::add_commas(amount), 1)
                    .replacen("%s", &screen::add_commas(i64::from(TANK)), 1);
                let temperature =
                    tr("info.lollipop.temperature.c", "%s C").replacen("%s", &format!("§b{WATER_TEMPERATURE}"), 1);
                lines.push(format!("§7{coolant}: §b{fluid}"));
                lines.push(format!("§7{stored_label}: §8{stored}"));
                lines.push(format!("§7{}: §8{temperature}", tr("info.lollipop.temperature", "Temp")));
            } else {
                lines.push(format!("§7{}: §8---", tr("info.lollipop.fluid", "Fluid")));
            }
            return;
        }
        let per_tick = |v: i64| tr("info.lollipop.fe.pet.tick", "%s FE/t").replacen("%s", &screen::num_format(v), 1);
        if hit(at, GAUGE_AT, GAUGE.w, GAUGE.h) {
            let stored = tr("info.lollipop.fe.stored", "%s/%s FE")
                .replacen("%s", &screen::add_commas(unpack45(data, D_STORED)), 1)
                .replacen("%s", &screen::num_format(unpack45(data, D_CAPACITY)), 1);
            let generation = REACTOR_PRODUCTION.get(tier);
            lines.push(gen_mode_line());
            lines.push(format!("§7{stored_label}: §8{stored}"));
            lines.push(format!("§7{}: §8{}", tr("info.powah.generation.factor", "Generation Factor"), per_tick(generation)));
            lines.push(format!(
                "§7{}: §8{}",
                tr("info.lollipop.generating", "Generating"),
                per_tick(production(&t, generation) as i64)
            ));
            lines.push(format!(
                "§7{}: §8{}",
                tr("info.lollipop.max.extract", "Max Extract"),
                per_tick(unpack45(data, D_TRANSFER))
            ));
        } else if hit(at, TEMP_AT, GAUGE_TEMP.w, GAUGE_TEMP.h) {
            lines.push(format!("§7{:.1} C", t[TEMP].ticks));
        } else if hit(at, URN_AT, GAUGE_URN.w, GAUGE_URN.h) {
            let using = tr("info.lollipop.mb.pet.tick", "%s mB/t")
                .replacen("%s", &format!("§a{:.4}", consumption(&t, data_flag(data, 1), tier)), 1);
            lines.push(format!("§a{}", tr("item.powah.uraninite", "Uraninite")));
            lines.push(format!("§7{stored_label}: §8{}", mb(format!("{:.0}", t[FUEL].ticks), format!("{:.0}", t[FUEL].max))));
            lines.push(format!("§7{}: §8{using}", tr("info.lollipop.using", "Using")));
        } else if hit(at, CARBON_AT, GAUGE_CARBON.w, GAUGE_CARBON.h) {
            lines.push(format!("§7{}", tr("info.powah.carbon", "Carbon")));
            lines.push(format!("§8{stored_label}: §8{}", mb(format!("{:.1}", t[CARBON].ticks), format!("{:.1}", t[CARBON].max))));
            lines.push(String::new());
            lines.push(format!("§3{}", tr("enchantment.minecraft.efficiency", "Efficiency")));
            lines.push(format!("§4{}", if t[CARBON].is_empty() { "+0 C" } else { "+180 C" }));
        } else if hit(at, REDSTONE_AT, GAUGE_REDSTONE.w, GAUGE_REDSTONE.h) {
            lines.push(format!("§7{}", tr("info.powah.redstone", "Redstone")));
            lines.push(format!(
                "§8{stored_label}: §8{}",
                mb(format!("{:.1}", t[REDSTONE].ticks), format!("{:.1}", t[REDSTONE].max))
            ));
            lines.push(String::new());
            lines.push(format!("§3{}", tr("info.powah.production", "+ Production")));
            lines.push(format!("§4{}", tr("info.powah.fuel.consumption", "+ Fuel Consumption")));
            lines.push(format!("§4{}", if t[REDSTONE].is_empty() { "+0 C" } else { "+120 C" }));
        } else if hit(at, COOLANT_AT, GAUGE_COOLANT.w, GAUGE_COOLANT.h) {
            lines.push(format!("§7{}", tr("info.powah.solid.coolant", "Solid Coolant")));
            lines.push(format!(
                "§8{stored_label}: §8{}",
                mb(format!("{:.1}", t[SOLID_COOLANT].ticks), format!("{:.1}", t[SOLID_COOLANT].max))
            ));
            let temp = data.get(D_SOLID_TEMP).copied().unwrap_or(1000) - 1000;
            lines.push(format!("§b{temp} C"));
        }
    }
}

/// What a client draws the core from.
fn look(saved: &Tag) -> (bool, bool, bool) {
    (flag(saved, BUILT), double(saved, "fuel_ticks").unwrap_or(0.0) > 0.0, flag(saved, RUNNING))
}

fn hit(at: [f32; 2], from: [f32; 2], w: f32, h: f32) -> bool {
    at[0] >= from[0] && at[1] >= from[1] && at[0] < from[0] + w && at[1] < from[1] + h
}

/// A box from `min` to `max` (blocks, from the block's corner), its sides,
/// top and bottom each one sprite stretched over the face, seen from both
/// sides.
fn draw_box(draw: &mut dyn mod_api::BlockEntityDrawContext, min: [f32; 3], max: [f32; 3], sprites: [&str; 3]) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let [side, top, bottom] = sprites;
    let uv = [0.0, 0.0, 16.0, 16.0];
    let faces: [(&str, [[f32; 3]; 4]); 6] = [
        // north, south, west, east: top left, bottom left, bottom right, top right from outside.
        (side, [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]]),
        (side, [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]]),
        (side, [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]]),
        (side, [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]]),
        (top, [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]]),
        (bottom, [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]]),
    ];
    for (sprite, [a, b, c, d]) in faces {
        draw.quad(sprite, [a, b, c, d], uv, 0xFF_FFFF);
    }
}

// ---------------------------------------------------------------------------
// The placement overlay
// ---------------------------------------------------------------------------

/// `ReactorOverlayHandler`: holding a reactor and looking at where it would
/// go, the 3×3 it needs is outlined on the ground, green when it fits and
/// red when it doesn't.
pub(crate) fn draw_overlay(host: &dyn ClientHost, event: &mut mod_api::RenderLevelStageEvent<'_>) {
    if event.stage != mod_api::RenderLevelStage::AfterTranslucentBlocks {
        return;
    }
    let Some(player) = host.local_player() else {
        return;
    };
    let base: &dyn Host = host;
    let Some(living) = base.living(player.entity()) else {
        return;
    };
    let Some(keys) = KEYS.get() else {
        return;
    };
    let held = [mod_api::Hand::Main, mod_api::Hand::Off]
        .into_iter()
        .filter_map(|hand| living.hand_item(base, hand))
        .find(|s| keys.iter().any(|(_, item)| *item == s.item()));
    let Some(held) = held else {
        return;
    };
    let Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) = host.crosshair_target() else {
        return;
    };
    let pos = [pos.x, pos.y, pos.z];
    let Some(level) = player.level(base) else {
        return;
    };
    let states = mod_api::HostBlockStates::block_states(base);
    let state = level.block_state(base, pos);
    let empty = level.block(base, pos).is_none_or(|b| b.id(base) == "minecraft:air");
    let replaceable = !empty && state.and_then(|s| states.replaceable(s)).unwrap_or(false);
    if empty || (!replaceable && hit.face != [0, 1, 0]) {
        return;
    }
    let pos = if replaceable { pos } else { add(pos, hit.face) };
    let enough = count_in_inventory(base, player, held.item()) >= BLOCKS_NEEDED || player.is_creative(base).unwrap_or(false);
    let fits = enough && area_free(base, level, pos) && {
        let min = [f64::from(pos[0]) - 1.0, f64::from(pos[1]) - 3.0, f64::from(pos[2]) - 1.0];
        let max = [f64::from(pos[0]) + 2.0, f64::from(pos[1]) + 4.0, f64::from(pos[2]) + 2.0];
        !level.entities_in(base, min, max).unwrap_or_default().into_iter().any(|e| base.living(e).is_some())
    };
    let color = if fits { 0xFF75_E096 } else { 0xFFCF_040E };
    let y = f64::from(pos[1]) + 0.001;
    let square = |x0: f64, z0: f64, size: f64| {
        let c = [[x0, y, z0], [x0 + size, y, z0], [x0 + size, y, z0 + size], [x0, y, z0 + size]];
        (0..4).map(move |i| mod_api::WorldLine::new(c[i], c[(i + 1) % 4], color, 2.0, mod_api::WorldDepth::Tested))
    };
    let x = f64::from(pos[0]);
    let z = f64::from(pos[2]);
    let lines: Vec<mod_api::WorldLine> = square(x - 1.0, z - 1.0, 3.0).chain(square(x, z, 1.0)).collect();
    let _ = event.draw.lines(&lines);
}
