//! The Magmator: upstream's `MagmatorBlock`, `MagmatorBlockEntity`,
//! `MagmatorMenu` and `MagmatorScreen`, seven tiers.
//!
//! A generator with a 4-bucket tank that takes only magmatic fluid (lava:
//! `PowahDataMapProvider`'s `MagmatorFuelValue(10000)`, FE per 100 mB). While
//! redstone allows, it drains up to 100 mB into an energy buffer whenever the
//! buffer is empty, and turns the buffer into energy at the tier's generation
//! rate; its `lit` state shows it generating. Each tick it also charges the
//! item in its slot and offers energy to every neighbour that takes it.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockUpdateFlags, ClientHost,
    ENERGY, EnergyHandler, FLUIDS, FluidResource, Host, MenuButtonEvent, ResourceHandler, Screen,
    ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost, Tag,
};

use crate::compat;
use crate::energy_block::{self, FLUIDS_KEY, HorizontalFacing};
use crate::tank::{self, Tank, TankClick};
use crate::machine::{self, BASE_DATA, D_CAPACITY, D_STORED, D_TRANSFER, EXTRACT, PowahEnergy, Spec, unpack45};
use crate::screen::{self, Layout, Tex};
use crate::tier::{ACTIVE_PRODUCTION, GENERATOR_CAPACITY, GENERATOR_TRANSFER, NORMAL, TIERS, tier_of};

const SLOTS: usize = 1;
/// `getInternalTankCapacity`: four buckets.
const TANK: u32 = 4000;
const LAVA: &str = "minecraft:lava";
/// `amountPerDrain`.
const PER_DRAIN: u32 = 100;
/// `MagmatorFuelValue` of lava: FE per `PER_DRAIN` mB.
const LAVA_ENERGY: i64 = 10_000;

/// The energy buffer the drained fluid becomes (upstream's `buffer`, kept
/// here in the saved data so a reload doesn't lose it).
const BUFFER_KEY: &str = "energy_buffer";
const BURNING_TICKS_KEY: &str = "burning_ticks";

const D_FLUID: usize = BASE_DATA;
const D_BURNING: usize = BASE_DATA + 1;
/// `data/powah/horizon/menu/magmator_*.json` must match.
pub(crate) const DATA_SLOTS: usize = BASE_DATA + 2;

const BG: Tex = Tex::new("powah:gui/container/magmator", 176.0, 166.0, 0.0, 0.0);
const GAUGE: Tex = Tex::new("powah:gui/container/furnator", 14.0, 39.0, 176.0, 0.0);
const BUFFER: Tex = Tex::new("powah:gui/container/magmator", 11.0, 18.0, 176.0, 39.0);
/// Lava's colour when its texture isn't in the atlas.
const LAVA_FLAT: u32 = 0xFFD4_5A12;
const LAVA_SPRITE: &str = "powah:gui/atlases/fluids/minecraft/block/lava_still";
const LAYOUT: Layout = Layout { width: 176.0, config: true, redstone: true };

const GAUGE_AT: [f32; 2] = [5.0, 5.0];
/// `addTankArea(…, 157, 5, 14, 65, …)`.
const TANK_AREA: [f32; 4] = [157.0, 5.0, 14.0, 65.0];

fn block_id(tier: usize) -> String {
    format!("powah:magmator_{}", TIERS[tier])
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
    tank::register_fluid(registrar, LAVA);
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
        registrar.block_part(key, HorizontalFacing);
        registrar.block_part(key, TankClick);
        registrar.menu_part(&id, MagmatorSlots);
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        compat::provide(registrar, &FLUIDS, &key, false, |_| Some(()), |at, ()| {
            Box::new(Tank { side: at, fluid: LAVA, capacity: TANK }) as Box<dyn ResourceHandler<FluidResource>>
        });
        if let Err(error) = registrar.block_entity_part(&kind, MagmatorPart { tier }) {
            context.refuse(&error.to_string());
        }
        energy_block::register(registrar, &id, s, Some(ACTIVE_PRODUCTION.get(tier)));
    }
}

/// The tank's lava, in mB.
fn lava(saved: &Tag) -> u32 {
    tank::amount(saved, LAVA).min(TANK)
}

/// `canInsert`: a chargeable item, one.
struct MagmatorSlots;

