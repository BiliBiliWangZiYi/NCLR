//! The Thermo Generator: upstream's `ThermoBlock`, `ThermoBlockEntity`,
//! `ThermoMenu` and `ThermoScreen`, seven tiers.
//!
//! A generator with a 4-bucket coolant tank (water: `FluidCoolantConfig(0)`)
//! that makes energy from the heat of the block under it
//! (`PassiveHeatSourceConfig`: magma 800, blazing crystal 2800, lava 1000 by
//! its fluid amount): `heat / 1000 × coolant ratio × generation` FE a tick
//! while redstone allows, drinking 1 mB of coolant every 40 game ticks.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, ClientHost, ENERGY,
    EnergyHandler, FLUIDS, FluidResource, Host, LevelRef, MenuButtonEvent, ResourceHandler, Screen,
    ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost, Tag,
};

use crate::compat;
use crate::energy_block::{self, FLUIDS_KEY};
use crate::machine::{self, BASE_DATA, D_CAPACITY, D_STORED, D_TRANSFER, EXTRACT, PowahEnergy, Spec, pack45, unpack45};
use crate::screen::{self, Layout, Tex};
use crate::tank::{self, Tank, TankClick};
use crate::tier::{GENERATOR_CAPACITY, GENERATOR_TRANSFER, NORMAL, PASSIVE_PRODUCTION, TIERS, tier_of};

const SLOTS: usize = 1;
/// `getInternalTankCapacity`: four buckets.
const TANK: u32 = 4000;
const WATER: &str = "minecraft:water";
/// Water's `FluidCoolantConfig` temperature, °C.
const WATER_TEMPERATURE: i32 = 0;

/// `generating`, the FE/t of the last tick that ran (`writeSync`).
const GENERATING_KEY: &str = "generating";

const D_FLUID: usize = BASE_DATA;
const D_GENERATING: usize = BASE_DATA + 1;
/// `data/powah/horizon/menu/thermo_generator_*.json` must match.
pub(crate) const DATA_SLOTS: usize = BASE_DATA + 4;

const BG: Tex = Tex::new("powah:gui/container/thermo", 176.0, 166.0, 0.0, 0.0);
const GAUGE: Tex = Tex::new("powah:gui/container/thermo", 14.0, 39.0, 176.0, 0.0);
const WATER_SPRITE: &str = "powah:gui/atlases/fluids/minecraft/block/water_still";
/// `ClientUtils.getFluidColor` of water: the default biome water colour.
const WATER_TINT: u32 = 0xFF3F_76E4;
const LAYOUT: Layout = Layout { width: 176.0, config: true, redstone: true };

const GAUGE_AT: [f32; 2] = [5.0, 5.0];
/// `addTankArea(…, 157, 5, 14, 65, …)`.
const TANK_AREA: [f32; 4] = [157.0, 5.0, 14.0, 65.0];

fn block_id(tier: usize) -> String {
    format!("powah:thermo_generator_{}", TIERS[tier])
}

fn spec(tier: usize) -> Spec {
    Spec {
        capacity: GENERATOR_CAPACITY.get(tier),
        transfer: GENERATOR_TRANSFER.get(tier),
        transfer_type: EXTRACT,
        creative: false,
        redstone_gates_io: false,
        down_only: false,
    }
}

pub(crate) fn declare(registrar: &mut dyn mod_api::Registrar, context: &mod_api::RegistrationContext) {
    tank::register_fluid(registrar, WATER);
    for tier in 0..NORMAL {
        let id = block_id(tier);
        let key = registrar.block_key(&id);
        registrar.block_container(
            &key,
            compat::container(SLOTS, vec![0], vec![0], vec![0], Some(id.clone())),
        );
        let s = spec(tier);
        compat::provide(registrar, &ENERGY, &key, false, |_| Some(()), move |at, ()| {
            Box::new(PowahEnergy { side: at, spec: s }) as Box<dyn EnergyHandler>
        });
        registrar.block_part(key, TankClick);
        registrar.menu_part(&id, ThermoSlots);
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        compat::provide(registrar, &FLUIDS, &key, false, |_| Some(()), |at, ()| {
            Box::new(Tank { side: at, fluid: WATER, capacity: TANK }) as Box<dyn ResourceHandler<FluidResource>>
        });
        if let Err(error) = registrar.block_entity_part(&kind, ThermoPart { tier }) {
            context.refuse(&error.to_string());
        }
        energy_block::register(registrar, &id, s, Some(PASSIVE_PRODUCTION.get(tier)));
    }
}

