//! Every pipe (`BlockGenericPipe`, `TileGenericPipe`): what it joins, where it points and the wrench.
//! What travels in it is in `pipe_items`, `pipe_liquids` and `pipe_power`.

use super::{
    is_pipe, is_wrench, label, mj, named, pipe_filters, pipe_gate, pipe_items, pipe_kit,
    pipe_liquids, pipe_power, pipe_suck,
};
use bc::Direction;
use bc::transport::connect::{Family, Material, Neighbour, Pipe};
use bc::transport::item_kinds;
use bc::transport::items::NORMAL_SPEED;
use bc::transport::liquid::CAPACITY_MB;
use mod_api::*;
use rekkit_hooks::{Entity, Game, bridge, conduit, game, power};
use std::collections::BTreeMap;
use std::sync::Mutex;

const PIPES: [&str; 22] = [
    "pipe_items_wood",
    "pipe_items_cobblestone",
    "pipe_items_stone",
    "pipe_items_iron",
    "pipe_items_gold",
    "pipe_items_diamond",
    "pipe_items_obsidian",
    "pipe_items_emerald",
    "pipe_items_void",
    "pipe_items_sandstone",
    "pipe_liquids_wood",
    "pipe_liquids_cobblestone",
    "pipe_liquids_stone",
    "pipe_liquids_iron",
    "pipe_liquids_gold",
    "pipe_liquids_emerald",
    "pipe_liquids_void",
    "pipe_liquids_sandstone",
    "pipe_power_wood",
    "pipe_power_stone",
    "pipe_power_gold",
    "pipe_structure_cobblestone",
];

/// The count of `CHANGES` a pipe last worked its joins out at, and whether it was powered then.
const SEEN: &str = "seen";
const LIT: &str = "lit";
/// On pipes that work without anything in them.
const AWAKE: &str = "awake";
/// The pipe's family, for the hooks that see only its saved data.
const FAMILY: &str = "family";

/// How often a neighbour of each place has changed: what a neighbour takes can only be asked in the
/// pipe's own tick. Two dimensions share a place's count, which costs one needless look.
static CHANGES: Mutex<BTreeMap<[i32; 3], i32>> = Mutex::new(BTreeMap::new());

fn changes(pos: [i32; 3]) -> i32 {
    let counts = CHANGES.lock();
    counts.map_or(0, |counts| counts.get(&pos).copied().unwrap_or(0))
}

pub fn register(r: &mut dyn Registrar) {
    let entity = r.block_entity_type("pipe").blocks(&PIPES).build();
    if let Err(error) = r.block_entity_part(&entity, PipeBlock) {
        log::error!("buildrust:pipe: {error:?}");
    }
    mj::receives(r, &entity);
    r.block_entity_capability(&conduit::ITEM_CONDUIT, &entity, |host, at| {
        let pipe = pipe_at(&Game::at(host, at.level), at.pos)?;
        (pipe.family == Family::Items).then(|| Box::new(Entrance(at)) as Box<_>)
    });
    r.block_entity_capability(&FLUIDS, &entity, |host, at| {
        let pipe = pipe_at(&Game::at(host, at.level), at.pos)?;
        (pipe.family == Family::Liquids).then(|| Box::new(Entrance(at)) as Box<_>)
    });
}

/// The way into an item or liquid pipe for the tubes, pipes and machines of other mods.
struct Entrance(BlockSide);

impl Entrance {
    fn from(&self) -> Option<Direction> {
        let to = self.0.side?;
        Direction::ALL
            .into_iter()
            .find(|&side| game::face(side) == to)
    }
}

/// Liquid goes in and moves on by itself; nothing is taken out of a pipe from outside.
impl ResourceHandler<FluidResource> for Entrance {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, _: &mut dyn ServerHost, _: usize) -> Option<FluidResource> {
        None
    }

    fn amount(&self, _: &mut dyn ServerHost, _: usize) -> u32 {
        0
    }

    fn capacity(&self, _: &mut dyn ServerHost, _: usize, _: &FluidResource) -> u32 {
        CAPACITY_MB
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _: &Transaction,
        _: usize,
        fluid: &FluidResource,
        amount: u32,
    ) -> u32 {
        let (Some(from), Some(key)) = (self.from(), fluid.fluid().key()) else {
            return 0;
        };
        let name = key.id(host);
        let mut game = Game::at(host, self.0.level);
        pipe_liquids::push(&mut game, self.0.pos, from, &name, amount)
    }

    fn extract(
        &self,
        _: &mut dyn ServerHost,
        _: &Transaction,
        _: usize,
        _: &FluidResource,
        _: u32,
    ) -> u32 {
        0
    }
}

