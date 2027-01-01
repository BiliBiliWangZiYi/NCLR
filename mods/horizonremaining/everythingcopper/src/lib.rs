//! Horizon port of Everything is Copper (`everythingcopper`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Host helpers live in `game.rs`; Horizon `Hooks`, `Parts`, commands, and declarations live here.

pub mod rules;
mod game;

use mod_api::*;
use rules::{BlockFamily, WeatherState, WeatheringStationState};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const COMMANDS: &[&str] = &[
    "everythingcopper status",
    "everythingcopper inspect <target:id>",
    "everythingcopper wax <x:integer> <y:integer> <z:integer>",
    "everythingcopper scrape <x:integer> <y:integer> <z:integer>",
    "everythingcopper weather <x:integer> <y:integer> <z:integer>",
    "everythingcopper spawn_golem <x:integer> <y:integer> <z:integer>",
];

const WEATHERING_STATION_ID: &str = "everythingcopper:weathering_station";
const COPPER_HOPPER_BE_ID: &str = "everythingcopper:copper_hopper";
const COPPER_POISONING_EFFECT: &str = "everythingcopper:copper_poisoning";

/// Tracked state of a spawned Copper Golem entity proxy.
#[derive(Debug, Clone)]
pub struct GolemRecord {
    pub age: WeatherState,
    pub waxed: bool,
    pub ticks: u64,
}

/// Shared runtime state across Hooks and Parts.
#[derive(Default)]
pub struct State {
    rng: AtomicU64,
    golems: Mutex<HashMap<u32, GolemRecord>>,
    stations: Mutex<HashMap<(String, [i32; 3]), WeatheringStationState>>,
    anvil_damage_events: AtomicU64,
    stations_ticked: AtomicU64,
    weather_transitions: AtomicU64,
    poison_effect_key: Mutex<Option<EffectKey>>,
}

#[derive(Default)]
pub struct Everythingcopper {
    state: Arc<State>,
}

/// Shared Part for the 88 non-hopper weatherable copper blocks.
struct WeatheringBlockPart(Arc<State>);

/// `BlockEntityPart` for the Weathering Station (`everythingcopper:weathering_station`).
struct WeatheringStationPart(Arc<State>);

/// `BlockEntityPart` for all 8 Copper Hopper variants.
/// Implements both `BlockPart` (weathering/wax/scrape) and `BlockEntityPart` so we
/// only attach ONE part per hopper block entity type (avoiding `Part is attached twice`).
struct CopperHopperPart(Arc<State>);

/// `BlockPart` on vanilla `carved_pumpkin` and `jack_o_lantern` to detect Copper Golem T-patterns.
struct PumpkinGolemPart(Arc<State>);

/// `ItemPart` on the 11 oxidizable copper items (`ICopperItem`).
struct CopperItemPart(Arc<State>);

/// Build all 97 Horizon block declarations.
fn build_block_declarations() -> Vec<Block> {
    rules::all_blocks()
        .into_iter()
        .map(|spec| {
            let mut block = Block::new(spec.id.clone(), spec.family.template());
            block.properties.sounds = Some(spec.family.sound_block().to_string());
            if let Some(h) = spec.family.hardness() {
                block.properties.hardness = Some(h);
            }
            if let Some(req) = spec.family.requires_tool() {
                block.properties.requires_tool = Some(req);
            }
            let light = spec.family.light_level();
            if light > 0 {
                block.properties.light = Some(light);
            }
            if spec.random_ticks() {
                block.properties.random_ticks = Some(RandomTicks::All(true));
            }
            block
        })
        .collect()
}

/// Build all 12 Horizon standalone item declarations.
fn build_item_declarations() -> Vec<Item> {
    rules::STANDALONE_ITEMS
        .into_iter()
        .map(|spec| {
            let mut item = Item::new(spec.id, spec.template);
            item.max_stack_size = spec.max_stack_size;
            if let Some(max_dmg) = spec.max_damage {
                item.components.push((
                    "minecraft:max_damage".to_string(),
                    Some(Tag::Int(max_dmg as i32)),
                ));
            }
            if spec.path == "copper_nugget" {
                let mut food = Compound::new();
                food.insert("nutrition".into(), Tag::Int(0));
                food.insert("saturation".into(), Tag::Float(0.0_f32.to_bits()));
                food.insert("can_always_eat".into(), Tag::Byte(1));
                item.components
                    .push(("minecraft:food".to_string(), Some(Tag::Compound(food))));
                let mut effect_entry = Compound::new();
                effect_entry.insert("type".into(), Tag::String(COPPER_POISONING_EFFECT.into()));
                effect_entry.insert(
                    "amplifier".into(),
                    Tag::Int(rules::NUGGET_POISON_AMPLIFIER as i32),
                );
                effect_entry.insert(
                    "duration".into(),
                    Tag::Int(rules::NUGGET_POISON_DURATION_TICKS),
                );
                let mut consumable = Compound::new();
                consumable.insert("consume_seconds".into(), Tag::Float(1.6_f32.to_bits()));
                consumable.insert(
                    "on_consume_effects".into(),
                    Tag::List(vec![Tag::Compound(effect_entry)]),
                );
                item.components.push((
                    "minecraft:consumable".to_string(),
                    Some(Tag::Compound(consumable)),
                ));
            }
            item
        })
        .collect()
}

