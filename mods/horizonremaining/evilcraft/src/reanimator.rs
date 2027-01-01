//! The Spirit Reanimator (`BlockSpiritReanimator`, `BlockEntitySpiritReanimator`,
//! `ReanimateTickAction`).
//!
//! Upstream's machine holds four slots - a fluid-container slot, the spirit-filled
//! Box of Eternal Closure, a vanilla egg and the output - plus four upgrade slots,
//! and a ten-bucket blood tank. While the box holds a spirit, an egg waits in its
//! slot and the output takes the egg, it spends 5 mB a tick; on the 500th tick it
//! puts the spirit's spawn egg in the output, takes the egg and clears the box.
//!
//! The pin has no entity type to spawn-egg mapping (`SpawnEggItem.byId`), so this
//! port carries one egg item, `evilcraft:spirit_spawn_egg`, whose
//! `minecraft:entity_data` names the spirit: the game's own spawn-egg use reads
//! exactly that component, so the egg still spawns the mob the box held. What
//! differs from upstream is recorded in `notes.md` § Slice 31.

use mod_api::{
    self, BlockEntityEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockPart, CommandInvocation, CommandSource, Component, Compound, Host,
    Identifier, ItemStack, LevelSide, ModContainer, ModFluidTanks, Screen, ScreenDrawEvent,
    ScreenEvent, ServerHost, Tag,
};

use crate::runtime::{
    REANIMATOR_BOX_SLOT, REANIMATOR_CONTAINER_SLOT, REANIMATOR_EGG, REANIMATOR_EGG_SLOT,
    REANIMATOR_INVENTORY, REANIMATOR_MB_PER_TICK, REANIMATOR_OUTPUT_SLOT, REANIMATOR_TANK,
    REANIMATOR_TICKS, SPIRIT_EGG, UPGRADE_SLOTS, can_reanimate, egg_fits, reanimate,
};

/// The block entity type: a bare name, so the mod's namespace qualifies it.
pub const REANIMATOR_ENTITY: &str = "spirit_reanimator";
/// The block the type belongs to, as the declaration builder takes it.
pub const REANIMATOR_BLOCK: &str = "spirit_reanimator";
/// The block's full id, as `Level::block` names it.
pub const REANIMATOR_ID: &str = "evilcraft:spirit_reanimator";
/// The menu type the content declares (`data/evilcraft/horizon/menu/spirit_reanimator_menu.json`).
const MENU: &str = "evilcraft:spirit_reanimator_menu";
/// `minecraft:custom_data`, the carrier of the box's spirit.
const CUSTOM_DATA: &str = "minecraft:custom_data";
/// `minecraft:entity_data`, the carrier of the egg's spirit type.
const ENTITY_DATA: &str = "minecraft:entity_data";
/// The key the box's captured spirit id sits under.
const SPIRIT_KEY: &str = "spirit";
/// The key the egg's entity id sits under (`TypedEntityData.type`).
const ID_KEY: &str = "id";
/// The saved reanimation progress, in ticks.
const PROGRESS: &str = "progress";

// ---------------------------------------------------------------------------
// The declarations
// ---------------------------------------------------------------------------

/// The machine's eight slots and its menu. Faces are upstream's
/// `ItemHandlerSlotMasked`: up reaches the egg slot, down the output, every other
/// side the container and the box; the four upgrade slots are the GUI's only.
pub fn container() -> ModContainer {
    let side = vec![REANIMATOR_CONTAINER_SLOT, REANIMATOR_BOX_SLOT];
    let egg = vec![REANIMATOR_EGG_SLOT];
    let out = vec![REANIMATOR_OUTPUT_SLOT];
    let mut container = ModContainer {
        slots: REANIMATOR_INVENTORY,
        menu: Some(MENU.to_owned()),
        ..ModContainer::default()
    };
    // `faces` is by `Direction` number: down, up, north, south, west, east.
    container.faces = [
        out.clone(),
        egg.clone(),
        side.clone(),
        side.clone(),
        side.clone(),
        side,
    ];
    container.inputs = vec![
        REANIMATOR_CONTAINER_SLOT,
        REANIMATOR_BOX_SLOT,
        REANIMATOR_EGG_SLOT,
    ];
    container.outputs = out;
    container
}