impl conduit::ItemConduit for Entrance {
    fn connects_items(&self, _: &mut dyn ServerHost) -> bool {
        true
    }

    fn insert_item(&self, host: &mut dyn ServerHost, stack: ItemStack) -> bool {
        let Some(from) = self.from() else {
            return false;
        };
        let mut game = Game::at(host, self.0.level);
        let stack = bridge::stack(&game.stack(&stack));
        pipe_items::enter(&mut game, self.0.pos, from, stack, NORMAL_SPEED, None)
    }
}

pub struct PipeBlock;

/// A pipe in the world, as its tick sees it.
pub struct At {
    pub pos: [i32; 3],
    pub pipe: Pipe,
    /// The sides it is joined on, a bit a side.
    pub joined: u8,
    /// Where an iron pipe lets out and a wooden one pulls from.
    pub facing: Option<Direction>,
}

impl At {
    pub fn read(game: &Game, pos: [i32; 3]) -> Option<Self> {
        let pipe = Pipe::from_id(&game.native_block(pos))?;
        let on = |side: &Direction| {
            game.native_block_property(pos, label(*side)).as_deref() == Some("true")
        };
        let joined = Direction::ALL.iter().filter(|side| on(side));
        Some(Self {
            pos,
            pipe,
            joined: joined.fold(0, |all, side| all | side.bit()),
            facing: game
                .native_block_property(pos, "facing")
                .and_then(|name| named(&name)),
        })
    }

    pub fn joins(&self, side: Direction) -> bool {
        self.joined & side.bit() != 0
    }

    pub fn beside(&self, side: Direction) -> [i32; 3] {
        next(self.pos, side)
    }
}

pub fn next(pos: [i32; 3], side: Direction) -> [i32; 3] {
    let [x, y, z] = side.offset();
    [pos[0] + x, pos[1] + y, pos[2] + z]
}

/// The pipe on `side` of `pos`, if there is one.
pub fn pipe_at(game: &Game, pos: [i32; 3]) -> Option<Pipe> {
    Pipe::from_id(&game.native_block(pos))
}

/// `IMachine`: what the machines without an inventory or tank to look at take and give.
fn machine(block: &str) -> Option<Neighbour> {
    let (solids, liquids) = match block {
        "buildrust:quarry" | "buildrust:mining_well" | "buildrust:filler" => (true, false),
        "buildrust:builder" => (true, false),
        "buildrust:pump" => (false, true),
        "buildrust:refinery" => (true, true),
        _ => return None,
    };
    Some(Neighbour::Machine { solids, liquids })
}

/// What is on `side`, as far as a pipe of `family` cares.
fn neighbour(game: &mut Game, pos: [i32; 3], side: Direction, family: Family) -> Neighbour {
    let at = next(pos, side);
    let block = game.native_block(at);
    if let Some(pipe) = Pipe::from_id(&block) {
        return Neighbour::Pipe(pipe);
    }
    if let Some(machine) = machine(&block) {
        return machine;
    }
    let face = game::face(side.opposite());
    if family == Family::Items && conduit::item_joins(game, pos, side) {
        return Neighbour::Inventory;
    }
    match family {
        Family::Items => match game.native_container_slots(at, face) {
            Some(slots) if !slots.is_empty() => Neighbour::Inventory,
            _ => Neighbour::Other,
        },
        Family::Liquids => match game.level.capability(game.host, &FLUIDS, at, Some(face)) {
            Some(tanks) if tanks.size(game.host) > 0 => Neighbour::Tank,
            _ => Neighbour::Other,
        },
        Family::Power => match power::receiver(game, pos, side) {
            Some(_) => Neighbour::PowerReceiver,
            None => Neighbour::Other,
        },
        // It joins anything with a block entity; the kind makes no difference.
        Family::Structure => match game.host.block_entity(game.level, at) {
            Some(_) => Neighbour::Inventory,
            None => Neighbour::Other,
        },
    }
}