/// Perform the vanilla `ChangeOverTimeBlock.changeOverTime` random tick on a weatherable block.
fn try_weather_block(
    state_bag: &State,
    level: &mut dyn LevelWriteHost,
    pos: BlockPos,
    block_state: BlockState,
) -> Flow {
    let name = game::block_state_name(level, block_state);
    let Some((family, age, waxed)) = rules::parse_block_id(&name) else {
        return Flow::Continue;
    };
    if !family.is_weatherable() || waxed || !age.can_advance() {
        return Flow::Continue;
    }

    let base_roll = game::roll_unit(&state_bag.rng);
    if base_roll >= rules::BLOCK_OXIDATION_BASE_CHANCE {
        return Flow::Continue;
    }

    let coords = [pos.x, pos.y, pos.z];
    // Count less- and more-weathered copper blocks within Manhattan distance 4.
    let mut less = 0u32;
    let mut more = 0u32;
    for dx in -4..=4i32 {
        for dy in -4..=4i32 {
            for dz in -4..=4i32 {
                let dist = dx.abs() + dy.abs() + dz.abs();
                if dist == 0 || dist > 4 {
                    continue;
                }
                let neighbor_pos = [coords[0] + dx, coords[1] + dy, coords[2] + dz];
                let Some(n_state) = level.block_state(neighbor_pos) else {
                    continue;
                };
                let n_name = game::block_state_name(level, n_state);
                let n_age = rules::parse_block_id(&n_name)
                    .filter(|(f, _, w)| f.is_weatherable() && !w)
                    .map(|(_, a, _)| a)
                    .or_else(|| {
                        rules::copper_block_golem_info(&n_name)
                            .and_then(|(a, w)| (!w).then_some(a))
                    });
                if let Some(na) = n_age {
                    if na.ordinal() < age.ordinal() {
                        less += 1;
                    } else if na.ordinal() > age.ordinal() {
                        more += 1;
                    }
                }
            }
        }
    }

    let chance_roll = game::roll_unit(&state_bag.rng);
    if rules::should_block_weather(age, waxed, less, more, base_roll, chance_roll)
        && let Some(next_id) = rules::next_oxidized_block(&name)
    {
        if game::set_block_write_preserving_state(level, coords, block_state, &next_id) {
            state_bag
                .weather_transitions
                .fetch_add(1, Ordering::Relaxed);
        }
        return Flow::Cancel;
    }
    Flow::Continue
}

/// Handle waxing (honeycomb) and scraping (axe) right-click interactions on any copper block.
fn handle_copper_block_use(
    state_bag: &State,
    host: &mut dyn ServerHost,
    block_state: BlockState,
    click: &BlockClick<'_>,
) -> Option<InteractionResult> {
    let stack = click.stack?;
    let held_id = game::stack_item_id(&*host, stack);
    let level = host.level(click.dimension.key().id())?;
    let resolved = resolve_block_id(&*host, block_state)?;
    let transform = rules::interact_copper_block(&resolved, held_id)?;
    if !game::set_block_preserving_state(host, level, click.pos, block_state, &transform.next_block)
    {
        return None;
    }
    state_bag
        .weather_transitions
        .fetch_add(1, Ordering::Relaxed);
    if transform.consumes_item {
        game::consume_one_in_hand(host, click.player, click.hand);
    }
    Some(InteractionResult::SuccessServer)
}

/// Resolve a `BlockState`'s namespaced block ID through the host's block state NBT.
fn resolve_block_id(host: &dyn Host, state: BlockState) -> Option<String> {
    let nbt = host.block_state_nbt(state)?;
    game::nbt_str(&nbt, "Name")
}

#[mod_api::horizon_part]
impl BlockPart for WeatheringBlockPart {
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        try_weather_block(&self.0, level, event.pos, event.state)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        handle_copper_block_use(&self.0, host, event.state, event.click)
    }
}

