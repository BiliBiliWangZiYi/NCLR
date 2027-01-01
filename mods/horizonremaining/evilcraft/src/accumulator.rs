//! The Environmental Accumulator (`BlockEnvironmentalAccumulator`,
//! `BlockEntityEnvironmentalAccumulator`): the weather-gated beam machine.
//!
//! Upstream's machine is a beacon-like block with **one** internal slot and no tank: while
//! idle it scans the dropped item entities in the cell above itself for a stack an
//! `evilcraft:environmental_accumulator` recipe takes in the level's current weather, lifts
//! one into its slot and carries it for the recipe's duration; when the duration runs out it
//! drops the assembled product and **changes the level's weather** to the recipe's output;
//! then a cooldown runs, and each one raises its `degradation` counter. The rules are
//! [`crate::runtime`]; this file reads and writes the game around them.
//!
//! The recipes are the mod's own data files, read back through
//! [`Host::recipes_of_type`](mod_api::Host::recipes_of_type) with the recipe type the mod
//! registers, so a data pack can add, override or remove one as upstream's `RecipeManager`
//! allows.
//!
//! The weather container's type is upstream's own data component
//! (`evilcraft:weather_container_type`). The pin has no route to register a component, so
//! the type travels inside `minecraft:custom_data` under upstream's key - the same
//! deviation the Entangled Chalice's id uses - and [`capture_patch`] states exactly what a
//! finished recipe copies.

use mod_api::{
    self, BlockEntityEvent, BlockEntityPart, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockPart, ClientHost, CommandInvocation, CommandSource, Component, Compound, EntityRef, Host,
    Identifier, ItemPart, ItemStack, LevelRef, LevelSide, ModContainer, ServerHost, Tag, Text,
    TooltipEvent,
};

use crate::runtime::{
    ACCUMULATOR_COOLDOWN, ACCUMULATOR_COOLING, ACCUMULATOR_DROP_HEIGHT, ACCUMULATOR_FINISHED,
    ACCUMULATOR_IDLE, ACCUMULATOR_MAX_DROP_HEIGHT, ACCUMULATOR_MIN_DROP_HEIGHT,
    ACCUMULATOR_PROCESSING, ACCUMULATOR_SLOT, ACCUMULATOR_SLOTS, ACCUMULATOR_TYPE, Accumulation,
    CUSTOM_DATA, Clock, Due, WEATHER_CONTAINER, WEATHER_TICKS, WEATHER_TYPE_KEY, Weather,
    accumulation_for, active_weather, weather_after,
};

/// The block entity type: a bare name, so the mod's namespace qualifies it.
pub const ACCUMULATOR_ENTITY: &str = "environmental_accumulator";
/// The block the type belongs to, as the declaration builder takes it.
pub const ACCUMULATOR_BLOCK: &str = "environmental_accumulator";
/// The block's full id, as `Level::block` names it.
pub const ACCUMULATOR_ID: &str = "evilcraft:environmental_accumulator";

/// The machine's saved state (`BlockEnvironmentalAccumulator.STATE_*`).
const STATE: &str = "state";
/// The saved countdown of the current state.
const TICK: &str = "tick";
/// The saved id of the recipe being processed
/// (`BlockEntityEnvironmentalAccumulator.saveAdditional`).
const RECIPE: &str = "recipe";
/// How many items the machine has processed in its life.
const DEGRADATION: &str = "degradation";
/// The pickup delay a spawned product gets (`new ItemEntity`'s default, ten ticks).
const DROP_PICKUP_DELAY: u32 = 10;
/// The radius the readout lists dropped items in.
const READOUT_RADIUS: f64 = 3.0;

// ---------------------------------------------------------------------------
// The declarations
// ---------------------------------------------------------------------------

/// The machine's one internal slot, upstream's `Inventory extends SimpleInventory`
/// (`super(1, 64)`). It declares **no menu**: upstream's block has no GUI. Every face
/// reaches the slot, as its `ItemHandler.BLOCK` capability registrar gives the whole
/// inventory on every side.
#[must_use]
pub fn container() -> ModContainer {
    let all = vec![ACCUMULATOR_SLOT];
    ModContainer {
        slots: ACCUMULATOR_SLOTS,
        faces: [
            all.clone(),
            all.clone(),
            all.clone(),
            all.clone(),
            all.clone(),
            all,
        ],
        inputs: vec![ACCUMULATOR_SLOT],
        outputs: vec![ACCUMULATOR_SLOT],
        ..ModContainer::default()
    }
}