/// Works out the joins of the pipe and where it points, and writes both to its block.
fn join(game: &mut Game, at: &mut At, fresh: bool) {
    let before = at.joined;
    let mut beside = [Neighbour::Other; 6];
    for side in Direction::ALL {
        beside[side as usize] = neighbour(game, at.pos, side, at.pipe.family);
        let joined = at.pipe.joins(beside[side as usize], false);
        if joined != at.joins(side) {
            at.joined ^= side.bit();
            let joined = if joined { "true" } else { "false" };
            game.native_set_block_property(at.pos, label(side), joined);
        }
    }
    if at.joined != before {
        pipe_kit::shape(game, at);
    }
    if !matches!(at.pipe.family, Family::Items | Family::Liquids) {
        return;
    }
    let to = match at.pipe.material {
        Material::Wood | Material::Emerald => {
            item_kinds::keep_source(at.facing, |side| gives(at, beside[side as usize], side))
        }
        // `switchPosition` on placement: counts on from the placed metadata (down), and keeps it when no side takes.
        Material::Iron if fresh => {
            item_kinds::next_exit(Some(Direction::Down), |side| beside[side as usize]).or(at.facing)
        }
        _ => return,
    };
    point(game, at, to);
}

/// `PipeLogicWood.isInput`: joined to something it can pull out of.
fn gives(at: &At, beside: Neighbour, side: Direction) -> bool {
    at.joins(side) && !matches!(beside, Neighbour::Pipe(_))
}

fn point(game: &mut Game, at: &mut At, to: Option<Direction>) {
    if at.facing != to {
        at.facing = to;
        game.native_set_block_property(at.pos, "facing", to.map_or("none", label));
    }
}

/// The wrench on a pipe that points somewhere, and redstone on an iron one: on to the next side.
fn turn(game: &mut Game, at: &mut At) -> bool {
    if !matches!(at.pipe.family, Family::Items | Family::Liquids) {
        return false;
    }
    let mut beside = [Neighbour::Other; 6];
    for side in Direction::ALL {
        beside[side as usize] = neighbour(game, at.pos, side, at.pipe.family);
    }
    match at.pipe.material {
        Material::Wood | Material::Emerald => {
            let to =
                item_kinds::next_source(at.facing, |side| gives(at, beside[side as usize], side));
            point(game, at, to);
        }
        Material::Iron => {
            if let Some(to) = item_kinds::next_exit(at.facing, |side| beside[side as usize]) {
                point(game, at, Some(to));
            }
        }
        _ => return false,
    }
    true
}

fn is(nbt: &Compound, family: Family) -> bool {
    nbt.get(&FAMILY.into()) == Some(&Tag::Byte(family as i8))
}

fn flag(nbt: &Compound, key: &str) -> Option<bool> {
    match nbt.get(&key.into()) {
        Some(Tag::Byte(on)) => Some(*on != 0),
        _ => None,
    }
}

#[mod_api::horizon_part]
impl BlockPart for PipeBlock {
    fn neighbor_changed(&self, _: &mut dyn LevelTicksHost, event: &mut NeighborChangedEvent) {
        if let Ok(mut counts) = CHANGES.lock() {
            let BlockPos { x, y, z } = event.pos;
            *counts.entry([x, y, z]).or_default() += 1;
        }
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let held = event.click.stack?;
        let mut game = Game::new(host)?.with_player(event.click.player, Some(held));
        let id = game.item_id(held.item());
        let pos = event.click.pos;
        if is_pipe(&id) || id == pipe_kit::FACADE {
            return Some(InteractionResult::Pass);
        }
        if is_wrench(&id) {
            let mut at = At::read(&game, pos)?;
            return turn(&mut game, &mut at).then_some(InteractionResult::Success);
        }
        let done = pipe_kit::attach(&mut game, pos, &id).is_some()
            || pipe_gate::open(&mut game, event.click.player, pos);
        done.then_some(InteractionResult::Success)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let (pos, player) = (event.click.pos, event.click.player);
        let mut game = Game::new(host)?.with_player(player, event.click.stack);
        let empty = event.click.stack.is_none();
        let done = empty && game.is_sneaking() && pipe_kit::strip(&mut game, pos)
            || pipe_gate::open(&mut game, player, pos);
        done.then_some(InteractionResult::Success)
    }