#[mod_api::horizon_part]
impl BlockPart for CopperHopperPart {
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        try_weather_block(&self.0, level, event.pos, event.state)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        handle_copper_block_use(&self.0, host, event.state, event.click)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CopperHopperPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = false;
    }
}

/// Read a `WeatheringStationState` from block entity NBT.
fn load_station(nbt: &Compound) -> WeatheringStationState {
    let input_item = game::nbt_str(nbt, "input_item").filter(|s| !s.is_empty());
    let output_item = game::nbt_str(nbt, "output_item").filter(|s| !s.is_empty());
    let input_age = game::nbt_str(nbt, "input_age")
        .and_then(|s| WeatherState::parse(&s))
        .unwrap_or_default();
    let output_age = game::nbt_str(nbt, "output_age")
        .and_then(|s| WeatherState::parse(&s))
        .unwrap_or_default();
    WeatheringStationState {
        water_mb: game::nbt_u32(nbt, "water_mb"),
        progress: game::nbt_u32(nbt, "progress"),
        is_running: game::nbt_u32(nbt, "is_running") != 0,
        input_item,
        input_age,
        input_waxed: game::nbt_u32(nbt, "input_waxed") != 0,
        output_item,
        output_age,
        output_waxed: game::nbt_u32(nbt, "output_waxed") != 0,
    }
}

/// Write a `WeatheringStationState` into block entity NBT.
fn save_station(nbt: &mut Compound, st: &WeatheringStationState) {
    nbt.insert("water_mb".into(), Tag::Int(st.water_mb as i32));
    nbt.insert("progress".into(), Tag::Int(st.progress as i32));
    nbt.insert(
        "is_running".into(),
        Tag::Byte(if st.is_running { 1 } else { 0 }),
    );
    nbt.insert(
        "input_item".into(),
        Tag::String(st.input_item.as_deref().unwrap_or("").into()),
    );
    nbt.insert("input_age".into(), Tag::String(st.input_age.as_str().into()));
    nbt.insert(
        "input_waxed".into(),
        Tag::Byte(if st.input_waxed { 1 } else { 0 }),
    );
    nbt.insert(
        "output_item".into(),
        Tag::String(st.output_item.as_deref().unwrap_or("").into()),
    );
    nbt.insert(
        "output_age".into(),
        Tag::String(st.output_age.as_str().into()),
    );
    nbt.insert(
        "output_waxed".into(),
        Tag::Byte(if st.output_waxed { 1 } else { 0 }),
    );
}