/// `canInsert`: a chargeable item, one.
struct ThermoSlots;

#[mod_api::horizon_part]
impl mod_api::MenuPart for ThermoSlots {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        event.max_stack = 1;
        if !crate::energy_cell::chargeable_id(&event.stack.item().id(host)) {
            event.may_place = false;
        }
    }
}

/// `PowahAPI.getHeatSource(BlockState)`: the block's heat, or its fluid's by
/// how full it is, whichever is more.
fn heat_below(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> i32 {
    let below = [pos[0], pos[1] - 1, pos[2]];
    let Some(id) = level.block(host, below).map(|b| b.id(host)) else {
        return 0;
    };
    let from_block = match id.as_str() {
        "minecraft:magma_block" => 800,
        "powah:blazing_crystal_block" => 2800,
        _ => 0,
    };
    // `LiquidBlock`: level 0 is a source, 1..7 flow thinner, 8 and up fall.
    let from_fluid = if id == "minecraft:lava" {
        let lvl = level.block_property(host, below, "level").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
        let amount = if lvl == 0 || lvl >= 8 { 8 } else { 8 - lvl };
        1000 * amount / 8
    } else {
        0
    };
    from_block.max(from_fluid)
}

fn data(saved: &Tag, spec: &Spec, energy: i64) -> Vec<i32> {
    let mut data = machine::base_data(saved, spec, energy);
    data.resize(DATA_SLOTS, 0);
    data[D_FLUID] = tank::amount(saved, WATER).min(TANK) as i32;
    data[D_GENERATING..D_GENERATING + 3].copy_from_slice(&pack45(machine::long(saved, GENERATING_KEY).max(0)));
    data
}

struct ThermoPart {
    tier: usize,
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for ThermoPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for ThermoPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let spec = spec(self.tier);
        let pos = event.pos;
        let e = &mut *event.entity;
        if e.items.len() != SLOTS {
            e.items.resize(SLOTS, None);
        }
        let before_items = e.items.clone();
        let mut saved = Tag::Compound(e.nbt.clone());
        let original = saved.clone();
        let Some(level) = host.level(host.dimension()) else {
            return;
        };

        let mut energy = machine::energy(&saved, &spec);
        if saved.get(machine::SIDES_KEY).is_none() {
            let sides = machine::sides(&saved, &spec);
            machine::put_sides(&mut saved, sides);
        }

        // `postTick`: charge and push first, then generate.
        energy -= machine::charge_items(host, &mut e.items, 0..SLOTS, spec.transfer, energy);
        machine::extract_from_sides(host, level, pos, &saved, &spec, &mut energy);
        let water = tank::amount(&saved, WATER).min(TANK);
        if water > 0 && machine::check_redstone(&*host, level, pos, machine::redstone_mode(&saved)) {
            let heat = heat_below(&*host, level, pos);
            let generating = if energy < spec.capacity && heat != 0 {
                let heat_ratio = f64::from(heat) / 1000.0;
                // 0 °C → 1, -10 °C → 5, -20 °C → 10: -temperature / 2, at least 1.
                let coolant_ratio = (f64::from(-WATER_TEMPERATURE) / 2.0).max(1.0);
                let generating = (heat_ratio * coolant_ratio * PASSIVE_PRODUCTION.get(self.tier) as f64) as i32;
                let generating = i64::from(generating);
                energy += (spec.capacity - energy).min(generating.max(0));
                if level.game_time(&*host).unwrap_or(1) % 40 == 0 {
                    machine::put(&mut saved, FLUIDS_KEY, tank::fluids_tag(WATER, water - 1));
                }
                generating
            } else {
                0
            };
            machine::put(&mut saved, GENERATING_KEY, Tag::Long(generating));
        }
        machine::put(&mut saved, machine::ENERGY_KEY, Tag::Long(energy));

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

    fn menu_button(&self, _host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let spec = spec(self.tier);
        let e = &mut *event.entity;
        let mut saved = Tag::Compound(e.nbt.clone());
        if !machine::menu_button(&mut saved, &spec, event.context.id) {
            return;
        }
        let energy = machine::energy(&saved, &spec);
        e.data = data(&saved, &spec, energy);
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: 176.0,
            height: 166.0,
            // `ThermoMenu`: slot (4, 54), the inventory at (8, 84).
            slots: vec![compat::slot(4.0, 54.0)],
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
        GAUGE.draw_scalable_h(draw, fill, o(GAUGE_AT));
        let generation = tier_of(event.block).map_or(0, |t| PASSIVE_PRODUCTION.get(t));
        let generating = unpack45(data, D_GENERATING);
        let percent = if generation > 0 { 100 * generating / generation } else { 0 };
        draw.text(&format!("{percent}% ({generating} FE/t)"), o([34.0, 10.0]), 0xFF55_5555, false);
        screen::draw_title(host, draw, origin, 176.0, event.block);
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        LAYOUT.click(event.at)
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        if let Some(lines) = LAYOUT.tooltip(host, event.at, event.data) {
            event.lines.extend(lines);
            return;
        }
        let data = event.data;
        let at = event.at;
        let [x, y, w, h] = TANK_AREA;
        if at[0] >= x && at[1] >= y && at[0] < x + w && at[1] < y + h {
            let amount = i64::from(data.get(D_FLUID).copied().unwrap_or(0).max(0));
            let coolant = screen::tr(host, "info.lollipop.coolant", "Coolant");
            if amount > 0 {
                let fluid = screen::tr(host, "block.minecraft.water", "Water");
                let stored = screen::tr(host, "info.lollipop.mb.stored", "%s/%s mB")
                    .replacen("%s", &screen::add_commas(amount), 1)
                    .replacen("%s", &screen::add_commas(i64::from(TANK)), 1);
                let temperature = screen::tr(host, "info.lollipop.temperature.c", "%s C")
                    .replacen("%s", &format!("§b{WATER_TEMPERATURE}"), 1);
                event.lines.push(format!("§7{coolant}: §b{fluid}"));
                event.lines.push(format!("§7{}: §8{stored}", screen::tr(host, "info.lollipop.stored", "Stored")));
                event.lines.push(format!("§7{}: §8{temperature}", screen::tr(host, "info.lollipop.temperature", "Temp")));
            } else {
                event.lines.push(format!("§7{}: §8---", screen::tr(host, "info.lollipop.fluid", "Fluid")));
            }
            return;
        }
        if at[0] >= GAUGE_AT[0] && at[1] >= GAUGE_AT[1] && at[0] < GAUGE_AT[0] + GAUGE.w && at[1] < GAUGE_AT[1] + GAUGE.h {
            let per_tick = |v: i64| {
                screen::tr(host, "info.lollipop.fe.pet.tick", "%s FE/t").replacen("%s", &screen::num_format(v), 1)
            };
            let stored = screen::tr(host, "info.lollipop.fe.stored", "%s/%s FE")
                .replacen("%s", &screen::add_commas(unpack45(data, D_STORED)), 1)
                .replacen("%s", &screen::num_format(unpack45(data, D_CAPACITY)), 1);
            let generation = tier_of(event.block).map_or(0, |t| PASSIVE_PRODUCTION.get(t));
            event.lines.push(format!("§7{}: §8{stored}", screen::tr(host, "info.lollipop.stored", "Stored")));
            event.lines.push(format!("§7{}: §8{}", screen::tr(host, "info.lollipop.generates", "Generates"), per_tick(generation)));
            event.lines.push(format!(
                "§7{}: §8{}",
                screen::tr(host, "info.lollipop.max.extract", "Max Extract"),
                per_tick(unpack45(data, D_TRANSFER))
            ));
        }
    }
}
