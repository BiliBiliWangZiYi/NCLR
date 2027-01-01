//! The Spirit Furnace (`BlockSpiritFurnace`, `BlockEntitySpiritFurnace`,
//! `BoxCookTickAction`).
//!
//! Upstream's machine is a hollow cube of Dark Blood Bricks with exactly one
//! Spirit Furnace controller in its shell (`HollowCubeDetector` +
//! `MaximumBlockCountValidator(1)` + `MinimumSizeValidator(2, 2, 2)` on the inner
//! air size), holding a ten-bucket blood tank and six slots: a fluid-container
//! slot, the box of eternal closure, and four drop slots. While the cube is
//! whole and the box's captured spirit is small enough for the inner air, it
//! spends 25 mB a tick; at `(health + armor) × 10` ticks it kills the spirit -
//! upstream an in-memory entity with a fake player - and pushes its loot into
//! the drop slots.
//!
//! The port derives the cube from the world on every tick (as the Colossal
//! Blood Chest does), reads the spirit's size and health by spawning it inside
//! the cube for one tick and taking it out again, and rolls the entity's
//! `entities/<path>` loot table with it as THIS_ENTITY (`LevelRef::roll_loot`).
//! What differs from upstream is recorded in `notes.md` § Slice 30: the box's
//! spirit is a string in `minecraft:custom_data`, the box is filled by command,
//! and no fake-player killer exists at this pin.

use mod_api::{
    self, BlockEntityEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockPart, CommandInvocation, CommandSource, Component, Compound,
    EntityRef, Host, ItemStack, LevelRef, LevelSide, ModContainer, ModFluidTanks, Screen,
    ScreenDrawEvent, ScreenEvent, ServerHost, SpawnReason, Tag,
};

use crate::runtime::{
    SPIRIT_BOX_SLOT, SPIRIT_CONTAINER_SLOT, SPIRIT_DROP_SLOT, SPIRIT_DROP_SLOTS, SPIRIT_FURNACE,
    SPIRIT_INVENTORY, SPIRIT_MB_PER_TICK, SPIRIT_TANK_CAPACITY, SpiritCell, SpiritStructure,
    drop_fits, entity_size, spirit_cell, spirit_cook, spirit_fits, spirit_formed,
    spirit_inner_size, spirit_loot_table, spirit_required_ticks,
};

/// The block entity type: a bare name, so the mod's namespace qualifies it.
pub const SPIRIT_ENTITY: &str = "spirit_furnace";
/// The block the type belongs to, as the declaration builder takes it.
pub const SPIRIT_BLOCK: &str = "spirit_furnace";
/// The block's full id, as `Level::block` names it.
pub const SPIRIT_ID: &str = "evilcraft:spirit_furnace";
/// The menu type the content declares (`data/evilcraft/horizon/menu/spirit_furnace_menu.json`).
const MENU: &str = "evilcraft:spirit_furnace_menu";
/// `minecraft:custom_data`, the carrier of the box's spirit.
const CUSTOM_DATA: &str = "minecraft:custom_data";
/// The key the box's captured spirit id sits under.
const SPIRIT_KEY: &str = "spirit";
/// The saved cook progress, in ticks.
const PROGRESS: &str = "progress";
/// The saved duration of the cycle being cooked, in ticks.
const DURATION: &str = "duration";
/// The saved spirit id the duration was measured for.
const SAVED_SPIRIT: &str = "cooking_spirit";
/// The saved whole-block size of that spirit, one key per axis.
const SAVED_SIZE: [&str; 3] = ["size_x", "size_y", "size_z"];
/// The saved halt: set when the drops did not fit, cleared when a drop slot empties.
const HALT: &str = "halt";
/// The drop slot counts saved at the halt, one key per slot.
const HALTED: [&str; SPIRIT_DROP_SLOTS] = ["halt0", "halt1", "halt2", "halt3"];
/// `LivingEntity`'s armour attribute.
const ARMOR: &str = "minecraft:armor";

// ---------------------------------------------------------------------------
// The declarations
// ---------------------------------------------------------------------------