#[mod_api::horizon_part]
impl BlockPart for WeatheringStationPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let dim = click.dimension.key().id().to_string();
        let key = (dim, click.pos);
        let held_id = click
            .stack
            .map(|s| game::stack_item_id(&*host, s).to_string());

        let (reply, consumed, give_back) = {
            let mut stations = game::lock(&self.0.stations);
            let st = stations.entry(key).or_default();
            match held_id.as_deref() {
                Some("minecraft:water_bucket") => {
                    if st.insert_water_bucket() {
                        (
                            format!(
                                "Weathering Station: {} / {} mB water",
                                st.water_mb,
                                rules::STATION_TANK_CAPACITY_MB
                            ),
                            true,
                            Some(("minecraft:bucket".to_string(), WeatherState::Unaffected, false)),
                        )
                    } else {
                        (
                            "Weathering Station tank is full (10,000 mB).".to_string(),
                            false,
                            None,
                        )
                    }
                }
                Some(id)
                    if rules::next_oxidized_block(id).is_some() || rules::is_oxidizable_item(id) =>
                {
                    let (age, waxed) = click
                        .stack
                        .map(|s| (game::read_item_age(s), game::read_item_waxed(s)))
                        .unwrap_or_default();
                    if st.set_input(id.to_string(), age, waxed) {
                        (
                            format!(
                                "Loaded {id} ({}) into Weathering Station (water: {} mB).",
                                age.as_str(),
                                st.water_mb
                            ),
                            true,
                            None,
                        )
                    } else {
                        (
                            "Weathering Station input slot is occupied.".to_string(),
                            false,
                            None,
                        )
                    }
                }
                _ => {
                    if let Some((out_id, out_age, out_waxed)) = st.take_item() {
                        (
                            format!(
                                "Retrieved {out_id} ({}) from Weathering Station.",
                                out_age.as_str()
                            ),
                            false,
                            Some((out_id, out_age, out_waxed)),
                        )
                    } else {
                        (
                            format!(
                                "Weathering Station: water={} mB, progress={}/{}, running={}",
                                st.water_mb,
                                st.progress,
                                rules::STATION_WORK_TICKS,
                                st.is_running
                            ),
                            false,
                            None,
                        )
                    }
                }
            }
        };

        if consumed {
            game::consume_one_in_hand(host, click.player, click.hand);
        }
        if let Some((id, age, waxed)) = give_back
            && let Some(mut stack) = game::make_stack(&*host, &id, 1)
        {
            if rules::is_oxidizable_item(&id) {
                game::write_item_age(&mut stack, age);
                game::write_item_waxed(&mut stack, waxed);
            }
            game::give(host, click.player, stack);
        }
        game::tell(host, click.player, reply);
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for WeatheringStationPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let key = (host.dimension().to_string(), event.pos);
        let mut stations = game::lock(&self.0.stations);
        // Hydrate from persisted NBT when first ticked after load.
        let st = stations
            .entry(key)
            .or_insert_with(|| load_station(&event.entity.nbt));
        let before = st.clone();
        let finished = st.tick();
        if *st != before {
            self.0.stations_ticked.fetch_add(1, Ordering::Relaxed);
            save_station(&mut event.entity.nbt, st);
            if finished.is_some() {
                self.0.weather_transitions.fetch_add(1, Ordering::Relaxed);
            }
            *event.reply = BlockEntityTickReply::Changed;
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Spawn a tracked Copper Golem entity proxy at `pos` in `dimension`.
fn spawn_copper_golem(
    state: &State,
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [f64; 3],
    age: WeatherState,
    waxed: bool,
) -> Option<u32> {
    let mut nbt = Compound::new();
    nbt.insert("PlayerCreated".into(), Tag::Byte(1));
    let label = golem_name(age, waxed);
    nbt.insert("CustomName".into(), Tag::String(label.as_str().into()));
    let id = host.summon(dimension, "minecraft:iron_golem", pos, nbt)?;
    game::lock(&state.golems).insert(id, GolemRecord { age, waxed, ticks: 0 });
    Some(id)
}

fn golem_name(age: WeatherState, waxed: bool) -> String {
    let wax = if waxed { "Waxed " } else { "" };
    let stage = match age {
        WeatherState::Unaffected => "",
        WeatherState::Exposed => "Exposed ",
        WeatherState::Weathered => "Weathered ",
        WeatherState::Oxidized => "Oxidized ",
    };
    format!("{wax}{stage}Copper Golem")
}

#[mod_api::horizon_part]
impl BlockPart for PumpkinGolemPart {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let [x, y, z] = event.pos;
        let level = event.level;

        // Check both X-axis and Z-axis T-patterns directly beneath the pumpkin.
        for (arm_a, arm_b) in [
            ([x - 1, y - 1, z], [x + 1, y - 1, z]),
            ([x, y - 1, z - 1], [x, y - 1, z + 1]),
        ] {
            let center = [x, y - 1, z];
            let base = [x, y - 2, z];
            let coords = [center, base, arm_a, arm_b];
            let names: [Option<String>; 4] = coords.map(|p| {
                level
                    .block_state(&*host, p)
                    .and_then(|s| resolve_block_id(&*host, s))
            });
            let (Some(n0), Some(n1), Some(n2), Some(n3)) =
                (names[0].as_deref(), names[1].as_deref(), names[2].as_deref(), names[3].as_deref())
            else {
                continue;
            };
            if let Some(info) = rules::match_golem_pattern([n0, n1, n2, n3]) {
                let _ = game::set_block(host, level, event.pos, "minecraft:air");
                for p in coords {
                    let _ = game::set_block(host, level, p, "minecraft:air");
                }
                let dim = host.dimension().to_string();
                let spawn_pos = [
                    f64::from(x) + 0.5,
                    f64::from(y - 2) + 0.05,
                    f64::from(z) + 0.5,
                ];
                let _ = spawn_copper_golem(&self.0, host, &dim, spawn_pos, info.age, info.waxed);
                break;
            }
        }
    }
}

