//! The world, neighbour and block-entity-store adapters over the new
//! API's handles — the port of production's `HostWorld`,
//! `HostNeighbours` and `HostBlockEntities` (hooks.rs 1752–2199,
//! pin 441f49d5), with the reshapes the new API forces recorded here
//! and in BEHAVIOR2-REPORT.md:
//!
//! - Block states travel as text through the host's own serializer
//!   (`block_state_string` / `block_state_id`, vocab
//!   `src/host/block_states.rs`), the same `/setblock` forms the old
//!   `level_block_state` string carried.
//! - The old host's level-less reads (light, sound, particles) took
//!   "the level in place"; the adapter is anchored on the level the
//!   receiver is about and uses it for those dimension-less calls.
//!   Dimension-named calls resolve their level per call through
//!   `Host::level` (vocab `src/host/entities.rs:39`).
//! - Neighbour containers and tanks are the game's `ITEMS` / `FLUIDS`
//!   capabilities (`ResourceHandler`, vocab `src/content/resource.rs`,
//!   slot-indexed), replacing the old `container_slots` /
//!   `fluid_tanks` host calls. A handler reports no per-slot take
//!   permission, so `can_take` answers "holds something" — recorded.
//! - The brush seam and the menu-switch queue were pack transports;
//!   there is no core route to them, so `brush_block` /
//!   `brush_fallback` keep the trait's default `false` (noted in the
//!   report's gap list). Explosions, by contrast, gained a direct
//!   route (`LevelRef::explode`) and are applied, not queued.

use super::{convert, keys, scope};
use mod_api::HostTransaction as _;
use crate::pure::block_api_v1::Direction as PureDirection;
use crate::pure::block_entity_api_v1::{
    fluid_served_from_data, has_fluid_filler, item_served_from_data,
    FluidStack as PureFluidStack, ItemSlot,
};
use crate::pure::fluid_storage_api_v1::{BlockEntityStore, FluidStorage};
use crate::pure::item_storage_api_v1::ItemStorage;
use crate::pure::neighbour_api_v1::{NeighbourOps, NeighbourSlot, NeighbourTank};
use crate::pure::particle_api_v1::ParticleData;
use crate::pure::world_api_v1::{
    queue_block_action, queue_block_tick, ExplosionInteraction, PendingBlockAction,
    SoundSource as PureSoundSource, WorldOps,
};
use crate::pure::base::{Identifier, NbtCompound};

type BlockPos = [i32; 3];

/// The server host behind the adapter, held as the two words of the
/// trait object (the scope module's pattern).
pub struct HostWorld {
    words: [usize; 2],
    /// The level dimension-less calls read and write.
    anchor: mod_api::LevelRef,
    dimension: String,
}

impl HostWorld {
    pub fn server(host: &mut dyn mod_api::ServerHost, dimension: &str) -> Option<Self> {
        let level = host.level(dimension)?;
        // SAFETY: same fat-pointer split as `scope::server_words`;
        // the words are only rejoined while the caller's host lives.
        let words = unsafe {
            std::mem::transmute::<&mut dyn mod_api::ServerHost, [usize; 2]>(host)
        };
        Some(Self { words, anchor: level, dimension: dimension.to_owned() })
    }

    fn host(&mut self) -> &mut dyn mod_api::ServerHost {
        // SAFETY: see `server`.
        unsafe { std::mem::transmute::<[usize; 2], &mut dyn mod_api::ServerHost>(self.words) }
    }

    fn level(&mut self, dimension: &str) -> Option<mod_api::LevelRef> {
        if dimension == self.dimension {
            return Some(self.anchor);
        }
        self.host().level(dimension)
    }

    fn state_text(&mut self, level: mod_api::LevelRef, pos: BlockPos) -> Option<String> {
        let host = self.host();
        let state = level.block_state(host, pos)?;
        host.block_state_string(state)
    }
}

/// Opens the world, neighbour and block-entity scopes over one
/// adapter for the duration of `f` — the shape production's `scoped`
/// helper gave its world-carrying dispatches.
pub fn scoped_world<R>(
    host: &mut dyn mod_api::ServerHost,
    dimension: &str,
    f: impl FnOnce() -> R,
) -> Option<R> {
    let mut world = HostWorld::server(host, dimension)?;
    let mut neighbours = HostNeighbours { words: world.words, anchor: world.anchor, dimension: dimension.to_owned() };
    Some(crate::pure::world_api_v1::with_world(&mut world, || {
        crate::pure::neighbour_api_v1::with_neighbours(&mut neighbours, f)
    }))
}

