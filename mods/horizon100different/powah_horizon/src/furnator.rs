//! The Furnator: upstream's `FurnatorBlock`, `FurnatorBlockEntity`,
//! `FurnatorMenu` and `FurnatorScreen`, seven tiers.
//!
//! A generator (`PowahBaseGeneratorBlockEntity`: only extracts) that burns
//! furnace fuel from slot 1 into "carbon", `burnTime × energy_per_fuel_tick`
//! FE, and turns it into energy at the tier's generation rate while redstone
//! allows. Each tick it also charges the item in slot 0 and offers energy to
//! every neighbour that takes it (`chargeItems(1) + extractFromSides`).

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, ClientHost, ENERGY,
    EnergyHandler, Host, MenuButtonEvent, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent,
    ScreenTooltipEvent, ServerHost, Tag,
};

use crate::compat;
use crate::energy_block::{self, HorizontalFacing};
use crate::machine::{self, BASE_DATA, D_CAPACITY, D_STORED, D_TRANSFER, EXTRACT, PowahEnergy, Spec, pack45, unpack45};
use crate::screen::{self, Layout, Tex};
use crate::tier::{ACTIVE_PRODUCTION, GENERATOR_CAPACITY, GENERATOR_TRANSFER, NORMAL, TIERS, tier_of};

const SLOTS: usize = 2;
const CHARGE_SLOT: usize = 0;
const FUEL_SLOT: usize = 1;

/// `PowahConfig.general.energy_per_fuel_tick` (`DefaultEnergies.energyPerFuelTick`).
const ENERGY_PER_FUEL_TICK: f64 = 30.0;

/// The carbon `Ticker`, saved as upstream's `carbon_ticks`/`carbon_max_ticks`
/// doubles.
const CARBON_KEY: &str = "carbon_ticks";
const CARBON_MAX_KEY: &str = "carbon_max_ticks";
/// `writeSync`'s `burning`, saved too so it survives a reload.
const BURNING_KEY: &str = "burning";

const D_CARBON: usize = BASE_DATA;
const D_CARBON_MAX: usize = BASE_DATA + 3;
const D_BURNING: usize = BASE_DATA + 6;
/// `data/powah/horizon/menu/furnator_*.json` must match.
pub(crate) const DATA_SLOTS: usize = BASE_DATA + 7;

const TEX: &str = "powah:gui/container/furnator";
const BG: Tex = Tex::new(TEX, 176.0, 166.0, 0.0, 0.0);
const GAUGE: Tex = Tex::new(TEX, 14.0, 39.0, 176.0, 0.0);
const CARBON_GAUGE: Tex = Tex::new(TEX, 4.0, 16.0, 190.0, 0.0);
const BUFFER: Tex = Tex::new(TEX, 11.0, 18.0, 176.0, 39.0);
const LAYOUT: Layout = Layout { width: 176.0, config: true, redstone: true };

const GAUGE_AT: [f32; 2] = [5.0, 5.0];
const CARBON_AT: [f32; 2] = [110.0, 18.0];

fn block_id(tier: usize) -> String {
    format!("powah:furnator_{}", TIERS[tier])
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
    for tier in 0..NORMAL {
        let id = block_id(tier);
        let key = registrar.block_key(&id);
        registrar.block_container(
            &key,
            compat::container(SLOTS, vec![0, 1], vec![0, 1], vec![0, 1], Some(id.clone())),
        );
        let s = spec(tier);
        compat::provide(registrar, &ENERGY, &key, false, |_| Some(()), move |at, ()| {
            Box::new(PowahEnergy { side: at, spec: s }) as Box<dyn EnergyHandler>
        });
        registrar.block_part(key, HorizontalFacing);
        registrar.menu_part(&id, FurnatorSlots);
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        if let Err(error) = registrar.block_entity_part(&kind, FurnatorPart { tier }) {
            context.refuse(&error.to_string());
        }
        energy_block::register(registrar, &id, s, Some(ACTIVE_PRODUCTION.get(tier)));
    }
}

/// `canInsert`: fuel in slot 1, a chargeable item in slot 0; 64 each.
struct FurnatorSlots;

#[mod_api::horizon_part]
impl mod_api::MenuPart for FurnatorSlots {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        let stack = event.stack;
        let ok = match event.slot {
            CHARGE_SLOT => crate::energy_cell::chargeable_id(&stack.item().id(host)),
            FUEL_SLOT => host.item_burn_time(stack.item()).is_some_and(|t| t > 0),
            _ => return,
        };
        if !ok {
            event.may_place = false;
        }
    }
}