/// The recipe files this package carries, by the id their path gives them
/// (`data/evilcraft/recipe/environmental_accumulator/<name>.json` reads as
/// `evilcraft:environmental_accumulator/<name>`), with the file's own bytes.
///
/// They are the jar's three weather-container files, the only accumulations whose
/// ingredients and products this package can carry: the other four name the biome extract
/// or the exalted crafters/inverted potentia, which it does not.
///
/// Test-only since the c666da0 re-cut: the native compile stage copies the port's
/// sources without `data/` (cargo-horizon-mod `copy_mod_source`), so these
/// `include_str!`s can only be expanded by the test build, which runs in the port tree.
/// The game loads the same files as pack recipes at run time.
#[cfg(test)]
pub const CARRIED: &[(&str, &str)] = &[
    (
        "evilcraft:environmental_accumulator/weather_container_clear",
        include_str!(
            "../data/evilcraft/recipe/environmental_accumulator/weather_container_clear.json"
        ),
    ),
    (
        "evilcraft:environmental_accumulator/weather_container_lightning",
        include_str!(
            "../data/evilcraft/recipe/environmental_accumulator/weather_container_lightning.json"
        ),
    ),
    (
        "evilcraft:environmental_accumulator/weather_container_rain",
        include_str!(
            "../data/evilcraft/recipe/environmental_accumulator/weather_container_rain.json"
        ),
    ),
];

// ---------------------------------------------------------------------------
// The recipe files
// ---------------------------------------------------------------------------

/// One recipe file, decoded into the rules it states
/// (`RecipeSerializerEnvironmentalAccumulatorAbstract`'s codec: `input_item`,
/// `input_weather`, `output_item`, `output_weather` and the optional `duration`,
/// `cooldown_time`, `processing_speed`).
pub fn decode_accumulation(id: &str, json: &str) -> Result<Accumulation, String> {
    use mod_api::serde_json::Value;

    let value: Value = mod_api::serde_json::from_str(json)
        .map_err(|error| format!("{id} is not JSON: {error}"))?;
    decode_value(id, &value)
}

fn decode_value(id: &str, value: &mod_api::serde_json::Value) -> Result<Accumulation, String> {
    use mod_api::serde_json::Value;

    let kind = value
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if kind != ACCUMULATOR_TYPE {
        return Err(format!("{id} is {kind}, not a {ACCUMULATOR_TYPE} recipe"));
    }
    // `input_item` is an ingredient: one item (`{"item": …}`) or a tag (`{"tag": …}`).
    let ingredient = value
        .get("input_item")
        .ok_or_else(|| format!("{id} names no input item"))?;
    let input = ingredient.get("item").and_then(Value::as_str);
    let input_tag = ingredient.get("tag").and_then(Value::as_str);
    let (input, input_tag) = match (input, input_tag) {
        (Some(item), None) => (item.to_owned(), None),
        (None, Some(tag)) => (String::new(), Some(tag.to_owned())),
        (Some(_), Some(_)) => {
            return Err(format!("{id} names both an item and a tag as its input"));
        }
        (None, None) => return Err(format!("{id} names no input item")),
    };
    let weather = |key: &str| -> Result<Weather, String> {
        let name = value
            .get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{id} names no {key}"))?;
        Weather::parse(name).ok_or_else(|| format!("{id} names the unknown weather {name}"))
    };
    let input_weather = weather("input_weather")?;
    let output_weather = weather("output_weather")?;
    let output = value
        .get("output_item")
        .and_then(|item| item.get("id"))
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{id} names no output item"))?;
    let output_count = value
        .get("output_item")
        .and_then(|item| item.get("count"))
        .and_then(Value::as_u64)
        .and_then(|count| u32::try_from(count).ok())
        .unwrap_or(1);
    // Upstream's own component on the output: the weather-container type it stamps.
    let output_type = value
        .get("output_item")
        .and_then(|item| item.get("components"))
        .and_then(|components| components.get(WEATHER_TYPE_KEY))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let number = |key: &str| -> Option<u64> {
        value
            .get(key)
            .and_then(Value::as_u64)
            .filter(|number| *number > 0)
    };
    let duration = number("duration").and_then(|ticks| u32::try_from(ticks).ok());
    let cooldown = number("cooldown_time").and_then(|ticks| u32::try_from(ticks).ok());
    let speed = value
        .get("processing_speed")
        .and_then(Value::as_f64)
        .filter(|speed| *speed > 0.0)
        .map(|speed| speed as f32);
    if output_count == 0 {
        return Err(format!("{id} states an empty product"));
    }
    Ok(Accumulation {
        id: id.to_owned(),
        input,
        input_tag,
        input_weather,
        output: output.to_owned(),
        output_count,
        output_type,
        output_weather,
        duration,
        cooldown,
        speed,
    })
}

