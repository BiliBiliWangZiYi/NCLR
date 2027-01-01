//! The Sanguinary Environmental Accumulator
//! (`BlockSanguinaryEnvironmentalAccumulator`,
//! `BlockEntitySanguinaryEnvironmentalAccumulator`, `AccumulateItemTickAction`).
//!
//! The second environmental accumulator, and the one that runs on blood: its
//! two machine slots hold an item an `evilcraft:environmental_accumulator`
//! recipe takes in the level's weather, and the blood it spends comes from a
//! **virtual tank** over the eight blood tanks placed around it (upstream's
//! `tankOffsets`). The virtual tank is upstream's `VirtualTank(spreadEvenly)`:
//! its amount is the smallest non-empty child times eight, a drain is spread
//! over the children, and it has no tank of its own - the block's fluid
//! capability exposes nothing (`registerTankInventoryCapabilitiesFluid` is
//! empty).
//!
//! The rules are [`crate::runtime`]; this file reads and writes the game around
//! them. A child tank is read and written through its saved `fluids` list, the
//! same shape every tank in this port keeps: the pin exposes no capability
//! helper to a mod, so the eight dark tanks are reached as block entities,
//! exactly as the Dark Tank's own click reaches one.

use mod_api::{
    self, BlockEntityEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockPart, ClientHost, CommandInvocation, CommandSource, Compound, Host,
    LevelRef, LevelSide, ModContainer, Screen, ScreenDrawEvent, ScreenEvent, ServerHost,
};

use crate::runtime::{
    SANGUINARY, SANGUINARY_BASE_USAGE, SANGUINARY_INPUT_SLOT, SANGUINARY_OUTPUT_SLOT,
    SANGUINARY_SLOTS, SANGUINARY_TANK_OFFSETS, SANGUINARY_TANKS, UPGRADE_SLOTS, accumulate_tick,
    accumulation_for, blood_usage, can_work, drain_shares, result_fits, virtual_amount,
};

/// The block entity type: a bare name, so the mod's namespace qualifies it.
pub const SANGUINARY_ENTITY: &str = "sanguinary_environmental_accumulator";
/// The block the type belongs to, as the declaration builder takes it.
pub const SANGUINARY_BLOCK: &str = "sanguinary_environmental_accumulator";
/// The block's full id, as `Level::block` names it.
pub const SANGUINARY_ID: &str = "evilcraft:sanguinary_environmental_accumulator";
/// The menu type the content declares
/// (`data/evilcraft/horizon/menu/sanguinary_environmental_accumulator_menu.json`).
pub const MENU: &str = "evilcraft:sanguinary_environmental_accumulator_menu";
/// The saved accumulate progress, in ticks.
const PROGRESS: &str = "progress";
/// The saved duration of the operation being run, in ticks.
const DURATION: &str = "duration";

// ---------------------------------------------------------------------------
// The declarations
// ---------------------------------------------------------------------------

/// The machine's six slots and its menu: upstream's accumulate and result slots
/// plus four upgrade slots. Faces are upstream's `ItemHandlerSlotMasked`: the
/// bottom reaches the result slot, every other side the accumulate slot; the
/// upgrade slots are the GUI's only.
pub fn container() -> ModContainer {
    let mut container = ModContainer {
        slots: SANGUINARY_SLOTS,
        menu: Some(MENU.to_owned()),
        ..ModContainer::default()
    };
    // `faces` is by `Direction` number: down, up, north, south, west, east.
    container.faces = [
        vec![SANGUINARY_OUTPUT_SLOT],
        vec![SANGUINARY_INPUT_SLOT],
        vec![SANGUINARY_INPUT_SLOT],
        vec![SANGUINARY_INPUT_SLOT],
        vec![SANGUINARY_INPUT_SLOT],
        vec![SANGUINARY_INPUT_SLOT],
    ];
    container.inputs = vec![SANGUINARY_INPUT_SLOT, SANGUINARY_OUTPUT_SLOT];
    container.outputs = vec![SANGUINARY_INPUT_SLOT, SANGUINARY_OUTPUT_SLOT];
    container
}