/// Opens every server scope at once — current host, world,
/// neighbours, entities, player ops — the combined shape
/// production's `scoped` helper gave its world-carrying
/// dispatches. Every adapter holds only the host's pointer words,
/// so all of them are built before any scope is installed.
pub fn scoped_all<R>(
    host: &mut dyn mod_api::ServerHost,
    dimension: &str,
    f: impl FnOnce() -> R,
) -> Option<R> {
    let mut world = HostWorld::server(host, dimension)?;
    let mut neighbours = HostNeighbours { words: world.words, anchor: world.anchor, dimension: dimension.to_owned() };
    let mut entities = super::entities::HostEntities::server(host, dimension);
    let mut players = super::player_ops::HostPlayerOps::server(host);
    Some(scope::with_server_host(host, || {
        crate::pure::world_api_v1::with_world(&mut world, || {
            crate::pure::neighbour_api_v1::with_neighbours(&mut neighbours, || {
                crate::pure::entity_api_v1::with_entities(&mut entities, || {
                    crate::pure::player_api::with_ops(&mut players, f)
                })
            })
        })
    }))
}

impl WorldOps for HostWorld {
    fn block_state(&mut self, dimension: &str, pos: BlockPos) -> Option<String> {
        let level = self.level(dimension)?;
        self.state_text(level, pos)
    }

    fn light(&mut self, _dimension: &str, pos: BlockPos) -> Option<(u8, u8)> {
        let level = self.anchor;
        let host = self.host();
        Some((
            level.brightness(host, mod_api::LightLayer::Block, pos)?.clamp(0, 15) as u8,
            level.brightness(host, mod_api::LightLayer::Sky, pos)?.clamp(0, 15) as u8,
        ))
    }

    fn set_block_state(&mut self, dimension: &str, pos: BlockPos, state: &str) -> bool {
        let Some(level) = self.level(dimension) else { return false };
        let parsed = crate::pure::world_api_v1::BlockState::parse(state).ok();
        let host = self.host();
        let Some(native) = host.block_state_id(state) else { return false };
        // Production preserved the block entity when only properties
        // changed: same block → per-property writes; a different
        // block → the whole state at flags 3 (UPDATE_ALL).
        let current = level.block_state(host, pos);
        if let (Some(current), Some(parsed)) = (current, parsed.as_ref()) {
            if keys::block_id(host, current.block()) == parsed.block.to_string() {
                let mut changed = false;
                for (key, value) in &parsed.properties {
                    changed |= host.set_block_property(pos, key, value);
                }
                return changed;
            }
        }
        level
            .set_block(host, pos, native, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS)
            .unwrap_or(false)
    }

    fn play_sound(&mut self, _dimension: &str, sound: &str, at: [f64; 3], volume: f32, pitch: f32) -> bool {
        // Production's plain play_sound used the block category (4).
        self.play_sound_with_source(_dimension, sound, PureSoundSource::Block, at, volume, pitch)
    }

    fn play_sound_with_source(&mut self, _dimension: &str, sound: &str, source: PureSoundSource, at: [f64; 3], volume: f32, pitch: f32) -> bool {
        let level = self.anchor;
        let host = self.host();
        level.play_sound(host, sound, at, sound_source(source), volume, pitch)
    }

    fn random_float(&mut self, dimension: &str) -> Option<f32> {
        use horizon_core::random::RandomSource as _;
        let level = self.level(dimension)?;
        let host = self.host();
        let mut random = level.random(host)?;
        Some(random.next_float())
    }

    fn build_height(&mut self, dimension: &str) -> Option<[i32; 2]> {
        let level = self.level(dimension)?;
        let host = self.host();
        let (min_y, height) = level.height(host)?;
        Some([min_y, min_y + height])
    }

    fn logical_height(&mut self, dimension: &str) -> Option<i32> {
        let level = self.level(dimension)?;
        let host = self.host();
        level.logical_height(host)
    }

    fn block_in_tag(&mut self, block: &str, tag: &str) -> bool {
        let host = self.host();
        let Some(key) = keys::block_key(host, block) else { return false };
        host.block_in_tag(key, tag).unwrap_or(false)
    }

    fn schedule_block_tick(&mut self, dimension: &str, pos: BlockPos, block: &str, delay: i32) -> bool {
        queue_block_tick(dimension, pos, block, delay)
    }

    fn break_block(&mut self, dimension: &str, pos: BlockPos, drop: bool) -> bool {
        queue_block_action(dimension, PendingBlockAction::Break { pos, drop })
    }