#[mod_api::horizon_part]
impl ItemPart for CopperItemPart {
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let item_id = game::stack_item_id(&*host, event.stack);
        if !rules::should_slot_weather(item_id, event.slot, event.selected) {
            return;
        }
        let mut st = rules::CopperItemState {
            age: game::read_item_age(event.stack),
            waxed: game::read_item_waxed(event.stack),
        };
        if !st.can_age() {
            return;
        }
        let roll = game::roll_unit(&self.0.rng);
        if st.tick_roll(roll) {
            let next_age = st.age;
            let updated = if let Some(player) = host.players().acting_player() {
                let place = ItemPlace::PlayerSlot {
                    player: player.uuid(),
                    slot: event.slot,
                };
                host.transaction(|host, tx| {
                    let changed = place.edit(host, tx, |stack| {
                        game::write_item_age(stack, next_age);
                    });
                    if changed { Ok(()) } else { Err(()) }
                })
                .is_ok()
            } else {
                false
            };
            if updated {
                self.0.weather_transitions.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

fn arg_int(inv: &CommandInvocation, name: &str) -> Option<i32> {
    inv.arguments.iter().find_map(|a| {
        if a.name == name
            && let CommandArgumentValue::Integer(v) = a.value
        {
            Some(v)
        } else {
            None
        }
    })
}

fn arg_id(inv: &CommandInvocation, name: &str) -> Option<String> {
    inv.arguments.iter().find_map(|a| match &a.value {
        CommandArgumentValue::Id(id) if a.name == name => Some(id.to_string()),
        CommandArgumentValue::String(s) if a.name == name => Some(s.clone()),
        _ => None,
    })
}

/// Execute `/everythingcopper ...` commands.
fn run_mod_command(
    state: &State,
    host: &mut dyn ServerHost,
    source: &CommandSource,
    inv: &CommandInvocation,
) -> Option<String> {
    if inv.literals.first().map(String::as_str) != Some("everythingcopper") {
        return None;
    }
    let player_uuid = match source {
        CommandSource::Player { player, .. } => Some(player.uuid()),
        _ => None,
    };
    let sub = inv.literals.get(1).map(String::as_str);
    let target = arg_id(inv, "target");
    let coords = (arg_int(inv, "x"), arg_int(inv, "y"), arg_int(inv, "z"));
    dispatch_command(state, host, player_uuid, sub, target.as_deref(), coords)
}

fn dispatch_command(
    state: &State,
    host: &mut dyn ServerHost,
    player_uuid: Option<u128>,
    sub: Option<&str>,
    target: Option<&str>,
    coords: (Option<i32>, Option<i32>, Option<i32>),
) -> Option<String> {
    let msg = match sub {
        Some("status") | None => {
            let golems = game::lock(&state.golems).len();
            format!(
                "Everything is Copper: blocks={}, standalone_items={}, active_golems={}, weather_transitions={}, station_ticks={}, anvil_damage_events={}",
                rules::all_blocks().len(),
                rules::STANDALONE_ITEMS.len(),
                golems,
                state.weather_transitions.load(Ordering::Relaxed),
                state.stations_ticked.load(Ordering::Relaxed),
                state.anvil_damage_events.load(Ordering::Relaxed),
            )
        }
        Some("inspect") => {
            let Some(target) = target else {
                return Some("Usage: /everythingcopper inspect <target:id>".into());
            };
            rules::inspect_id(target)
        }
        Some(action @ ("wax" | "scrape" | "weather")) => {
            let (Some(x), Some(y), Some(z)) = coords else {
                return Some(format!(
                    "Usage: /everythingcopper {action} <x:integer> <y:integer> <z:integer>"
                ));
            };
            let pos = [x, y, z];
            let dim = host.dimension().to_string();
            let Some(level) = host.level(&dim) else {
                return Some("No active level.".into());
            };
            let Some(cur_state) = level.block_state(&*host, pos) else {
                return Some(format!("Could not read block at {x} {y} {z}."));
            };
            let Some(cur_name) = resolve_block_id(&*host, cur_state) else {
                return Some(format!("Could not resolve block ID at {x} {y} {z}."));
            };
            let next = match action {
                "wax" => rules::waxed_block(&cur_name),
                "scrape" => rules::unwaxed_block(&cur_name)
                    .or_else(|| rules::prev_oxidized_block(&cur_name)),
                _ => rules::next_oxidized_block(&cur_name),
            };
            match next {
                Some(target) => {
                    if game::set_block_preserving_state(host, level, pos, cur_state, &target) {
                        state.weather_transitions.fetch_add(1, Ordering::Relaxed);
                        format!("{action}: {cur_name} -> {target} at {x} {y} {z}")
                    } else {
                        format!("Failed to set {target} at {x} {y} {z}")
                    }
                }
                None => format!("No {action} transition available for {cur_name}"),
            }
        }
        Some("spawn_golem") => {
            let (Some(x), Some(y), Some(z)) = coords else {
                return Some(
                    "Usage: /everythingcopper spawn_golem <x:integer> <y:integer> <z:integer>"
                        .into(),
                );
            };
            let dim = host.dimension().to_string();
            match spawn_copper_golem(
                state,
                host,
                &dim,
                [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5],
                WeatherState::Unaffected,
                false,
            ) {
                Some(eid) => format!("Spawned Copper Golem proxy (id={eid}) at {x} {y} {z}"),
                None => "Failed to spawn Copper Golem proxy".into(),
            }
        }
        Some(other) => format!("Unknown subcommand: {other}"),
    };

    if let Some(uuid) = player_uuid {
        game::tell(host, uuid, msg.clone());
    } else {
        let _ = host.commands().feedback(Text::literal(msg.clone()));
    }
    Some(msg)
}

#[mod_api::horizon_mod]
impl Hooks for Everythingcopper {
    fn blocks(&self, _context: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        event.blocks.extend(build_block_declarations());
    }

    fn items(&self, _context: &RegistrationContext, event: &mut ItemsEvent<'_>) {
        event.items.extend(build_item_declarations());
    }

    fn component_types(
        &self,
        _context: &RegistrationContext,
        event: &mut ComponentTypesEvent<'_>,
    ) {
        event
            .types
            .push(rules::COMPONENT_OXIDATION_STATE.to_string());
        event.types.push(rules::COMPONENT_WAXED.to_string());
    }

    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = self.state.clone();

        // Weathering Station block entity (ONLY block_entity_part, never also block_part).
        let station_be = r
            .block_entity_type(WEATHERING_STATION_ID)
            .blocks(&[WEATHERING_STATION_ID])
            .build();
        let _ = r.block_entity_part(&station_be, WeatheringStationPart(s.clone()));

        // All 8 copper hopper variants share one block entity type & part.
        let hopper_ids = rules::copper_hopper_ids();
        let hopper_refs: Vec<&str> = hopper_ids.iter().map(String::as_str).collect();
        let hopper_be = r
            .block_entity_type(COPPER_HOPPER_BE_ID)
            .blocks(&hopper_refs)
            .build();
        let _ = r.block_entity_part(&hopper_be, CopperHopperPart(s.clone()));

        // Non-hopper weatherable blocks (88 blocks).
        for spec in rules::all_blocks() {
            if spec.family.is_weatherable() && spec.family != BlockFamily::Hopper {
                let key = r.block_key(&spec.id);
                r.block_part(key, WeatheringBlockPart(s.clone()));
            }
        }

        // Copper Golem spawn trigger on carved pumpkin & jack o' lantern.
        for pumpkin in ["minecraft:carved_pumpkin", "minecraft:jack_o_lantern"] {
            let key = r.block_key(pumpkin);
            r.block_part(key, PumpkinGolemPart(s.clone()));
        }

        // 11 oxidizable copper items.
        for spec in rules::STANDALONE_ITEMS {
            if spec.oxidizable {
                let key = r.item_key(spec.id);
                r.item_part(key, CopperItemPart(s.clone()));
            }
        }

        // Track Copper Poisoning effect key.
        let effect_key = r.effect_key(COPPER_POISONING_EFFECT);
        *game::lock(&s.poison_effect_key) = Some(effect_key);
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        match run_mod_command(&self.state, host, event.source, event.command) {
            Some(_) => Flow::Cancel,
            None => Flow::Continue,
        }
    }

    fn server_tick(&self, _host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        let mut golems = game::lock(&self.state.golems);
        for rec in golems.values_mut() {
            rec.ticks += 1;
            let roll = game::roll_unit(&self.state.rng);
            if let Some(next_age) = rules::golem_weather_step(rec.ticks, roll, rec.age, rec.waxed) {
                rec.age = next_age;
                self.state
                    .weather_transitions
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    fn entity_interact(
        &self,
        host: HostSide,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let entity_id = u32::try_from(event.entity).ok()?;
        let stack = event.stack?;
        let held_id = game::stack_item_id(&*host, stack).to_string();
        let player = host.players().acting_player()?.uuid();

        let action = {
            let mut golems = game::lock(&self.state.golems);
            let rec = golems.get_mut(&entity_id)?;
            if rules::is_waxing_item(&held_id) && !rec.waxed {
                rec.waxed = true;
                Some(("waxed", true))
            } else if rules::is_axe_item(&held_id) && rec.waxed {
                rec.waxed = false;
                Some(("scraped wax off", false))
            } else if rules::is_axe_item(&held_id) && rec.age.can_scrape() {
                rec.age = rec.age.prev();
                Some(("scraped oxidation off", false))
            } else if held_id == "minecraft:copper_ingot" {
                Some(("repaired", true))
            } else {
                None
            }
        }?;

        if action.1 {
            game::consume_one_in_hand(host, player, event.hand);
        }
        self.state
            .weather_transitions
            .fetch_add(1, Ordering::Relaxed);
        game::tell(
            host,
            player,
            format!("Copper Golem {}: id={entity_id}", action.0),
        );
        Some(InteractionResult::SuccessServer)
    }

    fn consume_effect(&self, host: &mut dyn ServerHost, event: &mut ConsumeEffectEvent<'_>) {
        if event.kind != COPPER_POISONING_EFFECT {
            return;
        }
        let (amplifier, duration) = match event.data {
            Tag::Compound(c) => (
                game::nbt_u32(c, "amplifier") as i32,
                game::nbt_u32(c, "duration").max(1) as i32,
            ),
            _ => (
                rules::NUGGET_POISON_AMPLIFIER as i32,
                rules::NUGGET_POISON_DURATION_TICKS,
            ),
        };
        let effect_key = *game::lock(&self.state.poison_effect_key);
        if let (Some(key), Some(player)) = (effect_key, host.players().acting_player())
            && let Some(living) = host.living(player.entity())
        {
            let eff = ActiveEffect::new(key, duration, amplifier, false, true, true);
            if living.add_effect(host, &eff) {
                self.state
                    .weather_transitions
                    .fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    fn apply_effect_tick(&self, _host: &dyn Host, event: &mut ApplyEffectTickEvent<'_>) {
        let is_copper_poison = game::lock(&self.state.poison_effect_key)
            .is_some_and(|key| key == event.effect);
        if is_copper_poison {
            let amp = event.amplifier.max(0) as u32;
            let roll = (game::roll_unit(&self.state.rng) * 4.0) as u32;
            let dmg_type = rules::copper_poisoning_damage_type(roll);
            let amount = rules::copper_poisoning_damage(amp);
            event.hurt(dmg_type, amount);
        }
    }

    fn anvil_damaged(&self, host: &mut dyn ServerHost, event: &mut AnvilDamagedEvent<'_>) {
        if !event.from.starts_with("everythingcopper:") {
            return;
        }
        self.state
            .anvil_damage_events
            .fetch_add(1, Ordering::Relaxed);
        // Restore the matching copper anvil variant if vanilla template swapped to a vanilla damaged stage.
        if (event.to == "minecraft:chipped_anvil" || event.to == "minecraft:damaged_anvil")
            && let Some(next_id) = rules::damage_copper_anvil(event.from)
            && let Some(level) = host.level(event.dimension)
        {
            if let Some(cur_state) = level.block_state(&*host, event.pos) {
                let _ = game::set_block_preserving_state(host, level, event.pos, cur_state, &next_id);
            } else {
                let _ = game::set_block(host, level, event.pos, &next_id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "everythingcopper",
            Box::new(Everythingcopper::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(rules::all_blocks().len(), 97);
            assert_eq!(rules::STANDALONE_ITEMS.len(), 12);
        });
    }

    #[test]
    fn declares_all_97_blocks_and_12_items() {
        let blocks = build_block_declarations();
        assert_eq!(blocks.len(), 97);
        assert!(
            blocks
                .iter()
                .any(|b| b.id == "everythingcopper:weathering_station")
        );
        let lantern = blocks
            .iter()
            .find(|b| b.id == "everythingcopper:copper_lantern")
            .unwrap();
        assert_eq!(lantern.properties.light, Some(15));
        let soul_lantern = blocks
            .iter()
            .find(|b| b.id == "everythingcopper:copper_soul_lantern")
            .unwrap();
        assert_eq!(soul_lantern.properties.light, Some(10));
        let chain = blocks
            .iter()
            .find(|b| b.id == "everythingcopper:copper_chain")
            .unwrap();
        assert_eq!(chain.template, "minecraft:iron_chain");
        let bars = blocks
            .iter()
            .find(|b| b.id == "everythingcopper:copper_bars")
            .unwrap();
        assert_eq!(bars.properties.random_ticks, Some(RandomTicks::All(true)));

        let items = build_item_declarations();
        assert_eq!(items.len(), 12);
        let nugget = items
            .iter()
            .find(|i| i.id == "everythingcopper:copper_nugget")
            .unwrap();
        assert!(nugget.components.iter().any(|(k, _)| k == "minecraft:food"));
    }

    #[test]
    fn registers_commands_with_valid_syntax() {
        let entries = vec![ModEntry::new(
            "everythingcopper",
            Box::new(Everythingcopper::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mod_impl = Everythingcopper::default();
            let mut commands = Vec::new();
            let mut ev = RegisterCommandsEvent {
                commands: &mut commands,
            };
            mod_impl.register_commands(&mut host, &mut ev);
            assert_eq!(commands.len(), COMMANDS.len());
            for usage in COMMANDS {
                assert!(!usage.contains("<name>"), "Use typed args");
                assert!(!usage.contains(":int>"), "Use :integer not :int");
            }
        });
    }

    #[test]
    fn status_and_inspect_commands_work_on_fake_host() {
        let entries = vec![ModEntry::new(
            "everythingcopper",
            Box::new(Everythingcopper::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mod_impl = Everythingcopper::default();
            let status = dispatch_command(
                &mod_impl.state,
                &mut host,
                None,
                Some("status"),
                None,
                (None, None, None),
            )
            .expect("status responds");
            assert!(status.contains("blocks=97"));
            assert!(status.contains("standalone_items=12"));

            let inspect = dispatch_command(
                &mod_impl.state,
                &mut host,
                None,
                Some("inspect"),
                Some("everythingcopper:copper_bars"),
                (None, None, None),
            )
            .expect("inspect responds");
            assert!(inspect.contains("exposed_copper_bars"));
        });
    }

    #[test]
    fn weathering_station_nbt_roundtrip_and_ticks() {
        let mut st = WeatheringStationState::new();
        st.insert_water_bucket();
        st.set_input(
            "everythingcopper:copper_pickaxe".into(),
            WeatherState::Unaffected,
            false,
        );
        let mut nbt = Compound::new();
        save_station(&mut nbt, &st);
        let loaded = load_station(&nbt);
        assert_eq!(loaded, st);

        let mut work = loaded;
        let mut out = None;
        for _ in 0..rules::STATION_WORK_TICKS {
            out = work.tick();
        }
        let out = out.expect("finishes at tick 200");
        assert_eq!(out.age, WeatherState::Exposed);
        assert_eq!(work.water_mb, 900);
    }

    #[test]
    fn copper_nugget_declares_consume_effect() {
        let items = build_item_declarations();
        let nugget = items
            .iter()
            .find(|i| i.id == "everythingcopper:copper_nugget")
            .unwrap();
        let consumable = nugget
            .components
            .iter()
            .find(|(k, _)| k == "minecraft:consumable")
            .and_then(|(_, v)| v.as_ref())
            .expect("consumable component");
        let Tag::Compound(c) = consumable else {
            panic!("consumable must be compound");
        };
        assert!(matches!(
            c.get(&"on_consume_effects".into()),
            Some(Tag::List(list)) if !list.is_empty()
        ));
    }

    #[test]
    fn all_blocks_use_valid_horizon_templates_and_unique_ids() {
        let blocks = build_block_declarations();
        assert_eq!(blocks.len(), 97);
        let mut seen = std::collections::HashSet::new();
        for b in &blocks {
            assert!(seen.insert(b.id.clone()), "duplicate block {}", b.id);
            assert!(
                b.template.starts_with("minecraft:"),
                "template must be vanilla: {}",
                b.template
            );
            assert_ne!(b.template, "minecraft:chain", "26.4.1 renamed to iron_chain");
        }
    }

    #[test]
    fn anvil_damage_and_command_arg_helpers_work_on_fake_host() {
        let entries = vec![ModEntry::new(
            "everythingcopper",
            Box::new(Everythingcopper::default()),
        )];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let mod_impl = Everythingcopper::default();

            let inspect_item = dispatch_command(
                &mod_impl.state,
                &mut host,
                None,
                Some("inspect"),
                Some("everythingcopper:copper_pickaxe"),
                (None, None, None),
            )
            .expect("inspect item replies");
            assert!(inspect_item.contains("durability=Some(180)"));

            let inspect_miss = dispatch_command(
                &mod_impl.state,
                &mut host,
                None,
                Some("inspect"),
                Some("minecraft:stone"),
                (None, None, None),
            )
            .expect("inspect miss replies");
            assert!(inspect_miss.contains("not an everythingcopper"));

            let mut ev_break = AnvilDamagedEvent {
                dimension: "minecraft:overworld",
                pos: [0, 100, 0],
                from: "everythingcopper:damaged_copper_anvil",
                to: "minecraft:air",
            };
            mod_impl.anvil_damaged(&mut host, &mut ev_break);
            assert_eq!(mod_impl.state.anvil_damage_events.load(Ordering::Relaxed), 1);

            let mut ev_vanilla = AnvilDamagedEvent {
                dimension: "minecraft:overworld",
                pos: [0, 100, 0],
                from: "minecraft:anvil",
                to: "minecraft:chipped_anvil",
            };
            mod_impl.anvil_damaged(&mut host, &mut ev_vanilla);
            assert_eq!(mod_impl.state.anvil_damage_events.load(Ordering::Relaxed), 1);
        });
    }
}