    /// `BlockGenericPipe.i`: redstone wire runs up to every pipe.
    fn is_signal_source(&self, _: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        if pipe_kit::powers(level, event) {
            event.signal = 15;
        }
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for PipeBlock {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::default())
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let seen = match event.entity.nbt.get(&SEEN.into()) {
            Some(Tag::Int(seen)) => Some(*seen),
            _ => None,
        };
        let count = changes(event.pos);
        let (fresh, stale) = (seen.is_none(), seen != Some(count));
        let Some(mut game) = Game::new(host) else {
            return;
        };
        let awake = event.entity.nbt.contains_key(&AWAKE.into());
        let busy = pipe_items::busy(&event.entity.nbt) || pipe_liquids::busy(&event.entity.nbt);
        let live = pipe_kit::live(&event.entity.nbt);
        if !stale && !awake && !busy && !live {
            return;
        }
        let Some(mut at) = At::read(&game, event.pos) else {
            return;
        };
        let mut entity = Entity::new(event.entity.id().to_string(), (*event.entity).clone());
        if stale {
            join(&mut game, &mut at, fresh);
            entity.nbt.insert(SEEN.into(), Tag::Int(count));
            entity
                .nbt
                .insert(FAMILY.into(), Tag::Byte(at.pipe.family as i8));
            if at.pipe.family == Family::Power || at.pipe.material == Material::Obsidian {
                entity.nbt.insert(AWAKE.into(), Tag::Byte(1));
            }
            if at.pipe.material == Material::Iron {
                let lit = game.native_neighbor_signal(at.pos) > 0;
                if flag(&entity.nbt, LIT).is_some_and(|was| was != lit) {
                    turn(&mut game, &mut at);
                }
                entity.nbt.insert(LIT.into(), Tag::Byte(lit.into()));
            }
        }
        match at.pipe.family {
            Family::Items => pipe_items::tick(&mut game, &at, &mut entity),
            Family::Liquids => pipe_liquids::tick(&mut game, &at, &mut entity),
            Family::Power => pipe_power::tick(&mut game, &at, &mut entity),
            Family::Structure => {}
        }
        if live || stale {
            pipe_kit::tick(&mut game, &at, &mut entity);
        }
        if *entity != *event.entity {
            *event.entity = (*entity).clone();
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut sent = Compound::default();
        let nbt = &event.entity.nbt;
        if let Some(family) = nbt.get(&FAMILY.into()) {
            sent.insert(FAMILY.into(), family.clone());
        }
        if is(nbt, Family::Items) {
            pipe_items::sent(nbt, &mut sent);
            pipe_filters::sent(nbt, &mut sent);
        } else if is(nbt, Family::Liquids) {
            pipe_liquids::sent(nbt, &mut sent);
        } else if is(nbt, Family::Power) {
            pipe_power::sent(nbt, &mut sent);
        }
        pipe_kit::sent(nbt, &mut sent);
        Some(sent)
    }

    fn pre_remove_side_effects(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        let BlockPos { x, y, z } = event.pos;
        pipe_suck::forget([x, y, z]);
        if is(&event.entity.nbt, Family::Items) {
            event.drops.extend(pipe_items::drops(&event.entity.nbt));
        }
        event.drops.extend(pipe_kit::drops(&event.entity.nbt));
        pipe_kit::forget([x, y, z]);
    }

    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<Screen> {
        pipe_filters::screen(event.block)
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        pipe_filters::click(event.block, event.at)
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        pipe_filters::draw(host, event);
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let Some(mut game) = Game::new(host) else {
            return;
        };
        let pos = event.context.pos;
        let held = event.carried.as_ref();
        let held = held.map(|stack| bridge::stack(&game.stack(stack)));
        let block = game.native_block(pos);
        let count = pipe_filters::count(&block).unwrap_or(0);
        if pipe_filters::set(&mut event.entity.nbt, count, event.context.id, held) {
            game.sync(pos);
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let nbt = &event.entity.nbt;
        if is(nbt, Family::Items) {
            pipe_items::draw(host, nbt, event.draw);
        } else if is(nbt, Family::Liquids) {
            pipe_liquids::draw(nbt, event.draw);
        } else if is(nbt, Family::Power) {
            pipe_power::draw(nbt, event.draw);
        }
        pipe_kit::draw(nbt, event.draw);
    }
}