    fn use_block(&mut self, dimension: &str, pos: BlockPos, face: BlockPos, hit: [f64; 3], item: Option<&str>) -> bool {
        queue_block_action(dimension, PendingBlockAction::Use { pos, face, hit, item: item.map(str::to_owned) })
    }

    fn set_block_state_queued(&mut self, dimension: &str, pos: BlockPos, state: &str) -> bool {
        queue_block_action(dimension, PendingBlockAction::SetState { pos, state: state.to_owned() })
    }

    fn block_entity_data(&mut self, dimension: &str, pos: BlockPos) -> Option<NbtCompound> {
        let level = self.level(dimension)?;
        let host = self.host();
        let entity = host.block_entity(level, pos)?;
        Some(convert::compound_to_nbt(&entity.data(host)?))
    }

    fn merge_block_entity_data(&mut self, dimension: &str, pos: BlockPos, data: &NbtCompound) -> bool {
        let Some(level) = self.level(dimension) else { return false };
        let host = self.host();
        let Some(entity) = host.block_entity(level, pos) else { return false };
        // The new merge performs the sendBlockUpdated production did
        // by hand (`BlockEntityRef::merge_data`).
        entity.merge_data(host, convert::nbt_to_compound(data)).unwrap_or(false)
    }

    fn summon_entity(&mut self, dimension: &str, kind: &str, pos: [f64; 3], nbt: &NbtCompound) -> Option<u32> {
        let host = self.host();
        host.summon(dimension, kind, pos, convert::nbt_to_compound(nbt))
    }

    fn explode(&mut self, dimension: &str, center: [f64; 3], radius: f32, fire: bool, interaction: ExplosionInteraction) -> bool {
        // Production's validation, verbatim (hooks.rs HostWorld::explode).
        if !center.iter().all(|value| value.is_finite() && value.abs() <= 30_000_000.0)
            || !radius.is_finite()
            || radius <= 0.0
            || radius > 32.0
        {
            return false;
        }
        let Some(level) = self.level(dimension) else { return false };
        let host = self.host();
        let interaction = match interaction {
            ExplosionInteraction::Keep => mod_api::ExplosionInteraction::None,
            ExplosionInteraction::Block => mod_api::ExplosionInteraction::Block,
            ExplosionInteraction::Tnt => mod_api::ExplosionInteraction::Tnt,
        };
        level.explode(host, None, center, radius, fire, interaction, mod_api::ExplosionSettings::default()).is_ok()
    }

    fn send_particles(&mut self, dimension: &str, particle: &str, data: &ParticleData, at: [f64; 3], spread: [f64; 3], speed: f64, count: i32) -> bool {
        let Some(level) = self.level(dimension) else { return false };
        let host = self.host();
        let options = match data {
            // The new `ParticleOptions` is exhaustive with no fluid
            // field or constructor (vocab `src/client/particles.rs`):
            // a fluid-sprite spawn has no representation at this pin.
            ParticleData::Fluid(_) => return false,
            ParticleData::Plain => {
                let Some(ty) = particle_key(particle) else { return false };
                mod_api::ParticleOptions::simple(ty)
            }
        };
        level.send_particles(host, &options, None, at, spread, speed, count)
    }
}

fn sound_source(source: PureSoundSource) -> mod_api::SoundSource {
    match source {
        PureSoundSource::Master => mod_api::SoundSource::Master,
        PureSoundSource::Music => mod_api::SoundSource::Music,
        PureSoundSource::Record => mod_api::SoundSource::Records,
        PureSoundSource::Weather => mod_api::SoundSource::Weather,
        PureSoundSource::Block => mod_api::SoundSource::Blocks,
        PureSoundSource::Hostile => mod_api::SoundSource::Hostile,
        PureSoundSource::Neutral => mod_api::SoundSource::Neutral,
        PureSoundSource::Player => mod_api::SoundSource::Players,
        PureSoundSource::Ambient => mod_api::SoundSource::Ambient,
        PureSoundSource::Voice => mod_api::SoundSource::Voice,
        PureSoundSource::Ui => mod_api::SoundSource::Ui,
    }
}

/// Particle keys are issued by the registrar at load time
/// (`ParticleOptions` doc, vocab `src/client/particles.rs`); there
/// is no runtime name lookup in the core API. The bridge caches the
/// keys it resolves while registering providers (see
/// `note_particle_key`, called from the registration receiver in
/// lib.rs) and answers from the cache; an unregistered name answers
/// None — the recorded reshape of the old host's call-time
/// `ParticleType::from_name` table.
static PARTICLE_KEYS: std::sync::RwLock<Option<std::collections::HashMap<String, mod_api::ParticleKey>>> =
    std::sync::RwLock::new(None);