/// The accumulations in force, decoded. A file the game kept but this machine cannot read
/// is skipped rather than failing the tick: a pack may add its own recipes of this type.
pub fn accumulations(host: &dyn Host) -> Vec<Accumulation> {
    host.recipes_of_type(ACCUMULATOR_TYPE)
        .iter()
        .filter_map(|recipe| decode_value(&recipe.id, &recipe.json).ok())
        .collect()
}

// ---------------------------------------------------------------------------
// The product
// ---------------------------------------------------------------------------

/// `minecraft:custom_data`, as a component the stack's patch is read from and written to
/// (the same carrier the Chalice's id and the Extractor's blood use).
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

/// The weather-container type a stack states, or `None` for the plain container
/// (`ItemWeatherContainer.getWeatherType`'s `EMPTY` default).
#[must_use]
pub fn weather_container_type(stack: &ItemStack) -> Option<String> {
    let data = stack.get(&CustomData)?;
    match crate::blood::field(&data, WEATHER_TYPE_KEY) {
        Some(Tag::String(name)) => Some(name.to_string_lossy()),
        _ => None,
    }
}

/// The component patch a completed recipe writes on its product: upstream's
/// `assemble`, which starts from the output declaration and then copies every input
/// component over it except the weather-container type.
///
/// The port's carrier is one component, `minecraft:custom_data`, holding the type beside
/// whatever else the input carried, so the copy is a merge: the output declaration's
/// custom data, then the input's keys except the type, then the output's type. Other
/// components copy as upstream's loop does (the input wins over the output declaration).
#[must_use]
pub fn capture_patch(
    input: Option<&Compound>,
    output: Option<&Compound>,
    output_type: Option<&str>,
) -> Compound {
    let mut patch = output.cloned().unwrap_or_default();
    let mut custom = match crate::blood::field(&patch, CUSTOM_DATA) {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    };
    if let Some(input) = input {
        for (key, value) in input.iter() {
            let name = key.to_string_lossy();
            if name == CUSTOM_DATA {
                let Tag::Compound(data) = value else {
                    continue;
                };
                for (inner, inner_value) in data.iter() {
                    if inner.to_string_lossy() != WEATHER_TYPE_KEY {
                        custom.insert(inner.clone(), inner_value.clone());
                    }
                }
                continue;
            }
            if name != WEATHER_TYPE_KEY {
                patch.insert(key.clone(), value.clone());
            }
        }
    }
    if let Some(output_type) = output_type {
        custom.insert(WEATHER_TYPE_KEY.into(), Tag::String(output_type.into()));
    }
    if custom.is_empty() {
        patch.retain(|key, _| key.to_string_lossy() != CUSTOM_DATA);
    } else {
        patch.insert(CUSTOM_DATA.into(), Tag::Compound(custom));
    }
    patch
}

/// The product of `recipe` from `input`: the output item and count, with
/// [`capture_patch`]'s components.
pub(crate) fn assemble(
    host: &dyn Host,
    recipe: &Accumulation,
    input: Option<&ItemStack>,
) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(&recipe.output).ok()?)?;
    let mut stack = ItemStack::of(key);
    stack.set_count(recipe.output_count).ok()?;
    let patch = capture_patch(
        input
            .and_then(|stack| stack.components())
            .map(|c| c.as_nbt()),
        None,
        recipe.output_type.as_deref(),
    );
    // A refused component (an item that cannot hold it) leaves the product plain rather
    // than losing it: upstream's `set` cannot fail and would have carried it.
    let _ = stack.set_components(patch);
    Some(stack)
}