fn double(saved: &Tag, key: &str) -> f64 {
    match saved.get(key) {
        Some(Tag::Double(v)) => f64::from_bits(*v),
        Some(Tag::Float(v)) => f64::from(f32::from_bits(*v)),
        Some(Tag::Long(v)) => *v as f64,
        Some(Tag::Int(v)) => f64::from(*v),
        _ => 0.0,
    }
}

fn data(saved: &Tag, spec: &Spec, energy: i64) -> Vec<i32> {
    let mut data = machine::base_data(saved, spec, energy);
    data.resize(DATA_SLOTS, 0);
    data[D_CARBON..D_CARBON + 3].copy_from_slice(&pack45(double(saved, CARBON_KEY).max(0.0) as i64));
    data[D_CARBON_MAX..D_CARBON_MAX + 3].copy_from_slice(&pack45(double(saved, CARBON_MAX_KEY).max(0.0) as i64));
    data[D_BURNING] = i32::from(matches!(saved.get(BURNING_KEY), Some(Tag::Byte(b)) if *b != 0));
    data
}

struct FurnatorPart {
    tier: usize,
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for FurnatorPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for FurnatorPart {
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
        if machine::check_redstone(&*host, level, pos, machine::redstone_mode(&saved)) {
            let mut carbon = double(&saved, CARBON_KEY);
            let mut carbon_max = double(&saved, CARBON_MAX_KEY);
            let mut burning = false;
            if carbon <= 0.0
                && let Some(stack) = e.items[FUEL_SLOT].clone()
                && let Some(burn_time) = host.item_burn_time(stack.item()).filter(|t| *t > 0)
            {
                carbon = f64::from(burn_time) * ENERGY_PER_FUEL_TICK;
                carbon_max = carbon;
                e.items[FUEL_SLOT] = match host.item_crafting_remainder(&stack) {
                    Some(remainder) => Some(remainder),
                    None => stack.shrink(1),
                };
            }
            if carbon > 0.0 && energy < spec.capacity {
                let produce = (spec.capacity - energy).min(ACTIVE_PRODUCTION.get(self.tier)).min(carbon as i64);
                energy += produce;
                carbon -= produce as f64;
                if carbon <= 0.0 {
                    carbon = 0.0;
                    carbon_max = 0.0;
                }
                burning = true;
            }
            machine::put(&mut saved, CARBON_KEY, Tag::Double(carbon.to_bits()));
            machine::put(&mut saved, CARBON_MAX_KEY, Tag::Double(carbon_max.to_bits()));
            machine::put(&mut saved, BURNING_KEY, Tag::Byte(i8::from(burning)));
        }
        energy -= machine::charge_items(host, &mut e.items, CHARGE_SLOT..CHARGE_SLOT + 1, spec.transfer, energy);
        machine::extract_from_sides(host, level, pos, &saved, &spec, &mut energy);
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
            // `FurnatorMenu`: slots (4, 54) and (87, 18), the inventory at (8, 84).
            slots: vec![compat::slot(4.0, 54.0), compat::slot(87.0, 18.0)],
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
        GAUGE.draw_scalable_h(draw, fraction(unpack45(data, D_STORED), unpack45(data, D_CAPACITY)), o(GAUGE_AT));
        let carbon = fraction(unpack45(data, D_CARBON), unpack45(data, D_CARBON_MAX));
        CARBON_GAUGE.draw_scalable_h(draw, carbon, o(CARBON_AT));
        // The heat glow: upstream fades it in and out over 20 ticks.
        if data.get(D_BURNING).copied().unwrap_or(0) != 0 {
            BUFFER.draw(draw, o([94.0, 43.0]));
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
        let per_tick =
            |v: i64| screen::tr(host, "info.lollipop.fe.pet.tick", "%s FE/t").replacen("%s", &screen::num_format(v), 1);
        if over(event.at, GAUGE_AT, &GAUGE) {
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
        } else if over(event.at, CARBON_AT, &CARBON_GAUGE) {
            event.lines.push(format!("§8{}", screen::tr(host, "info.powah.carbon", "Carbon")));
        }
    }
}

fn fraction(value: i64, max: i64) -> f32 {
    if max > 0 { value as f32 / max as f32 } else { 0.0 }
}

/// `Texture.isMouseOver`.
fn over(at: [f32; 2], pos: [f32; 2], tex: &Tex) -> bool {
    at[0] >= pos[0] && at[1] >= pos[1] && at[0] < pos[0] + tex.w && at[1] < pos[1] + tex.h
}
