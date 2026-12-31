//! The Energy Cell: upstream's `EnergyCellBlock`, `EnergyCellBlockEntity`,
//! `EnergyCellMenu` and `EnergyCellScreen`, eight tiers (creative last).
//!
//! A buffer of the tier's capacity that takes and gives energy on every side
//! its side config allows, while redstone allows. Each tick it charges the
//! items in its two slots and offers energy to every neighbour that takes it
//! (`postTick`: `chargeItems(2) + extractFromSides`). The creative cell is
//! always full, gives without losing any and only extracts.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart, ClientHost, ENERGY,
    EnergyHandler, Host, MenuButtonEvent, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent,
    ScreenTooltipEvent, ServerHost, Tag,
};

use crate::compat;
use crate::machine::{self, ALL, BASE_DATA, D_CAPACITY, D_STORED, D_TRANSFER, EXTRACT, PowahEnergy, Spec, unpack45};
use crate::energy_block;
use crate::screen::{self, Layout, TEXT, Tex};
use crate::tier::{CREATIVE_TIER, ENERGY_CELL_CAPACITY, ENERGY_CELL_TRANSFER, TIERS};

const SLOTS: usize = 2;
/// `data/powah/horizon/menu/energy_cell_*.json` must match.
pub(crate) const DATA_SLOTS: usize = BASE_DATA;

const BG: Tex = Tex::new("powah:gui/container/energy_cell", 176.0, 141.0, 0.0, 0.0);
const GAUGE: Tex = Tex::new("powah:gui/container/energy_cell", 139.0, 37.0, 0.0, 141.0);
const LAYOUT: Layout = Layout { width: 176.0, config: true, redstone: true };

fn block_id(tier: usize) -> String {
    format!("powah:energy_cell_{}", TIERS[tier])
}

fn spec(tier: usize) -> Spec {
    let creative = tier == CREATIVE_TIER;
    Spec {
        capacity: ENERGY_CELL_CAPACITY.get(tier),
        transfer: ENERGY_CELL_TRANSFER.get(tier),
        transfer_type: if creative { EXTRACT } else { ALL },
        creative,
        redstone_gates_io: true,
        down_only: false,
    }
}

/// Items upstream's `ChargeUtil.isChargeableItem` accepts that this pack
/// has: a slot rule only reads the `Host`, so it cannot ask the item
/// energy capability; the tick still charges anything that answers it.
pub(crate) fn chargeable_id(id: &str) -> bool {
    id.starts_with("powah:battery_")
        || (id.starts_with("powah:energy_cell_") && id != "powah:energy_cell_creative")
        || matches!(id, "mekanism:energy_tablet" | "mekanism:atomic_disassembler")
}

pub(crate) fn declare(registrar: &mut dyn mod_api::Registrar, context: &mod_api::RegistrationContext) {
    for tier in 0..TIERS.len() {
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
        registrar.menu_part(&id, CellSlots);
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        if let Err(error) = registrar.block_entity_part(&kind, CellPart { tier }) {
            context.refuse(&error.to_string());
        }
        energy_block::register(registrar, &id, s, None);
    }
}

/// `SlotBase` over `canInsert`/`getSlotLimit`: chargeable items, one each.
struct CellSlots;

#[mod_api::horizon_part]
impl mod_api::MenuPart for CellSlots {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        event.max_stack = 1;
        if !chargeable_id(&event.stack.item().id(host)) {
            event.may_place = false;
        }
    }
}

struct CellPart {
    tier: usize,
}

#[mod_api::horizon_part]
impl BlockPart for CellPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for CellPart {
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
        // `onFirstTick`: the side config is saved once set.
        if saved.get(machine::SIDES_KEY).is_none() {
            let sides = machine::sides(&saved, &spec);
            machine::put_sides(&mut saved, sides);
        }
        let charged = machine::charge_items(host, &mut e.items, 0..SLOTS, spec.transfer, energy);
        if !spec.creative {
            energy -= charged;
        }
        machine::extract_from_sides(host, level, pos, &saved, &spec, &mut energy);
        if !spec.creative {
            machine::put(&mut saved, machine::ENERGY_KEY, Tag::Long(energy));
        }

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
            height: 141.0,
            // `EnergyCellMenu`: slots (4, 4) and (4, 29), the inventory at (8, 59).
            slots: vec![compat::slot(4.0, 4.0), compat::slot(4.0, 29.0)],
            inventory_x: 8.0,
            inventory_y: 59.0,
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
        let creative = screen::creative(data);
        let fill = if creative {
            1.0
        } else if capacity > 0 {
            stored as f32 / capacity as f32
        } else {
            0.0
        };
        GAUGE.draw_scalable_w(draw, fill, o(31.0, 6.0));
        // `drawForeground`.
        screen::draw_title(host, draw, origin, 176.0, event.block);
        let line = if creative {
            screen::tr(host, "info.powah.unlimited", "Unlimited")
        } else {
            format!("{}/{} FE", screen::add_commas(stored), screen::num_format(capacity))
        };
        draw.text(&line, o(38.0, 13.0), TEXT, false);
        let rate = format!("{} FE/t", screen::num_format(unpack45(data, D_TRANSFER)));
        draw.text(&rate, o(38.0, 27.0), TEXT, false);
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
