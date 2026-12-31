//! The Energy Discharger: upstream's `EnergyDischargerBlock`,
//! `EnergyDischargerBlockEntity`, `DischargerMenu` and `DischargerScreen`,
//! seven tiers.
//!
//! Seven slots of items that hold energy (batteries, cells, tools). While
//! redstone allows, each tick it drains them into its buffer, then offers the
//! buffer to every neighbour that takes it (`extractFromSides`). Its energy
//! only leaves (transfer type EXTRACT); the item keeps it when broken.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, ClientHost, ENERGY,
    EnergyHandler, Host, MenuButtonEvent, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent,
    ScreenTooltipEvent, ServerHost, Tag,
};

use crate::compat;
use crate::energy_block::{self, HorizontalFacing};
use crate::machine::{self, D_CAPACITY, D_STORED, D_TRANSFER, EXTRACT, PowahEnergy, Spec, unpack45};
use crate::screen::{self, Layout, TEXT, Tex};
use crate::tier::{BATTERY_CAPACITY, BATTERY_TRANSFER, NORMAL, TIERS};

const SLOTS: usize = 7;

const TEX: &str = "powah:gui/container/discharger";
const BG: Tex = Tex::new(TEX, 176.0, 166.0, 0.0, 0.0);
const GAUGE: Tex = Tex::new(TEX, 164.0, 37.0, 0.0, 166.0);
const LAYOUT: Layout = Layout { width: 176.0, config: true, redstone: true };

fn block_id(tier: usize) -> String {
    format!("powah:energy_discharger_{}", TIERS[tier])
}

/// `devices.dischargers`: the battery capacity and transfer, swapped as
/// upstream's `EnergyDischargerBlock` passes them (`getTransfer` as the
/// capacity, `getCapacity` as the transfer). Kept on purpose: the user chose
/// upstream's behaviour.
fn spec(tier: usize) -> Spec {
    Spec {
        capacity: BATTERY_TRANSFER.get(tier),
        transfer: BATTERY_CAPACITY.get(tier),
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
        let all: Vec<usize> = (0..SLOTS).collect();
        registrar.block_container(
            &key,
            compat::container(SLOTS, all.clone(), all.clone(), all.clone(), Some(id.clone())),
        );
        let s = spec(tier);
        compat::provide(registrar, &ENERGY, &key, false, |_| Some(()), move |at, ()| {
            Box::new(PowahEnergy { side: at, spec: s }) as Box<dyn EnergyHandler>
        });
        registrar.block_part(key, HorizontalFacing);
        registrar.menu_part(&id, DischargerSlots);
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        if let Err(error) = registrar.block_entity_part(&kind, DischargerPart { tier }) {
            context.refuse(&error.to_string());
        }
        energy_block::register(registrar, &id, s, None);
    }
}

/// `canInsert`: `ChargeUtil.isChargeableItem` in every slot.
struct DischargerSlots;

#[mod_api::horizon_part]
impl mod_api::MenuPart for DischargerSlots {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main || event.slot >= SLOTS {
            return;
        }
        if !crate::energy_cell::chargeable_id(&event.stack.item().id(host)) {
            event.may_place = false;
        }
    }
}

struct DischargerPart {
    tier: usize,
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for DischargerPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for DischargerPart {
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
            energy += machine::discharge_items(host, &mut e.items, 0..SLOTS, spec.transfer, spec.capacity - energy);
        }
        machine::extract_from_sides(host, level, pos, &saved, &spec, &mut energy);
        machine::put(&mut saved, machine::ENERGY_KEY, Tag::Long(energy));

        let data = machine::base_data(&saved, &spec, energy);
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
        e.data = machine::base_data(&saved, &spec, energy);
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: 176.0,
            height: 166.0,
            // `DischargerMenu`: seven slots at (5 + 25i, 54), the inventory at (8, 84).
            slots: (0..SLOTS).map(|i| compat::slot(5.0 + 25.0 * i as f32, 54.0)).collect(),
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
        let o = |x: f32, y: f32| [origin[0] + x, origin[1] + y];
        BG.draw(draw, origin);
        LAYOUT.draw(draw, origin, data);
        let stored = unpack45(data, D_STORED);
        let capacity = unpack45(data, D_CAPACITY);
        let fill = if capacity > 0 { stored as f32 / capacity as f32 } else { 0.0 };
        GAUGE.draw_scalable_w(draw, fill, o(6.0, 6.0));
        screen::draw_title(host, draw, origin, 176.0, event.block);
        let line = format!("{}/{} FE", screen::add_commas(stored), screen::num_format(capacity));
        draw.text(&line, o(12.0, 13.0), TEXT, false);
        let rate = format!("{} FE/t", screen::num_format(unpack45(data, D_TRANSFER)));
        draw.text(&rate, o(12.0, 27.0), TEXT, false);
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        LAYOUT.click(event.at)
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        if let Some(lines) = LAYOUT.tooltip(host, event.at, event.data) {
            event.lines.extend(lines);
        }
    }
}