// ---------------------------------------------------------------------------
// The virtual tank
// ---------------------------------------------------------------------------

/// The eight children's blood, and which of them hold any: upstream's
/// `getVirtualTankChildren`, which asks each position for a fluid handler
/// holding blood. Read from each block entity's saved `fluids` list.
fn child_tanks(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
) -> ([i32; SANGUINARY_TANKS], [bool; SANGUINARY_TANKS]) {
    let mut amounts = [0; SANGUINARY_TANKS];
    let mut valid = [false; SANGUINARY_TANKS];
    for (index, offset) in SANGUINARY_TANK_OFFSETS.iter().enumerate() {
        let at = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        let Some(entity) = host.block_entity(level, at) else {
            continue;
        };
        let Some(data) = entity.data(&*host) else {
            continue;
        };
        let amount = crate::blood::read_tank_raw(&data).unwrap_or(0);
        amounts[index] = amount;
        valid[index] = amount > 0;
    }
    (amounts, valid)
}

/// Drain `amount` from the virtual tank: each child gives its share
/// ([`drain_shares`]), and a child with less gives what it has (upstream's
/// `VirtualTank.drain` returns the sum and the machine ignores it). Returns the
/// blood actually moved.
fn drain(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], amount: i32) -> i32 {
    let shares = drain_shares(amount);
    let mut drained = 0;
    for (index, offset) in SANGUINARY_TANK_OFFSETS.iter().enumerate() {
        if shares[index] <= 0 {
            continue;
        }
        let at = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        let Some(entity) = host.block_entity(level, at) else {
            continue;
        };
        let Some(data) = entity.data(&*host) else {
            continue;
        };
        let held = crate::blood::read_tank_raw(&data).unwrap_or(0);
        let take = held.min(shares[index]);
        if take <= 0 {
            continue;
        }
        let mut patch = Compound::new();
        // The capacity is the amount it held: a drain never grows a tank, so the
        // clamp cannot lose a millibucket.
        crate::blood::write_tank_with(&mut patch, held - take, held);
        if matches!(entity.merge_data(host, patch), Ok(true)) {
            drained += take;
        }
    }
    drained
}

// ---------------------------------------------------------------------------
// The Part
// ---------------------------------------------------------------------------

/// The Sanguinary Environmental Accumulator's block entity: its tick and its
/// screen. Its slots and menu come from the declarations in `Hooks::register`.
pub struct Sanguinary;

#[mod_api::horizon_part]
impl BlockPart for Sanguinary {}

#[mod_api::horizon_part]
impl BlockEntityPart for Sanguinary {
    /// The entity starts with an empty saved compound: the creation declaration
    /// owns its type, so no data is needed to make one.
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