pub fn note_particle_key(name: &str, key: mod_api::ParticleKey) {
    if let Ok(mut slot) = PARTICLE_KEYS.write() {
        slot.get_or_insert_with(Default::default).insert(name.to_owned(), key);
    }
}

fn particle_key(name: &str) -> Option<mod_api::ParticleKey> {
    let full = if name.contains(':') { name.to_owned() } else { format!("minecraft:{name}") };
    PARTICLE_KEYS.read().ok()?.as_ref()?.get(&full).copied()
}

/// The pure face as the game's direction with the same normal.
pub fn native_face(face: PureDirection) -> mod_api::Direction {
    let normal = pure_normal(face);
    mod_api::Direction::ALL
        .into_iter()
        .find(|direction| direction.normal() == normal)
        .unwrap_or(mod_api::Direction::Up)
}

fn pure_normal(face: PureDirection) -> [i32; 3] {
    match face {
        PureDirection::Down => [0, -1, 0],
        PureDirection::Up => [0, 1, 0],
        PureDirection::North => [0, 0, -1],
        PureDirection::South => [0, 0, 1],
        PureDirection::West => [-1, 0, 0],
        PureDirection::East => [1, 0, 0],
    }
}

/// The block entity store over `BlockEntityRef` — production's
/// `HostBlockEntities`. Item slots are read until the ref stops
/// answering (a mod holder's declared slots), capped like the menu
/// data read.
pub struct HostBlockEntities {
    words: [usize; 2],
    anchor: mod_api::LevelRef,
    #[allow(dead_code)]
    dimension: String,
}

impl HostBlockEntities {
    fn host(&mut self) -> &mut dyn mod_api::ServerHost {
        // SAFETY: see `HostWorld::server`.
        unsafe { std::mem::transmute::<[usize; 2], &mut dyn mod_api::ServerHost>(self.words) }
    }

    fn entity(&mut self, pos: BlockPos) -> Option<mod_api::BlockEntityRef> {
        let level = self.anchor;
        let host = self.host();
        host.block_entity(level, pos)
    }
}

/// How many item slots a store read walks before giving up.
const STORE_SLOT_CAP: u32 = 1024;

impl BlockEntityStore for HostBlockEntities {
    fn block_at(&mut self, pos: BlockPos) -> Option<String> {
        let level = self.anchor;
        let host = self.host();
        let state = level.block_state(host, pos)?;
        Some(keys::block_id(host, state.block()))
    }

    fn read(&mut self, pos: BlockPos) -> Option<(NbtCompound, Vec<Option<ItemSlot>>)> {
        let entity = self.entity(pos)?;
        let host = self.host();
        let data = convert::compound_to_nbt(&entity.data(host)?);
        let mut items = Vec::new();
        for slot in 0..STORE_SLOT_CAP {
            match entity.item_slot(host, slot) {
                Ok(stack) => items.push(stack.and_then(|stack| convert::slot_of(host, &stack))),
                Err(_) => break,
            }
        }
        Some((data, items))
    }

    fn write(&mut self, pos: BlockPos, data: NbtCompound, items: Vec<Option<ItemSlot>>) {
        let Some(entity) = self.entity(pos) else { return };
        let host = self.host();
        let _ = entity.replace_data(host, convert::nbt_to_compound(&data));
        let natives: Vec<Option<mod_api::ItemStack>> = items
            .iter()
            .map(|slot| slot.clone().and_then(|slot| convert::native_stack(host, Some(slot))))
            .collect();
        let _ = host.transaction(|host, tx| {
            for (slot, stack) in natives.iter().enumerate() {
                let _ = entity.set_item_slot(host, tx, slot as u32, stack.clone());
            }
            Ok::<(), ()>(())
        });
    }
}

/// Fluid conversion between the API's stack and the pure layer's,
/// shared with the neighbour adapter. The pure tag has no component
/// counterpart; a stack carrying components keeps them on the native
/// side only (production's `fluid_stack_of` dropped non-plain stacks
/// the same way by returning None for amount 0 only — components ride
/// the native stack in `fill`/`drain` returns below, not here).
pub fn pure_fluid_of(host: &dyn mod_api::Host, stack: &mod_api::FluidStack) -> Option<PureFluidStack> {
    if stack.amount == 0 {
        return None;
    }
    let key = stack.fluid.key()?;
    let fluid = Identifier::parse(&key.id(host)).ok()?;
    Some(PureFluidStack { fluid, amount: stack.amount, tag: None })
}