// ---------------------------------------------------------------------------
// The Part
// ---------------------------------------------------------------------------

/// The Environmental Accumulator's block entity: its tick and its analogue output.
pub struct Accumulator;

/// The Environmental Accumulator's item: the jar's info line (the block is a Dark
/// Temple find, not craftable).
pub struct AccumulatorItem;

#[mod_api::horizon_part]
impl ItemPart for AccumulatorItem {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        event.lines.push((
            Text::literal("Found at Dark Temples, not craftable."),
            0xFF_A0A0A0,
        ));
    }
}

/// The Weather Container's item: the type it carries, in words.
pub struct Container;

#[mod_api::horizon_part]
impl ItemPart for Container {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let kind = weather_container_type(event.stack).unwrap_or_else(|| "EMPTY".to_owned());
        let words = match kind.as_str() {
            "CLEAR" => "My only sunshine",
            "RAIN" => "When the rain begins to fall",
            "LIGHTNING" => "Thunderstruck",
            _ => "Empty",
        };
        event
            .lines
            .push((Text::literal(format!("Weather: {words}")), 0xFF_A0A0A0));
    }
}

#[mod_api::horizon_part]
impl BlockPart for Accumulator {
    /// Upstream `BlockEnvironmentalAccumulator.hasAnalogOutputSignal`.
    fn has_analog_output(
        &self,
        _level: &dyn mod_api::LevelHost,
        event: &mut mod_api::HasAnalogOutputEvent,
    ) {
        event.output = true;
    }