#[mod_api::horizon_part]
impl mod_api::MenuPart for MagmatorSlots {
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

fn data(saved: &Tag, spec: &Spec, energy: i64) -> Vec<i32> {
    let mut data = machine::base_data(saved, spec, energy);
    data.resize(DATA_SLOTS, 0);
    data[D_FLUID] = lava(saved) as i32;
    data[D_BURNING] = i32::from(machine::int(saved, BURNING_TICKS_KEY) > 0);
    data
}

/// Sets the block's `lit` state, keeping its facing.
pub(crate) fn set_lit(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3], lit: bool) {
    let Some(id) = level.block(&*host, pos).map(|b| b.id(&*host)) else {
        return;
    };
    let facing = level.block_property(&*host, pos, "facing").unwrap_or_else(|| "north".to_owned());
    let Some(state) = host.block_state_id(&format!("{id}[facing={facing},lit={lit},open=false]")) else {
        return;
    };
    let _ = level.set_block(host, pos, state, BlockUpdateFlags::CLIENTS);
}

struct MagmatorPart {
    tier: usize,
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for MagmatorPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for MagmatorPart {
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

        // `postTick`.
        let mut burning_ticks = machine::int(&saved, BURNING_TICKS_KEY);
        if machine::check_redstone(&*host, level, pos, machine::redstone_mode(&saved)) {
            let mut buffer = machine::long(&saved, BUFFER_KEY).max(0);
            let held = lava(&saved);
            if buffer == 0 && held > 0 {
                let drained = held.min(PER_DRAIN);
                buffer = i64::from(drained) * LAVA_ENERGY / i64::from(PER_DRAIN);
                machine::put(&mut saved, FLUIDS_KEY, tank::fluids_tag(LAVA, held - drained));
            }
            let min = ACTIVE_PRODUCTION.get(self.tier).min(buffer);
            if min > 0 && spec.capacity - energy >= min {
                energy += min;
                buffer -= min;
                // Shows it generating for ~250 ms.
                burning_ticks = 5;
            }
            machine::put(&mut saved, BUFFER_KEY, Tag::Long(buffer));
        }
        let visibly_burning = burning_ticks > 0;
        machine::put(&mut saved, BURNING_TICKS_KEY, Tag::Int((burning_ticks - 1).max(0)));
        let lit = level.block_property(&*host, pos, "lit").as_deref() == Some("true");

        energy -= machine::charge_items(host, &mut e.items, 0..SLOTS, spec.transfer, energy);
        machine::extract_from_sides(host, level, pos, &saved, &spec, &mut energy);
        machine::put(&mut saved, machine::ENERGY_KEY, Tag::Long(energy));

        let data = data(&saved, &spec, energy);
        let changed = saved != original || e.items != before_items || e.data != data;
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
        e.data = data;
        if lit != visibly_burning {
            set_lit(host, level, pos, visibly_burning);
        }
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
            // `MagmatorMenu`: slot (4, 54), the inventory at (8, 84).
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
        screen::draw_fluid(draw, LAVA_SPRITE, None, LAVA_FLAT, o([x, y]), w, h, fluid / TANK as f32);
        let capacity = unpack45(data, D_CAPACITY);
        let fill = if capacity > 0 { unpack45(data, D_STORED) as f32 / capacity as f32 } else { 0.0 };
        GAUGE.draw_scalable_h(draw, fill, o(GAUGE_AT));
        // The heat glow: upstream fades it in and out over 20 ticks.
        if data.get(D_BURNING).copied().unwrap_or(0) != 0 {
            BUFFER.draw(draw, o([83.0, 29.0]));
        }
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
            if amount > 0 {
                let fluid = screen::tr(host, "block.minecraft.lava", "Lava");
                let stored = screen::tr(host, "info.lollipop.mb.stored", "%s/%s mB")
                    .replacen("%s", &screen::add_commas(amount), 1)
                    .replacen("%s", &screen::add_commas(i64::from(TANK)), 1);
                let gain = screen::tr(host, "info.lollipop.fe.per.mb", "%s FE/%s mb")
                    .replacen("%s", &LAVA_ENERGY.to_string(), 1)
                    .replacen("%s", &PER_DRAIN.to_string(), 1);
                event.lines.push(format!("§7{}: §b{fluid}", screen::tr(host, "info.lollipop.fluid", "Fluid")));
                event.lines.push(format!("§7{}: §8{stored}", screen::tr(host, "info.lollipop.stored", "Stored")));
                event.lines.push(format!("§7{}: §8{gain}", screen::tr(host, "info.lollipop.Gain", "Gain")));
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
            let generation = tier_of(event.block).map_or(0, |t| ACTIVE_PRODUCTION.get(t));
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