pub fn native_fluid_of(host: &dyn mod_api::Host, stack: &PureFluidStack) -> Option<mod_api::FluidStack> {
    let key = host.fluid_key(&stack.fluid.to_string())?;
    Some(mod_api::FluidStack::new(key, stack.amount))
}

/// Neighbour access over the game's capabilities — production's
/// `HostNeighbours`. Data-served blocks (their own storage hooks)
/// answer through the pure storages first, exactly as production
/// checked `item_served_from_data` / `fluid_served_from_data` before
/// the host's container calls.
pub struct HostNeighbours {
    words: [usize; 2],
    anchor: mod_api::LevelRef,
    #[allow(dead_code)]
    dimension: String,
}

impl HostNeighbours {
    fn host(&mut self) -> &mut dyn mod_api::ServerHost {
        // SAFETY: see `HostWorld::server`.
        unsafe { std::mem::transmute::<[usize; 2], &mut dyn mod_api::ServerHost>(self.words) }
    }

    fn store(&mut self) -> HostBlockEntities {
        HostBlockEntities { words: self.words, anchor: self.anchor, dimension: self.dimension.clone() }
    }

    fn block_at(&mut self, pos: BlockPos) -> Option<String> {
        let level = self.anchor;
        let host = self.host();
        let state = level.block_state(host, pos)?;
        Some(keys::block_id(host, state.block()))
    }
}

impl NeighbourOps for HostNeighbours {
    fn item_slots(&mut self, pos: BlockPos, face: PureDirection) -> Option<Vec<NeighbourSlot>> {
        let block = self.block_at(pos)?;
        if item_served_from_data(&block) {
            let mut store = self.store();
            return ItemStorage::new(&mut store).slots(pos, face);
        }
        let level = self.anchor;
        let host = self.host();
        let handler = level.capability(host, &mod_api::ITEMS, pos, Some(native_face(face)))?;
        let mut slots = Vec::new();
        for index in 0..handler.size(host) {
            let stack = handler
                .resource(host, index)
                .and_then(|resource| resource.to_stack(handler.amount(host, index)))
                .and_then(|stack| convert::slot_of(host, &stack));
            slots.push(NeighbourSlot { slot: index, stack: stack.clone(), can_take: stack.is_some() });
        }
        Some(slots)
    }

    fn extract_item(&mut self, pos: BlockPos, face: PureDirection, slot: usize, count: u32) -> Option<ItemSlot> {
        let block = self.block_at(pos)?;
        if item_served_from_data(&block) {
            let mut store = self.store();
            return ItemStorage::new(&mut store).extract(pos, face, slot, count);
        }
        let level = self.anchor;
        let host = self.host();
        let handler = level.capability(host, &mod_api::ITEMS, pos, Some(native_face(face)))?;
        let resource = handler.resource(host, slot)?;
        let taken = host.transaction(|host, tx| Ok::<u32, ()>(handler.extract(host, tx, slot, &resource, count))).unwrap_or(0);
        let stack = resource.to_stack(taken)?;
        convert::slot_of(host, &stack)
    }

    fn insert_item(&mut self, pos: BlockPos, face: PureDirection, stack: ItemSlot) -> Option<ItemSlot> {
        let block = self.block_at(pos)?;
        if item_served_from_data(&block) {
            let mut store = self.store();
            return ItemStorage::new(&mut store).insert(pos, face, stack);
        }
        let level = self.anchor;
        let host = self.host();
        let native = convert::native_stack(host, Some(stack))?;
        let resource = mod_api::ItemResource::of(&native);
        let handler = level.capability(host, &mod_api::ITEMS, pos, Some(native_face(face)))?;
        let count = native.count();
        let went = host.transaction(|host, tx| Ok::<u32, ()>(handler.insert_any(host, tx, &resource, count))).unwrap_or(0);
        if went >= count {
            None
        } else {
            resource.to_stack(count - went).and_then(|stack| convert::slot_of(host, &stack))
        }
    }