    /// One server tick: upstream's `TickComponent` over `AccumulateItemTickAction`.
    /// The recipe is matched on the input item and the level's weather; the
    /// operation runs while the result slot can take the product, all eight tanks
    /// hold blood, and the virtual tank pays `cooldown x baseUsage`; the tick that
    /// reaches the duration puts the product in slot 1, consumes one input and
    /// drains the virtual tank.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let entity = &mut *event.entity;
        if entity.items.len() < SANGUINARY_SLOTS {
            return;
        }
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let (mut amounts, valid) = child_tanks(&mut *host, level, pos);
        let amount = virtual_amount(&amounts);
        let raining = level.is_raining(&*host).unwrap_or(false);
        let thundering = level.is_thundering(&*host).unwrap_or(false);
        let recipes = crate::accumulator::accumulations(&*host);
        let input = entity.items[SANGUINARY_INPUT_SLOT].clone();
        let recipe = {
            let host = &*host;
            input.as_ref().and_then(|stack| {
                let id = stack.item().id(host);
                let in_tag = |tag: &str, item: &str| -> Option<bool> {
                    let key = host.tags().key(&mod_api::Identifier::parse(tag).ok()?)?;
                    let item_key = host.item_key(&mod_api::Identifier::parse(item).ok()?)?;
                    host.tags().is_in_tag(item_key, key)
                };
                accumulation_for(&recipes, &id, &in_tag, raining, thundering).cloned()
            })
        };
        let mut progress = crate::blood::read_int(&entity.nbt, PROGRESS)
            .unwrap_or(0)
            .max(0) as u32;
        let mut duration = crate::blood::read_int(&entity.nbt, DURATION)
            .unwrap_or(0)
            .max(0) as u32;
        let mut completed = None;
        if let Some(recipe) = &recipe {
            duration = recipe.duration();
            let need = blood_usage(recipe.cooldown());
            let product = crate::accumulator::assemble(&*host, recipe, input.as_ref());
            let held = entity.items[SANGUINARY_OUTPUT_SLOT].as_ref();
            let held_id = held.map(|held| held.item().id(&*host));
            let held_count = held.map_or(0, |held| held.count());
            let fits = product.as_ref().is_some_and(|stack| {
                let product_id = stack.item().id(&*host);
                result_fits(
                    held_id.as_deref(),
                    held_count,
                    product_id.as_str(),
                    stack.count(),
                    host.max_stack_size(stack.item()).unwrap_or(64),
                )
            });
            let can_tick = fits && can_work(&valid) && amount >= need;
            let (next, done) = accumulate_tick(progress, duration, can_tick);
            progress = next;
            if done {
                completed = Some((recipe.clone(), need, product));
            }
        } else {
            progress = 0;
        }
        if let Some((_, need, Some(product))) = completed
            && produce(&mut entity.items, product)
        {
            if let Some(stack) = entity.items[SANGUINARY_INPUT_SLOT].take()
                && let Some(left) = stack.shrink(1)
            {
                entity.items[SANGUINARY_INPUT_SLOT] = Some(left);
            }
            if can_work(&valid) {
                drain(&mut *host, level, pos, need);
                let shares = drain_shares(need);
                for (index, share) in shares.iter().enumerate() {
                    amounts[index] = (amounts[index] - share).max(0);
                }
            }
        }
        crate::blood::write_int(&mut entity.nbt, PROGRESS, progress as i32);
        crate::blood::write_int(&mut entity.nbt, DURATION, duration as i32);
        // The menu's data slots: the virtual tank, the progress, its duration and
        // how many of the eight tanks are valid.
        let tanks = valid.iter().filter(|valid| **valid).count() as i32;
        let data = vec![
            virtual_amount(&amounts),
            progress as i32,
            duration as i32,
            tanks,
        ];
        if entity.data != data {
            entity.data = data;
        }
    }

    /// The machine's layout: the accumulate and result slots in a row, the four
    /// upgrade slots above them, the player's inventory under.
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        let mut slots = Vec::with_capacity(SANGUINARY_SLOTS);
        slots.push(Some([54.0, 36.0]));
        slots.push(Some([108.0, 36.0]));
        for column in 0..UPGRADE_SLOTS {
            slots.push(Some([8.0 + 18.0 * column as f32, 18.0]));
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

    /// The machine's readouts: the virtual tank and the operation's progress, and
    /// a line while the ring of tanks is incomplete.
    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let amount = event.data.first().copied().unwrap_or(0).max(0);
        let progress = event.data.get(1).copied().unwrap_or(0).max(0);
        let duration = event.data.get(2).copied().unwrap_or(0).max(0);
        let tanks = event.data.get(3).copied().unwrap_or(0).max(0);
        let salt = format!("{amount} mB");
        let work = format!("{progress} / {duration} t");
        event.draw.text(
            &salt,
            [event.origin[0] + 8.0, event.origin[1] + 58.0],
            0xFF40_4040,
            false,
        );
        event.draw.text(
            &work,
            [event.origin[0] + 8.0, event.origin[1] + 68.0],
            0xFF40_4040,
            false,
        );
        if tanks < SANGUINARY_TANKS as i32 {
            event.draw.text(
                &format!("Unable to work: {tanks}/{SANGUINARY_TANKS} tanks"),
                [event.origin[0] + 8.0, event.origin[1] + 78.0],
                0xFF40_4040,
                false,
            );
        }
    }
}