    /// `getAnalogOutputSignal`: 15 while idle, 0 in every other state. The tick publishes
    /// the state into the shared cache (a comparator hook cannot reach a block entity).
    fn analog_output(
        &self,
        _level: &dyn mod_api::LevelHost,
        event: &mut mod_api::AnalogOutputEvent,
    ) {
        event.output = crate::redstone::cached_reading(
            event.dimension,
            [event.pos.x, event.pos.y, event.pos.z],
        );
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Accumulator {
    /// The entity starts with an empty saved compound: the creation declaration owns its
    /// type, so no data is needed to make one.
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

    /// One server tick: upstream's `BlockEntityEnvironmentalAccumulator.Ticker`.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        crate::redstone::queue_tick(&*host, event.pos);
        let pos = event.pos;
        let entity = &mut *event.entity;
        if entity.items.len() < ACCUMULATOR_SLOTS {
            return;
        }
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let raining = level.is_raining(&*host).unwrap_or(false);
        let thundering = level.is_thundering(&*host).unwrap_or(false);
        let catalogue = accumulations(&*host);
        // The recipe is saved by id and read back, as upstream's `recipeId` is.
        let saved = read_string(&entity.nbt, RECIPE);
        let recipe = saved
            .as_deref()
            .and_then(|id| catalogue.iter().find(|recipe| recipe.id == id));
        let clock = Clock {
            state: read_int(&entity.nbt, STATE).unwrap_or(0).max(0) as u32,
            tick: read_int(&entity.nbt, TICK).unwrap_or(0).max(0) as u32,
        };
        let cooldown = recipe.map_or(ACCUMULATOR_COOLDOWN, Accumulation::cooldown);
        let (mut next, due) = clock.step(cooldown);
        match due {
            // Look for items thrown into the beam (upstream's
            // `updateEnvironmentalAccumulatorIdle`).
            Due::Scan => {
                if let Some((stack, dropped, taken)) =
                    first_accumulated(&mut *host, level, pos, &catalogue, raining, thundering)
                {
                    // Upstream's `setItem(0, stack.copy())`: the slot holds the whole
                    // dropped stack while one item is consumed from the beam; the slot is
                    // cleared when the finished state ends.
                    entity.items[ACCUMULATOR_SLOT] = Some(stack);
                    consume(&mut *host, dropped);
                    write_string(&mut entity.nbt, RECIPE, &taken.id);
                    next = Clock {
                        state: ACCUMULATOR_PROCESSING,
                        tick: taken.duration(),
                    };
                }
            }
            Due::Product => {
                let product = match recipe {
                    Some(recipe) => {
                        let product =
                            assemble(&*host, recipe, entity.items[ACCUMULATOR_SLOT].as_ref());
                        let (rains, thunders) = weather_after(
                            recipe.input_weather,
                            recipe.output_weather,
                            raining,
                            thundering,
                        );
                        let _ = level.set_weather(&mut *host, 0, WEATHER_TICKS, rains, thunders);
                        product
                    }
                    // No recipe any more (removed by a data pack while it was carried):
                    // upstream throws the stack back.
                    None => entity.items[ACCUMULATOR_SLOT].clone(),
                };
                if let Some(product) = product {
                    let _ = level.spawn_item(
                        &mut *host,
                        f64::from(pos[0]),
                        f64::from(pos[1]) + ACCUMULATOR_DROP_HEIGHT,
                        f64::from(pos[2]),
                        product,
                        DROP_PICKUP_DELAY,
                    );
                }
            }
            Due::BeginCooldown => {
                entity.items[ACCUMULATOR_SLOT] = None;
                let degradation = read_int(&entity.nbt, DEGRADATION).unwrap_or(0).max(0);
                crate::blood::write_int(&mut entity.nbt, DEGRADATION, degradation + 1);
                entity.nbt.retain(|key, _| key.to_string_lossy() != RECIPE);
            }
            _ => {}
        }
        crate::blood::write_int(&mut entity.nbt, STATE, next.state as i32);
        crate::blood::write_int(&mut entity.nbt, TICK, next.tick as i32);
    }
}

/// The first dropped stack the recipes take now, with the entity it came from and the
/// recipe that takes it: upstream's idle scan, one item entity at a time.
fn first_accumulated(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    recipes: &[Accumulation],
    raining: bool,
    thundering: bool,
) -> Option<(ItemStack, EntityRef, Accumulation)> {
    let min = [
        f64::from(pos[0]),
        f64::from(pos[1]) + ACCUMULATOR_MIN_DROP_HEIGHT,
        f64::from(pos[2]),
    ];
    let max = [
        f64::from(pos[0]) + 1.0,
        f64::from(pos[1]) + ACCUMULATOR_MAX_DROP_HEIGHT,
        f64::from(pos[2]) + 1.0,
    ];
    let entities = level.entities_in(&*host, min, max)?;
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = item.stack(&*host) else {
            continue;
        };
        let id = stack.item().id(&*host);
        let in_tag = |tag: &str, item: &str| -> Option<bool> {
            let key = host.tags().key(&Identifier::parse(tag).ok()?)?;
            let item_key = host.item_key(&Identifier::parse(item).ok()?)?;
            host.tags().is_in_tag(item_key, key)
        };
        if let Some(recipe) = accumulation_for(recipes, &id, &in_tag, raining, thundering) {
            return Some((stack, entity, recipe.clone()));
        }
    }
    None
}

/// Take one item out of the dropped stack: the stack shrinks, or an entity of one
/// leaves (`decreaseStackSize`).
fn consume(host: &mut dyn ServerHost, entity: EntityRef) {
    let Some(item) = host.item_entity(entity) else {
        return;
    };
    let Some(stack) = item.stack(&*host) else {
        return;
    };
    let count = stack.count();
    if count > 1 {
        let Some(left) = stack.shrink(1) else {
            return;
        };
        let _ = item.set_stack(&mut *host, left);
    } else {
        entity.discard(&mut *host);
    }
}

// ---------------------------------------------------------------------------
// The harness command
// ---------------------------------------------------------------------------