    fn fluid_tanks(&mut self, pos: BlockPos, face: PureDirection) -> Option<Vec<NeighbourTank>> {
        let block = self.block_at(pos)?;
        if fluid_served_from_data(&block) {
            let mut store = self.store();
            return FluidStorage::new(&mut store).tanks(pos);
        }
        let level = self.anchor;
        let host = self.host();
        let handler = level.capability(host, &mod_api::FLUIDS, pos, Some(native_face(face)))?;
        let mut tanks = Vec::new();
        for index in 0..handler.size(host) {
            let resource = handler.resource(host, index);
            let held = handler.amount(host, index);
            let fluid = resource.as_ref().and_then(|resource| {
                pure_fluid_of(host, &resource.to_stack(held))
            });
            let capacity = resource
                .as_ref()
                .map(|resource| handler.capacity(host, index, resource))
                .unwrap_or(0);
            tanks.push(NeighbourTank { fluid, capacity });
        }
        Some(tanks)
    }

    fn drain_fluid(&mut self, pos: BlockPos, face: PureDirection, amount: u32) -> Option<PureFluidStack> {
        // This vendored trait carries no fluid filter (production's
        // trait did): the first fluid present drains, matching the
        // trait's own doc.
        let block = self.block_at(pos)?;
        if fluid_served_from_data(&block) {
            let mut store = self.store();
            return FluidStorage::new(&mut store).drain(pos, None, amount, true);
        }
        let level = self.anchor;
        let host = self.host();
        let handler = level.capability(host, &mod_api::FLUIDS, pos, Some(native_face(face)))?;
        for index in 0..handler.size(host) {
            let Some(resource) = handler.resource(host, index) else { continue };
            if handler.amount(host, index) == 0 {
                continue;
            }
            let taken = host.transaction(|host, tx| Ok::<u32, ()>(handler.extract(host, tx, index, &resource, amount))).unwrap_or(0);
            if taken > 0 {
                return pure_fluid_of(host, &resource.to_stack(taken));
            }
        }
        None
    }

    fn fill_fluid(&mut self, pos: BlockPos, face: PureDirection, stack: &PureFluidStack, execute: bool) -> u32 {
        let Some(block) = self.block_at(pos) else { return 0 };
        if fluid_served_from_data(&block) {
            let mut store = self.store();
            return FluidStorage::new(&mut store).fill(pos, stack, execute);
        }
        if has_fluid_filler(&block) {
            return filler_takes(self, pos, stack, execute);
        }
        let level = self.anchor;
        let host = self.host();
        let Some(native) = native_fluid_of(host, stack) else { return 0 };
        let resource = mod_api::FluidResource::of(&native);
        let Some(handler) = level.capability(host, &mod_api::FLUIDS, pos, Some(native_face(face))) else {
            return 0;
        };
        if !execute {
            // Room across the handler's indices for this fluid.
            let mut room = 0u32;
            for index in 0..handler.size(host) {
                let capacity = handler.capacity(host, index, &resource);
                let held = if handler.resource(host, index).as_ref() == Some(&resource) {
                    handler.amount(host, index)
                } else if handler.amount(host, index) == 0 {
                    0
                } else {
                    capacity // a different fluid fills it: no room
                };
                room = room.saturating_add(capacity.saturating_sub(held));
            }
            return room.min(stack.amount);
        }
        host.transaction(|host, tx| Ok::<u32, ()>(handler.insert_any(host, tx, &resource, stack.amount))).unwrap_or(0)
    }

    fn block_state(&mut self, pos: BlockPos) -> Option<String> {
        let level = self.anchor;
        let host = self.host();
        let state = level.block_state(host, pos)?;
        host.block_state_string(state)
    }
}

/// Production's `filler_takes` (hooks.rs 2016): a block with its own
/// fill rule (a bucket slot in its data) takes fluid by the pure
/// rule over its saved data; `execute` writes the result back.
fn filler_takes(neighbours: &mut HostNeighbours, pos: BlockPos, stack: &PureFluidStack, execute: bool) -> u32 {
    let Some(block) = neighbours.block_at(pos) else { return 0 };
    let mut store = neighbours.store();
    let Some((mut data, mut items)) = store.read(pos) else { return 0 };
    // The registry's fill runs the block's own filler over the data;
    // simulated fills run over a clone inside, exactly as production.
    let Some(taken) = crate::pure::block_entity_api_v1::BlockEntityTypeRegistry::fill_fluid(
        &block, pos, &mut data, &mut items, stack.clone(), None, execute,
    ) else { return 0 };
    if execute && taken > 0 {
        store.write(pos, data, items);
    }
    taken
}

/// Keeps `scope` referenced for the host-words pattern shared with
/// the other adapters.
#[allow(dead_code)]
fn _scope_marker() {
    let _ = scope::server_host;
}