/// Put the product in the result slot: empty takes it, the same item grows.
fn produce(items: &mut [Option<mod_api::ItemStack>], product: mod_api::ItemStack) -> bool {
    match items[SANGUINARY_OUTPUT_SLOT].as_mut() {
        Some(held) if held.item() == product.item() => held.grow(product.count()).is_ok(),
        Some(_) => false,
        None => {
            items[SANGUINARY_OUTPUT_SLOT] = Some(product);
            true
        }
    }
}

// ---------------------------------------------------------------------------
// The harness command
// ---------------------------------------------------------------------------

/// `/evilcraft sanguinary <pos>`: the virtual tank, the ring, the operation and
/// the slots, so a scenario can read the machine without a GUI (upstream has no
/// commands in this area).
pub fn readout(host: &mut dyn ServerHost, source: &CommandSource, invocation: &CommandInvocation) {
    if !crate::blood::may_read(source.permission()) {
        crate::blood::say(
            host,
            format!(
                "evilcraft sanguinary needs an operator (permission level {})",
                crate::blood::OPERATOR_LEVEL
            ),
        );
        return;
    }
    let Some(pos) = crate::blood::block_pos(invocation) else {
        crate::blood::say(host, "usage: /evilcraft sanguinary <x> <y> <z>".to_owned());
        return;
    };
    let Some(entity) = crate::blood::our_entity(
        host,
        source,
        pos,
        SANGUINARY,
        "Sanguinary Environmental Accumulator",
    ) else {
        return;
    };
    let Some(data) = entity.data(&*host) else {
        crate::blood::say(
            host,
            format!("{pos:?} is not a Sanguinary Environmental Accumulator."),
        );
        return;
    };
    let Some(level) = crate::blood::level_of(host, source) else {
        crate::blood::say(host, "evilcraft: no level is open here.".to_owned());
        return;
    };
    let (amounts, valid) = child_tanks(&mut *host, level, pos);
    let tanks = valid.iter().filter(|valid| **valid).count();
    let amount = virtual_amount(&amounts);
    let progress = crate::blood::read_int(&data, PROGRESS).unwrap_or(0).max(0);
    let duration = crate::blood::read_int(&data, DURATION).unwrap_or(0).max(0);
    let state = if progress > 0 { "working" } else { "idle" };
    let input = stack_line(host, &entity, SANGUINARY_INPUT_SLOT);
    let output = output_line(host, &entity);
    let (raining, thundering) = (
        level.is_raining(&*host).unwrap_or(false),
        level.is_thundering(&*host).unwrap_or(false),
    );
    let weather = crate::runtime::active_weather(raining, thundering).map_or("none", |w| w.name());
    let time = level.game_time(&*host).unwrap_or(0);
    crate::blood::say(
        host,
        format!(
            "Sanguinary Environmental Accumulator {pos:?}: tank {amount} mB (min {} x {SANGUINARY_TANKS}), tanks {tanks}/{SANGUINARY_TANKS}, state {state}, progress {progress}/{duration}, in {input}, out {output}, weather {weather}, base usage {SANGUINARY_BASE_USAGE}, t={time}",
            amounts
                .iter()
                .copied()
                .filter(|amount| *amount > 0)
                .min()
                .unwrap_or(0)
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

/// The result slot, naming a weather container's carried type: `item@count type KIND`.
fn output_line(host: &mut dyn ServerHost, entity: &BlockEntityRef) -> String {
    match entity.item_slot(host, SANGUINARY_OUTPUT_SLOT as u32) {
        Ok(Some(stack)) => {
            let id = stack.item().id(host);
            match crate::accumulator::weather_container_type(&stack) {
                Some(kind) => format!("{id}@{} type {kind}", stack.count()),
                None => format!("{id}@{}", stack.count()),
            }
        }
        Ok(None) => "empty@0".to_owned(),
        Err(_) => "unknown@0".to_owned(),
    }
}