/// The machine's six slots and its menu. Faces are upstream's
/// `ItemHandlerSlotMasked`: up and down reach the drop slots, every other side
/// the box and the container slot; the four upgrade slots are the GUI's only.
pub fn container() -> ModContainer {
    let drops = (SPIRIT_DROP_SLOT..SPIRIT_DROP_SLOT + SPIRIT_DROP_SLOTS).collect::<Vec<_>>();
    let inputs = vec![SPIRIT_CONTAINER_SLOT, SPIRIT_BOX_SLOT];
    let mut container = ModContainer {
        slots: SPIRIT_INVENTORY,
        menu: Some(MENU.to_owned()),
        ..ModContainer::default()
    };
    // `faces` is by `Direction` number: down, up, north, south, west, east.
    container.faces = [
        drops.clone(),
        drops.clone(),
        inputs.clone(),
        inputs.clone(),
        inputs.clone(),
        inputs.clone(),
    ];
    container.inputs = inputs;
    container.outputs = drops;
    container
}

/// One ten-bucket tank, every face reaching it, as the other machines have.
pub fn tanks() -> ModFluidTanks {
    let all = vec![0];
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![SPIRIT_TANK_CAPACITY];
    tanks.faces = [
        all.clone(),
        all.clone(),
        all.clone(),
        all.clone(),
        all.clone(),
        all,
    ];
    tanks.inputs = Vec::new();
    tanks.outputs = vec![0];
    tanks
}

// ---------------------------------------------------------------------------
// The box's spirit
// ---------------------------------------------------------------------------

/// `minecraft:custom_data`, as a component the stack's patch is read from.
pub(crate) struct CustomData;

impl Component for CustomData {
    type Value = Compound;

    fn id(&self) -> &str {
        CUSTOM_DATA
    }

    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(data) => Some(data.clone()),
            _ => None,
        }
    }

    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