/// One ten-bucket tank, every face reaching it, as the other machines have.
pub fn tanks() -> ModFluidTanks {
    let all = vec![0];
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![REANIMATOR_TANK];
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
// The components
// ---------------------------------------------------------------------------

/// `minecraft:custom_data`, as a component the box's patch is read from.
struct CustomData;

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

/// `minecraft:entity_data`, as a component the egg's patch is read and written.
struct EntityData;

impl Component for EntityData {
    type Value = Compound;

    fn id(&self) -> &str {
        ENTITY_DATA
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

/// The spirit an egg carries, or `None` for a plain or foreign egg.
fn egg_spirit(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    if stack.item().id(host) != SPIRIT_EGG {
        return None;
    }
    let data = stack.get(&EntityData)?;
    match crate::blood::field(&data, ID_KEY) {
        Some(Tag::String(id)) => Some(id.to_string_lossy()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The Part
// ---------------------------------------------------------------------------

/// The Spirit Reanimator's block entity: its tank, its egg clock and its screen.
pub struct Reanimator;

#[mod_api::horizon_part]
impl BlockPart for Reanimator {}

#[mod_api::horizon_part]
impl BlockEntityPart for Reanimator {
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

    /// One server tick: empty the container slot into the tank, then run the
    /// reanimation clock while the box holds a spirit, the egg slot an egg, the
    /// output room for the spirit's egg, and the tank pays a tick.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let entity = &mut *event.entity;
        if entity.items.len() < REANIMATOR_INVENTORY {
            return;
        }
        let mut tank = crate::blood::read_tank(&entity.nbt);
        if let Some(container) = entity.items[REANIMATOR_CONTAINER_SLOT].take() {
            let extractor = container.item().id(&*host) == crate::runtime::EXTRACTOR;
            if extractor && !crate::runtime::one_extractor(container.count()) {
                entity.items[REANIMATOR_CONTAINER_SLOT] = Some(container);
            } else {
                let (filled, keeps) = crate::runtime::drain_container(
                    tank,
                    crate::blood::extractor_blood(&container),
                );
                tank = filled;
                entity.items[REANIMATOR_CONTAINER_SLOT] = Some(if extractor {
                    crate::blood::with_extractor_blood(&container, keeps)
                } else {
                    container
                });
            }
        }
        let spirit = entity.items[REANIMATOR_BOX_SLOT]
            .as_ref()
            .and_then(|stack| crate::spirit_furnace::spirit_of(&*host, stack));
        let Some(spirit) = spirit else {
            // An empty box resets the clock (`TickComponent`: an empty slot is tick 0).
            crate::blood::write_int(&mut entity.nbt, PROGRESS, 0);
            crate::blood::write_tank(&mut entity.nbt, tank);
            return;
        };
        let egg = entity.items[REANIMATOR_EGG_SLOT]
            .as_ref()
            .is_some_and(|stack| stack.item().id(&*host) == REANIMATOR_EGG);
        let Some(egg_key) = Identifier::parse(SPIRIT_EGG)
            .ok()
            .and_then(|id| host.item_key(&id))
        else {
            crate::blood::write_tank(&mut entity.nbt, tank);
            return;
        };
        let max_stack = host.max_stack_size(egg_key).unwrap_or(64);
        let held = entity.items[REANIMATOR_OUTPUT_SLOT].as_ref().map(|stack| {
            (
                stack.item().id(&*host),
                stack.count(),
                egg_spirit(&*host, stack),
            )
        });
        let fits = egg_fits(
            held.as_ref()
                .map(|(item, count, entity)| (item.as_str(), *count, entity.as_deref())),
            &spirit,
            max_stack,
        );
        let can_tick = can_reanimate(tank, egg, Some(&spirit), fits);
        let mut progress = crate::blood::read_int(&entity.nbt, PROGRESS)
            .unwrap_or(0)
            .max(0) as u32;
        let (next, done) = reanimate(progress, can_tick);
        progress = next;
        if done {
            tank -= REANIMATOR_MB_PER_TICK;
            if place_egg(&mut entity.items, egg_key, &spirit) {
                if let Some(stack) = entity.items[REANIMATOR_EGG_SLOT].take()
                    && let Some(left) = stack.shrink(1)
                {
                    entity.items[REANIMATOR_EGG_SLOT] = Some(left);
                }
                clear_box(&mut entity.items[REANIMATOR_BOX_SLOT]);
            }
            progress = 0;
        } else if can_tick {
            tank -= REANIMATOR_MB_PER_TICK;
        }
        crate::blood::write_int(&mut entity.nbt, PROGRESS, progress as i32);
        crate::blood::write_tank(&mut entity.nbt, tank);
        let data = vec![tank, progress as i32, REANIMATOR_TICKS as i32];
        if entity.data != data {
            entity.data = data;
        }
    }

    /// The machine's layout: the container, the box, the egg and the output slots,
    /// the four upgrade slots, the player's inventory under.
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        let mut slots = Vec::with_capacity(REANIMATOR_INVENTORY);
        slots.push(Some([8.0, 36.0]));
        slots.push(Some([97.0, 22.0]));
        slots.push(Some([135.0, 22.0]));
        slots.push(Some([116.0, 52.0]));
        for column in 0..UPGRADE_SLOTS {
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

    /// The machine's readouts: the tank and the clock.
    fn screen_draw(&self, _host: &dyn mod_api::ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let tank = event.data.first().copied().unwrap_or(0).max(0);
        let progress = event.data.get(1).copied().unwrap_or(0).max(0);
        event.draw.text(
            &format!("{tank} / {REANIMATOR_TANK} mB"),
            [event.origin[0] + 8.0, event.origin[1] + 50.0],
            0xFF40_4040,
            false,
        );
        event.draw.text(
            &format!("{progress} / {REANIMATOR_TICKS} t"),
            [event.origin[0] + 62.0, event.origin[1] + 50.0],
            0xFF40_4040,
            false,
        );
    }
}

/// Put the spirit's egg into the output slot: grow a matching stack, or replace an
/// empty one. False when the slot does not take it.
fn place_egg(items: &mut [Option<ItemStack>], key: mod_api::ItemKey, spirit: &str) -> bool {
    match &mut items[REANIMATOR_OUTPUT_SLOT] {
        Some(held) => held.grow(1).is_ok(),
        empty => {
            let Some(mut stack) = ItemStack::new(key, 1) else {
                return false;
            };
            let mut data = Compound::new();
            data.insert(ID_KEY.into(), Tag::String(spirit.into()));
            if stack.set(&EntityData, data).is_err() {
                return false;
            }
            *empty = Some(stack);
            true
        }
    }
}

/// Clear the box's spirit after a revival (`BlockSpiritReanimatorConfig.clearBoxContents`):
/// remove the spirit key, and the whole `minecraft:custom_data` component once empty.
fn clear_box(slot: &mut Option<ItemStack>) {
    let Some(stack) = slot else {
        return;
    };
    let Some(mut data) = stack.get(&CustomData) else {
        return;
    };
    if crate::blood::field(&data, SPIRIT_KEY).is_none() {
        return;
    }
    let key = SPIRIT_KEY.into();
    data.remove(&key);
    if data.is_empty() {
        stack.remove(&CustomData);
    } else {
        let _ = stack.set(&CustomData, data);
    }
}

// ---------------------------------------------------------------------------
// The harness command
// ---------------------------------------------------------------------------

/// `/evilcraft reanimator <pos>`: the tank, the clock and the four slots, so a
/// scenario can read the machine without a GUI (upstream has no command here).
pub fn readout(host: &mut dyn ServerHost, source: &CommandSource, invocation: &CommandInvocation) {
    if !crate::blood::may_read(source.permission()) {
        crate::blood::say(
            host,
            format!(
                "evilcraft reanimator needs an operator (permission level {})",
                crate::blood::OPERATOR_LEVEL
            ),
        );
        return;
    }
    let Some(pos) = crate::blood::block_pos(invocation) else {
        crate::blood::say(host, "usage: /evilcraft reanimator <x> <y> <z>".to_owned());
        return;
    };
    let Some(entity) =
        crate::blood::our_entity(host, source, pos, REANIMATOR_ID, "Spirit Reanimator")
    else {
        return;
    };
    let Some(data) = entity.data(&*host) else {
        crate::blood::say(host, format!("{pos:?} is not a Spirit Reanimator."));
        return;
    };
    let tank = crate::blood::read_tank(&data);
    let progress = crate::blood::read_int(&data, PROGRESS).unwrap_or(0).max(0);
    let state = if progress > 0 { "working" } else { "idle" };
    let box_line = match entity.item_slot(host, REANIMATOR_BOX_SLOT as u32) {
        Ok(Some(stack)) => {
            crate::spirit_furnace::spirit_of(&*host, &stack).unwrap_or_else(|| "none".to_owned())
        }
        _ => "none".to_owned(),
    };
    let egg = stack_line(host, &entity, REANIMATOR_EGG_SLOT);
    let out = match entity.item_slot(host, REANIMATOR_OUTPUT_SLOT as u32) {
        Ok(Some(stack)) => match egg_spirit(&*host, &stack) {
            Some(spirit) => format!(
                "{}@{} entity {spirit}",
                stack.item().id(&*host),
                stack.count()
            ),
            None => format!("{}@{}", stack.item().id(&*host), stack.count()),
        },
        Ok(None) => "empty@0".to_owned(),
        Err(_) => "unknown@0".to_owned(),
    };
    let time = entity
        .level(host)
        .and_then(|level| level.game_time(host))
        .unwrap_or(0);
    crate::blood::say(
        host,
        format!(
            "Spirit Reanimator {pos:?}: tank {tank}/{REANIMATOR_TANK} mB, state {state}, progress {progress}/{REANIMATOR_TICKS}, box {box_line}, egg {egg}, out {out}, t={time}"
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
