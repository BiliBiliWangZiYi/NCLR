//! The Energy Hopper: upstream's `EnergyHopperBlock`, `EnergyHopperBlockEntity`,
//! `EnergyHopperMenu` and `EnergyHopperScreen`, seven tiers.
//!
//! It faces any of the six ways (where the placer looks) and, while redstone
//! allows, charges every item in the container it faces, up to its charging
//! rate per slot, out of its buffer. Energy goes in and out through every side
//! (transfer type ALL); it pushes to no one. No slots of its own: the
//! container's single slot (menus need one) is hidden and takes nothing.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockSide, ClientHost,
    Direction, ENERGY, EnergyHandler, Host, HostTransaction, ITEM_ENERGY, ITEMS, ItemPlace, MenuButtonEvent,
    Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent, ScreenTooltipEvent, ServerHost, Tag,
};

use crate::compat;
use crate::energy_block;
use crate::machine::{self, ALL, D_CAPACITY, D_STORED, D_TRANSFER, PowahEnergy, Spec, unpack45};
use crate::screen::{self, Layout, TEXT, Tex};
use crate::tier::{BATTERY_CAPACITY, BATTERY_TRANSFER, CHARGING_TRANSFER, NORMAL, TIERS};

const BG: Tex = Tex::new("powah:gui/container/wide_energy", 176.0, 141.0, 0.0, 0.0);
const GAUGE: Tex = Tex::new("powah:gui/container/wide_energy", 164.0, 37.0, 0.0, 141.0);
const LAYOUT: Layout = Layout { width: 176.0, config: true, redstone: true };

fn block_id(tier: usize) -> String {
    format!("powah:energy_hopper_{}", TIERS[tier])
}

/// `devices.hoppers`: battery capacity and transfer, charging at the charging rate.
fn spec(tier: usize) -> Spec {
    Spec {
        capacity: BATTERY_CAPACITY.get(tier),
        transfer: BATTERY_TRANSFER.get(tier),
        transfer_type: ALL,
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
            compat::container(1, Vec::new(), Vec::new(), Vec::new(), Some(id.clone())),
        );
        let s = spec(tier);
        compat::provide(registrar, &ENERGY, &key, false, |_| Some(()), move |at, ()| {
            Box::new(PowahEnergy { side: at, spec: s }) as Box<dyn EnergyHandler>
        });
        registrar.block_part(key, AnyFacing);
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        if let Err(error) = registrar.block_entity_part(&kind, HopperPart { tier }) {
            context.refuse(&error.to_string());
        }
        energy_block::register(registrar, &id, s, None);
    }
}

/// `PowahBaseBlock.facing(context, true)`: the first of the placer's nearest
/// looking directions (`Direction.orderedByNearest`), not reversed.
struct AnyFacing;

#[mod_api::horizon_part]
impl mod_api::BlockPart for AnyFacing {
    fn state_for_placement(
        &self,
        host: &dyn mod_api::LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let (yaw, pitch) = compat::view(event.context);
        let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
        let look = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
        let facing = if look[1].abs() >= look[0].abs() && look[1].abs() >= look[2].abs() {
            if look[1] > 0.0 { "up" } else { "down" }
        } else if look[0].abs() >= look[2].abs() {
            if look[0] > 0.0 { "east" } else { "west" }
        } else if look[2] > 0.0 {
            "south"
        } else {
            "north"
        };
        host.state_with_property(event.state, "facing", facing).map(Some)
    }
}

fn direction(name: &str) -> Direction {
    match name {
        "down" => Direction::Down,
        "up" => Direction::Up,
        "south" => Direction::South,
        "west" => Direction::West,
        "east" => Direction::East,
        _ => Direction::North,
    }
}

struct HopperPart {
    tier: usize,
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for HopperPart {}

/// `ChargeUtil.chargeItemsInContainer` on the container at `at`: each slot
/// up to `per_slot`, `energy` in all, in one transaction. What went in.
fn charge_container(host: &mut dyn ServerHost, at: BlockSide, per_slot: i64, energy: i64) -> i64 {
    // `tile instanceof Container`: whatever answers item slots there.
    let Some(items) = at.level.capability(host, &ITEMS, at.pos, None) else {
        return 0;
    };
    let size = items.size(host);
    host.transaction(|host, tx| -> Result<i64, ()> {
        let mut charged = 0i64;
        for slot in 0..size {
            let budget = per_slot.min(energy - charged);
            if budget <= 0 {
                break;
            }
            let place = ItemPlace::BlockEntity { level: at.level, pos: at.pos, side: None, slot };
            let Some(cap) = place.capability(host, &ITEM_ENERGY) else {
                continue;
            };
            charged += i64::from(cap.insert(host, tx, budget.clamp(0, i64::from(u32::MAX)) as u32));
        }
        Ok(charged)
    })
    .unwrap_or(0)
}

#[mod_api::horizon_part]
impl BlockEntityPart for HopperPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let spec = spec(self.tier);
        let pos = event.pos;
        let e = &mut *event.entity;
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
        if energy > 0 && machine::check_redstone(&*host, level, pos, machine::redstone_mode(&saved)) {
            let facing = direction(&level.block_property(&*host, pos, "facing").unwrap_or_default());
            let [dx, dy, dz] = facing.normal();
            let at = BlockSide { level, pos: [pos[0] + dx, pos[1] + dy, pos[2] + dz], side: None };
            energy -= charge_container(host, at, CHARGING_TRANSFER.get(self.tier), energy);
        }
        machine::put(&mut saved, machine::ENERGY_KEY, Tag::Long(energy));

        let data = machine::base_data(&saved, &spec, energy);
        let changed = saved != original || e.data != data;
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
            // `EnergyHopperMenu`: no slots of its own (the menu's one is hidden), the inventory at (8, 59).
            slots: vec![None],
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