/// `/evilcraft accumulator <pos>`: the state, the clock, the recipe, the slot, the
/// level's weather, the degradation counter and the dropped items around it, so a
/// scenario can read the machine without a GUI or a beam render (upstream has no
/// commands in this area).
pub fn readout(host: &mut dyn ServerHost, source: &CommandSource, invocation: &CommandInvocation) {
    if !crate::blood::may_read(source.permission()) {
        crate::blood::say(
            host,
            format!(
                "evilcraft accumulator needs an operator (permission level {})",
                crate::blood::OPERATOR_LEVEL
            ),
        );
        return;
    }
    let Some(pos) = crate::blood::block_pos(invocation) else {
        crate::blood::say(host, "usage: /evilcraft accumulator <x> <y> <z>".to_owned());
        return;
    };
    let Some(entity) = crate::blood::our_entity(
        host,
        source,
        pos,
        ACCUMULATOR_ID,
        "Environmental Accumulator",
    ) else {
        return;
    };
    let Some(data) = entity.data(&*host) else {
        crate::blood::say(
            host,
            format!("{pos:?} is not an Environmental Accumulator."),
        );
        return;
    };
    let state = read_int(&data, STATE).unwrap_or(0).max(0) as u32;
    let tick = read_int(&data, TICK).unwrap_or(0).max(0);
    let recipe = read_string(&data, RECIPE).unwrap_or_else(|| "none".to_owned());
    let degradation = read_int(&data, DEGRADATION).unwrap_or(0).max(0);
    let slot = match entity.item_slot(&*host, ACCUMULATOR_SLOT as u32) {
        Ok(Some(stack)) => format!("{}@{}", stack.item().id(&*host), stack.count()),
        _ => "empty@0".to_owned(),
    };
    let level = crate::blood::level_of(host, source);
    let (raining, thundering) = match level {
        Some(level) => (
            level.is_raining(&*host).unwrap_or(false),
            level.is_thundering(&*host).unwrap_or(false),
        ),
        None => (false, false),
    };
    let weather = active_weather(raining, thundering).map_or("none", Weather::name);
    let drops = level.map_or_else(Vec::new, |level| dropped(&mut *host, level, pos));
    let time = level.and_then(|level| level.game_time(&*host)).unwrap_or(0);
    crate::blood::say(
        host,
        format!(
            "Environmental Accumulator {pos:?}: state {}, tick {tick}, recipe {recipe}, slot {slot}, weather {weather} (rain {raining}, thunder {thundering}), degradation {degradation}, drops [{}], t={time}",
            state_name(state),
            drops.join(", ")
        ),
    );
}

/// The state's name, for the readout.
fn state_name(state: u32) -> &'static str {
    match state {
        ACCUMULATOR_IDLE => "idle",
        ACCUMULATOR_PROCESSING => "processing",
        ACCUMULATOR_COOLING => "cooldown",
        ACCUMULATOR_FINISHED => "finished",
        _ => "unknown",
    }
}

/// The dropped item entities around `pos`, as `id@count` (a weather container also
/// names its carried type), for the readout.
fn dropped(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<String> {
    let min = [
        f64::from(pos[0]) - READOUT_RADIUS,
        f64::from(pos[1]) - 1.0,
        f64::from(pos[2]) - READOUT_RADIUS,
    ];
    let max = [
        f64::from(pos[0]) + 1.0 + READOUT_RADIUS,
        f64::from(pos[1]) + 1.0 + READOUT_RADIUS,
        f64::from(pos[2]) + 1.0 + READOUT_RADIUS,
    ];
    let Some(entities) = level.entities_in(&*host, min, max) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for entity in entities {
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = item.stack(&*host) else {
            continue;
        };
        let id = stack.item().id(&*host);
        if id == WEATHER_CONTAINER {
            let kind = weather_container_type(&stack).unwrap_or_else(|| "EMPTY".to_owned());
            lines.push(format!("{id}@{} type {kind}", stack.count()));
        } else {
            lines.push(format!("{id}@{}", stack.count()));
        }
    }
    lines
}

/// The analogue strength the block's state answers (15 while idle, else 0), for the
/// comparator cache.
#[must_use]
pub fn analog_strength(saved: &Compound) -> i32 {
    if read_int(saved, STATE).unwrap_or(0).max(0) as u32 == ACCUMULATOR_IDLE {
        15
    } else {
        0
    }
}

// ---------------------------------------------------------------------------
// Small saved-compound helpers
// ---------------------------------------------------------------------------

fn read_int(nbt: &Compound, name: &str) -> Option<i32> {
    crate::blood::read_int(nbt, name)
}

fn read_string(nbt: &Compound, name: &str) -> Option<String> {
    match crate::blood::field(nbt, name) {
        Some(Tag::String(value)) => Some(value.to_string_lossy().to_owned()),
        _ => None,
    }
}

fn write_string(nbt: &mut Compound, name: &str, value: &str) {
    nbt.insert(name.into(), Tag::String(value.into()));
}