/// The mob id a box carries, or `None` for an empty box.
pub(crate) fn spirit_of(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    if stack.item().id(host) != crate::runtime::ETERNAL_CLOSURE {
        return None;
    }
    let data = stack.get(&CustomData)?;
    match crate::blood::field(&data, SPIRIT_KEY) {
        Some(Tag::String(id)) => Some(id.to_string_lossy()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The cube
// ---------------------------------------------------------------------------

/// What the block at `pos` of `level` is, as the cube detector reads it.
fn cell_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> SpiritCell {
    let id = level
        .block(host, pos)
        .map(|key| key.id(host))
        .unwrap_or_default();
    spirit_cell(&id)
}

/// The cube the controller at `pos` sits on, in the level that holds it.
fn formed_at(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<(LevelRef, SpiritStructure)> {
    for level in host.levels().list_levels() {
        let here = level
            .block(&*host, pos)
            .map(|key| key.id(&*host))
            .unwrap_or_default();
        if here != SPIRIT_FURNACE {
            continue;
        }
        return spirit_formed(pos, |cell| cell_at(&*host, level, cell)).map(|cube| (level, cube));
    }
    None
}

// ---------------------------------------------------------------------------
// The spirit, for one tick
// ---------------------------------------------------------------------------

/// Spawn the spirit inside the cube for one tick, read its whole-block size and
/// its required cook ticks, and take it out again. Upstream keeps the entity in
/// memory; the pin's closest route is a real spawn, removed in the same tick.
fn probe(
    host: &mut dyn ServerHost,
    level: LevelRef,
    cube: SpiritStructure,
    spirit: &str,
) -> Option<([i32; 3], u32)> {
    let center = cube.center();
    let pos = [
        f64::from(center[0]) + 0.5,
        f64::from(center[1]),
        f64::from(center[2]) + 0.5,
    ];
    let mob = level.spawn_mob(host, spirit, pos, SpawnReason::Triggered)?;
    let span = mob.bounding_box(&*host).map(|box_| {
        [
            box_[1][0] - box_[0][0],
            box_[1][1] - box_[0][1],
            box_[1][2] - box_[0][2],
        ]
    });
    // The same entity as a living handle (the constructor the SDK's own reads use).
    let living = mod_api::LivingRef::new(mob);
    let health = living.max_health(&*host).unwrap_or(20.0);
    let armor = living.attribute_value(&*host, ARMOR).unwrap_or(0.0) as f32;
    let ticks = spirit_required_ticks(health, armor);
    cleanup(&mut *host, mob);
    // A mob whose box the pin does not keep can never be proven to fit.
    Some((span.map(entity_size).unwrap_or([i32::MAX; 3]), ticks))
}

/// Take a probe mob out again, passengers first (a finalize may seat a jockey).
fn cleanup(host: &mut dyn ServerHost, mob: EntityRef) {
    if let Some(passengers) = mob.passengers(&*host) {
        for passenger in passengers {
            passenger.discard(host);
        }
    }
    mob.discard(host);
}

/// Roll the spirit's loot table with the spirit as THIS_ENTITY, inside the cube.
fn roll_drops(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    cube: SpiritStructure,
    spirit: &str,
) -> Vec<ItemStack> {
    let center = cube.center();
    let at = [
        f64::from(center[0]) + 0.5,
        f64::from(center[1]),
        f64::from(center[2]) + 0.5,
    ];
    let Some(mob) = level.spawn_mob(&mut *host, spirit, at, SpawnReason::Triggered) else {
        return Vec::new();
    };
    let origin = [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])];
    let table = spirit_loot_table(spirit);
    let rolled = level.roll_loot(&mut *host, &table, origin, None, Some(mob));
    cleanup(&mut *host, mob);
    rolled.ok().flatten().unwrap_or_default()
}

// ---------------------------------------------------------------------------
// The Part
// ---------------------------------------------------------------------------

/// The Spirit Furnace's block entity: its cube, its cook tick and its screen.
pub struct Furnace;

#[mod_api::horizon_part]
impl BlockPart for Furnace {}

#[mod_api::horizon_part]
impl BlockEntityPart for Furnace {
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        None
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick: empty the container slot into the tank (upstream does that
    /// whether or not the cube is whole), then cook the box while the cube is formed,
    /// the spirit fits, and the tank pays a tick.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let formed = formed_at(&mut *host, pos);
        let entity = &mut *event.entity;
        if entity.items.len() < SPIRIT_INVENTORY {
            return;
        }
        let mut tank = crate::blood::read_tank(&entity.nbt);
        if let Some(container) = entity.items[SPIRIT_CONTAINER_SLOT].take() {
            let extractor = container.item().id(&*host) == crate::runtime::EXTRACTOR;
            if extractor && !crate::runtime::one_extractor(container.count()) {
                entity.items[SPIRIT_CONTAINER_SLOT] = Some(container);
            } else {
                let (filled, keeps) = crate::runtime::drain_container(
                    tank,
                    crate::blood::extractor_blood(&container),
                );
                tank = filled;
                entity.items[SPIRIT_CONTAINER_SLOT] = Some(if extractor {
                    crate::blood::with_extractor_blood(&container, keeps)
                } else {
                    container
                });
            }
        }
        let box_stack = entity.items[SPIRIT_BOX_SLOT].clone();
        let spirit = box_stack
            .as_ref()
            .and_then(|stack| spirit_of(&*host, stack));
        let Some(spirit) = spirit else {
            crate::blood::write_int(&mut entity.nbt, PROGRESS, 0);
            crate::blood::write_int(&mut entity.nbt, HALT, 0);
            crate::blood::write_tank(&mut entity.nbt, tank);
            return;
        };
        let Some((level, cube)) = formed else {
            crate::blood::write_int(&mut entity.nbt, PROGRESS, 0);
            crate::blood::write_tank(&mut entity.nbt, tank);
            return;
        };
        // The spirit's size and cook ticks are measured once per box: spawn it,
        // read it, take it out. A different box content re-measures.
        let saved = read_string(&entity.nbt, SAVED_SPIRIT);
        let mut size = read_size(&entity.nbt);
        let mut duration = crate::blood::read_int(&entity.nbt, DURATION)
            .unwrap_or(0)
            .max(0) as u32;
        if saved.as_deref() != Some(spirit.as_str()) || size.is_none() {
            let Some((measured, ticks)) = probe(host, level, cube, &spirit) else {
                crate::blood::write_int(&mut entity.nbt, PROGRESS, 0);
                crate::blood::write_tank(&mut entity.nbt, tank);
                return;
            };
            size = Some(measured);
            duration = ticks;
            write_string(&mut entity.nbt, SAVED_SPIRIT, &spirit);
            write_size(&mut entity.nbt, measured);
            crate::blood::write_int(&mut entity.nbt, DURATION, duration as i32);
            crate::blood::write_int(&mut entity.nbt, PROGRESS, 0);
        }
        let size = size.unwrap_or([0; 3]);
        let inner = spirit_inner_size(cube.size);
        let fits = spirit_fits(inner, size);
        // A halted furnace waits for a drop slot to lose something.
        let mut halt = crate::blood::read_int(&entity.nbt, HALT).unwrap_or(0) != 0;
        if halt {
            let changed = (0..SPIRIT_DROP_SLOTS).any(|index| {
                let count = entity.items[SPIRIT_DROP_SLOT + index]
                    .as_ref()
                    .map_or(0, ItemStack::count);
                let saved = crate::blood::read_int(&entity.nbt, HALTED[index])
                    .unwrap_or(0)
                    .max(0);
                i32::try_from(count).unwrap_or(i32::MAX) < saved
            });
            if changed {
                halt = false;
                crate::blood::write_int(&mut entity.nbt, HALT, 0);
            }
        }
        let room = (0..SPIRIT_DROP_SLOTS).any(|index| {
            entity.items[SPIRIT_DROP_SLOT + index]
                .as_ref()
                .is_none_or(|held| held.count() < host.max_stack_size(held.item()).unwrap_or(64))
        });
        let mut progress = crate::blood::read_int(&entity.nbt, PROGRESS)
            .unwrap_or(0)
            .max(0) as u32;
        let can_tick = fits && !halt && room && tank >= SPIRIT_MB_PER_TICK;
        let (next, done) = spirit_cook(progress, duration, can_tick);
        progress = next;
        if done {
            if can_tick {
                tank -= SPIRIT_MB_PER_TICK;
            }
            let drops = roll_drops(host, level, pos, cube, &spirit);
            let mut placed = true;
            for drop in drops {
                placed &= place_drop(&mut *host, &mut entity.items, drop);
            }
            progress = 0;
            if !placed {
                crate::blood::write_int(&mut entity.nbt, HALT, 1);
                for (index, key) in HALTED.iter().enumerate() {
                    let count = entity.items[SPIRIT_DROP_SLOT + index]
                        .as_ref()
                        .map_or(0, ItemStack::count);
                    crate::blood::write_int(
                        &mut entity.nbt,
                        key,
                        i32::try_from(count).unwrap_or(i32::MAX),
                    );
                }
            }
        } else if can_tick {
            tank -= SPIRIT_MB_PER_TICK;
        }
        crate::blood::write_int(&mut entity.nbt, PROGRESS, progress as i32);
        crate::blood::write_tank(&mut entity.nbt, tank);
        let data = vec![
            tank,
            progress as i32,
            i32::try_from(duration).unwrap_or(i32::MAX),
        ];
        if entity.data != data {
            entity.data = data;
        }
    }

    /// The machine's layout: the container slot, the box, the four drop slots, the
    /// four upgrade slots, the player's inventory under.
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        let mut slots = Vec::with_capacity(SPIRIT_INVENTORY);
        slots.push(Some([8.0, 36.0]));
        slots.push(Some([79.0, 36.0]));
        for row in 0..2 {
            for column in 0..2 {
                slots.push(Some([
                    134.0 + 18.0 * column as f32,
                    28.0 + 18.0 * row as f32,
                ]));
            }
        }
        for column in 0..crate::runtime::UPGRADE_SLOTS {
            slots.push(Some([8.0 + 18.0 * column as f32, 62.0]));
        }
        Some(Screen {
            width: 176.0,
            height: 166.0,
            slots: crate::blood::screen_slots(slots),
            inventory_y: 84.0,
            inventory_x: 8.0,
            own_labels: false,
            own_background: false,
            ..Screen::default()
        })
    }

    /// The machine's readouts: the tank and the cycle's progress.
    fn screen_draw(&self, _host: &dyn mod_api::ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let tank = event.data.first().copied().unwrap_or(0).max(0);
        let progress = event.data.get(1).copied().unwrap_or(0).max(0);
        let duration = event.data.get(2).copied().unwrap_or(0).max(0);
        event.draw.text(
            &format!("{tank} / {SPIRIT_TANK_CAPACITY} mB"),
            [event.origin[0] + 8.0, event.origin[1] + 50.0],
            0xFF40_4040,
            false,
        );
        event.draw.text(
            &format!("{progress} / {duration} t"),
            [event.origin[0] + 62.0, event.origin[1] + 50.0],
            0xFF40_4040,
            false,
        );
    }
}

/// Put one drop into the first drop slot that takes it; false when none does.
fn place_drop(host: &mut dyn ServerHost, items: &mut [Option<ItemStack>], drop: ItemStack) -> bool {
    let id = drop.item().id(&*host);
    let count = drop.count();
    let max = host.max_stack_size(drop.item()).unwrap_or(64);
    let drops = items
        .iter_mut()
        .skip(SPIRIT_DROP_SLOT)
        .take(SPIRIT_DROP_SLOTS);
    for slot in drops {
        match slot {
            Some(held) => {
                let held_id = held.item().id(&*host);
                if drop_fits(
                    Some(held_id.as_str()),
                    held.count(),
                    id.as_str(),
                    count,
                    max,
                ) {
                    return held.grow(count).is_ok();
                }
            }
            empty => {
                *empty = Some(drop);
                return true;
            }
        }
    }
    false
}

/// A saved string field.
fn read_string(nbt: &Compound, key: &str) -> Option<String> {
    match crate::blood::field(nbt, key) {
        Some(Tag::String(value)) => Some(value.to_string_lossy()),
        _ => None,
    }
}

/// Write a string field.
fn write_string(nbt: &mut Compound, key: &str, value: &str) {
    nbt.insert(key.into(), Tag::String(value.into()));
}

/// The saved whole-block entity size, or `None` when any axis is missing.
fn read_size(nbt: &Compound) -> Option<[i32; 3]> {
    let axis = |key: &str| crate::blood::read_int(nbt, key);
    Some([
        axis(SAVED_SIZE[0])?,
        axis(SAVED_SIZE[1])?,
        axis(SAVED_SIZE[2])?,
    ])
}

/// Save the entity size, one int per axis.
fn write_size(nbt: &mut Compound, size: [i32; 3]) {
    for (index, key) in SAVED_SIZE.iter().enumerate() {
        crate::blood::write_int(nbt, key, size[index]);
    }
}

// ---------------------------------------------------------------------------
// The harness command
// ---------------------------------------------------------------------------

/// `/evilcraft furnace <pos>`: the cube, the tank, the cycle and the slots, so a
/// scenario can read the machine without a GUI (upstream has no command here).
pub fn readout(host: &mut dyn ServerHost, source: &CommandSource, invocation: &CommandInvocation) {
    if !crate::blood::may_read(source.permission()) {
        crate::blood::say(
            host,
            format!(
                "evilcraft furnace needs an operator (permission level {})",
                crate::blood::OPERATOR_LEVEL
            ),
        );
        return;
    }
    let Some(pos) = crate::blood::block_pos(invocation) else {
        crate::blood::say(host, "usage: /evilcraft furnace <x> <y> <z>".to_owned());
        return;
    };
    let Some(entity) = crate::blood::our_entity(host, source, pos, SPIRIT_ID, "Spirit Furnace")
    else {
        return;
    };
    let Some(data) = entity.data(&*host) else {
        crate::blood::say(host, format!("{pos:?} is not a Spirit Furnace."));
        return;
    };
    let cube = formed_at(&mut *host, pos).map(|(_, cube)| cube);
    let tank = crate::blood::read_tank(&data);
    let progress = crate::blood::read_int(&data, PROGRESS).unwrap_or(0).max(0);
    let duration = crate::blood::read_int(&data, DURATION).unwrap_or(0).max(0);
    let state = if progress > 0 { "working" } else { "idle" };
    let box_line = stack_line(host, &entity, SPIRIT_BOX_SLOT);
    let spirit = match entity.item_slot(host, SPIRIT_BOX_SLOT as u32) {
        Ok(Some(stack)) => spirit_of(&*host, &stack).unwrap_or_else(|| "none".to_owned()),
        _ => "none".to_owned(),
    };
    let size = cube.map_or([0; 3], |cube| cube.size);
    let inner = cube.map_or([0; 3], |cube| spirit_inner_size(cube.size));
    let fits = cube.is_some_and(|cube| {
        read_size(&data).is_some_and(|size| spirit_fits(spirit_inner_size(cube.size), size))
    });
    let mut drops = String::new();
    for slot in SPIRIT_DROP_SLOT..SPIRIT_DROP_SLOT + SPIRIT_DROP_SLOTS {
        if let Ok(Some(stack)) = entity.item_slot(host, slot as u32) {
            drops.push_str(&format!(
                "{slot}:{}@{} ",
                stack.item().id(&*host),
                stack.count()
            ));
        }
    }
    let time = entity
        .level(host)
        .and_then(|level| level.game_time(host))
        .unwrap_or(0);
    crate::blood::say(
        host,
        format!(
            "Spirit Furnace {pos:?}: formed={}, size {}x{}x{}, inner {}x{}x{}, tank {tank}/{SPIRIT_TANK_CAPACITY} mB, state {state}, progress {progress}/{duration}, box {box_line}, spirit {spirit}, fits={fits}, drops [{}], t={time}",
            cube.is_some(),
            size[0],
            size[1],
            size[2],
            inner[0],
            inner[1],
            inner[2],
            drops.trim_end()
        ),
    );
}

/// `item@count`, or `empty@0`.
fn stack_line(host: &mut dyn ServerHost, entity: &BlockEntityRef, slot: usize) -> String {
    match entity.item_slot(host, slot as u32) {
        Ok(Some(stack)) => format!("{}@{}", stack.item().id(host), stack.count()),
        Ok(None) => "empty@0".to_owned(),
        Err(_) => "unknown@0".to_owned(),
    }
}
