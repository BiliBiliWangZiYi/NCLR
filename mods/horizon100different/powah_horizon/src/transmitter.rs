//! The Player Transmitter: upstream's `PlayerTransmitterBlock`,
//! `PlayerTransmitterBlockEntity`, `PlayerTransmitterMenu` and
//! `PlayerTransmitterScreen`, seven tiers.
//!
//! Two blocks tall (`top`): placing the bottom puts the top above it, and
//! either half goes when the other does. With a Binding Card in its slot and
//! redstone allowing, it charges every energy item the bound player carries,
//! up to its charging rate each, out of its buffer; a plain card only while
//! the player is in the same dimension. Energy goes in and out through every
//! side (transfer type ALL); it pushes to no one.
//!
//! Upstream gives only the bottom a block entity; here the block entity type
//! covers both halves, so the top's stays idle, answers no energy, and a click
//! on the top opens the bottom's menu. No loot table (`noLootTable`): a
//! survival player breaking either half gets the item with its energy.

use std::sync::OnceLock;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockState, ClientHost,
    ENERGY, EnergyHandler, Host, HostTransaction, ITEM_ENERGY, InteractionResult, ItemKey, ItemPlace, ItemStack,
    LevelHost, MenuButtonEvent, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent,
    ScreenTooltipEvent, ServerHost, Tag,
};

use crate::compat;
use crate::binding_card;
use crate::energy_block;
use crate::items::{self, Store};
use crate::machine::{self, ALL, BASE_DATA, D_CAPACITY, D_STORED, D_TRANSFER, PowahEnergy, Spec, unpack45};
use crate::screen::{self, Layout, TEXT, Tex};
use crate::tier::{BATTERY_CAPACITY, BATTERY_TRANSFER, CHARGING_TRANSFER, NORMAL, TIERS};

const SLOTS: usize = 1;
const TOP: &str = "top";

/// Whether the slot holds anything (the screen's light).
const D_CARD: usize = BASE_DATA;
/// `data/powah/horizon/menu/player_transmitter_*.json` must match.
pub(crate) const DATA_SLOTS: usize = BASE_DATA + 1;

const TEX: &str = "powah:gui/container/player_transmitter";
const BG: Tex = Tex::new(TEX, 176.0, 141.0, 0.0, 0.0);
const GAUGE: Tex = Tex::new(TEX, 139.0, 37.0, 0.0, 141.0);
const ON: Tex = Tex::new(TEX, 6.0, 6.0, 176.0, 0.0);
const LAYOUT: Layout = Layout { width: 176.0, config: true, redstone: true };

/// The block item of each tier, for the item a broken transmitter gives.
static ITEMS: OnceLock<[ItemKey; NORMAL]> = OnceLock::new();

fn block_id(tier: usize) -> String {
    format!("powah:player_transmitter_{}", TIERS[tier])
}

/// `devices.player_transmitters`: battery capacity and transfer, charging at
/// the charging rate.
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
    let mut items = Vec::with_capacity(NORMAL);
    for tier in 0..NORMAL {
        let id = block_id(tier);
        let key = registrar.block_key(&id);
        registrar.block_container(
            &key,
            compat::container(SLOTS, vec![0], vec![0], vec![0], Some(id.clone())),
        );
        let s = spec(tier);
        let bottom = |asked: &compat::Asked<'_>| (asked.property("top").as_deref() != Some("true")).then_some(());
        compat::provide(registrar, &ENERGY, &key, false, bottom, move |at, ()| {
            Box::new(PowahEnergy { side: at, spec: s }) as Box<dyn EnergyHandler>
        });
        registrar.block_part(key, TransmitterBlock { tier });
        registrar.menu_part(&id, CardSlot);
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        if let Err(error) = registrar.block_entity_part(&kind, TransmitterPart { tier }) {
            context.refuse(&error.to_string());
        }
        energy_block::register_with(registrar, &id, s, None, Some(place_top));
        items.push(registrar.item_key(&id));
    }
    if let Ok(items) = items.try_into() {
        let _ = ITEMS.set(items);
    }
}

fn is_top(host: &dyn Host, state: BlockState) -> bool {
    host.block_state_string(state).is_some_and(|s| s.contains("top=true"))
}

fn is_transmitter(name: Option<&str>) -> bool {
    name.is_some_and(|n| n.starts_with("powah:player_transmitter_"))
}

/// `onPlace`: the bottom puts its top above it when that spot is empty.
fn place_top(host: &mut dyn ServerHost, event: &mod_api::OnBlockPlacedByEvent<'_>) {
    let pos = event.pos;
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let above = [pos[0], pos[1] + 1, pos[2]];
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    if is_top(&*host, state) || level.block_state(&*host, above).and_then(|s| host.block_state_string(s)).is_some_and(|s| s != "minecraft:air") {
        return;
    }
    let Some(name) = host.block_state_string(state) else {
        return;
    };
    let block = name.split('[').next().unwrap_or_default();
    if let Some(top) = host.block_state_id(&format!("{block}[{TOP}=true]")) {
        let _ = level.set_block(host, above, top, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
    }
}

/// `PlayerTransmitterBlock`: the two halves and the item a player breaking
/// either gets.
struct TransmitterBlock {
    tier: usize,
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for TransmitterBlock {
    /// `canSurvive`: the bottom needs the spot above free (or its own top).
    fn can_survive(&self, host: &dyn LevelHost, event: &mut mod_api::CanSurviveEvent) -> Option<bool> {
        if host.state_string(event.state)?.contains("top=true") {
            return None;
        }
        let p = event.pos;
        let above = host.block_state([p.x, p.y + 1, p.z])?;
        let free = host.state_block(above) == Some("minecraft:air") || is_transmitter(host.state_block(above));
        Some(free)
    }

    /// `updateShape`: a half without its other half goes.
    fn update_shape(&self, host: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::UpdateShapeEvent) -> Option<BlockState> {
        let top = host.state_string(event.state)?.contains("top=true");
        let partner = if top { mod_api::Direction::Down } else { mod_api::Direction::Up };
        if event.direction != partner || is_transmitter(host.state_block(event.neighbour)) {
            return None;
        }
        host.block_state_id("minecraft:air")
    }

    /// `useWithoutItem`: the top opens the bottom's menu.
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        if !is_top(&*host, event.state) {
            return None;
        }
        let click = event.click;
        let level = host.level(host.dimension())?;
        let below = [click.pos[0], click.pos[1] - 1, click.pos[2]];
        let entity = host.block_entity(level, below)?;
        let player = host.player(click.player)?;
        let _ = player.open_menu(host, entity);
        Some(InteractionResult::Success)
    }

    /// `playerWillDestroy`: out of creative, the item with the bottom's energy.
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        if host.player(event.player).and_then(|p| p.is_creative(&*host)) == Some(true) {
            return None;
        }
        let level = host.level(host.dimension())?;
        let pos = event.pos;
        let bottom = if is_top(&*host, event.state) { [pos[0], pos[1] - 1, pos[2]] } else { pos };
        let item = ITEMS.get()?[self.tier];
        let mut stack = ItemStack::of(item);
        if let Some(data) = host.block_entity(level, bottom).and_then(|e| e.data(&*host)) {
            let energy = machine::energy(&Tag::Compound(data), &spec(self.tier));
            let _ = stack.apply_components(&items::energy_patch(Store::Block, energy, None, None));
        }
        let _ = level.pop_resource(host, pos, stack);
        None
    }
}

/// `canInsert`: a card bound to a player.
struct CardSlot;

#[mod_api::horizon_part]
impl mod_api::MenuPart for CardSlot {
    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main || event.slot >= SLOTS {
            return;
        }
        if binding_card::bound(event.stack).is_none() {
            event.may_place = false;
        }
    }
}

struct TransmitterPart {
    tier: usize,
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for TransmitterPart {}

fn data(saved: &Tag, spec: &Spec, energy: i64, card: bool) -> Vec<i32> {
    let mut data = machine::base_data(saved, spec, energy);
    data.resize(DATA_SLOTS, 0);
    data[D_CARD] = i32::from(card);
    data
}

/// `ChargeUtil.chargeItemsInPlayerInv`: each inventory slot, armour and the
/// off hand, up to `per_slot`, `energy` in all, in one transaction.
fn charge_player(host: &mut dyn ServerHost, player: u128, per_slot: i64, energy: i64) -> i64 {
    let slots = (0..36).chain(100..104).chain(std::iter::once(-106));
    host.transaction(|host, tx| -> Result<i64, ()> {
        let mut charged = 0i64;
        for slot in slots {
            let budget = per_slot.min(energy - charged);
            if budget <= 0 {
                break;
            }
            let place = ItemPlace::PlayerSlot { player, slot };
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
impl BlockEntityPart for TransmitterPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        // The top's block entity is upstream's missing one: it does nothing.
        if level.block_property(&*host, pos, TOP).as_deref() == Some("true") {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let spec = spec(self.tier);
        let e = &mut *event.entity;
        if e.items.len() != SLOTS {
            e.items.resize(SLOTS, None);
        }
        let mut saved = Tag::Compound(e.nbt.clone());
        let original = saved.clone();
        let mut energy = machine::energy(&saved, &spec);
        if saved.get(machine::SIDES_KEY).is_none() {
            let sides = machine::sides(&saved, &spec);
            machine::put_sides(&mut saved, sides);
        }
        // `postTick`.
        let card = e.items[0].clone();
        if energy > 0
            && machine::check_redstone(&*host, level, pos, machine::redstone_mode(&saved))
            && let Some(stack) = &card
            && let Some(multi_dim) = binding_card::card_kind(stack)
            && let Some((uuid, _)) = binding_card::bound(stack)
            && let Some(player) = host.player(uuid)
            && (multi_dim || player.level(&*host) == Some(level))
        {
            energy -= charge_player(host, uuid, CHARGING_TRANSFER.get(self.tier), energy);
        }
        machine::put(&mut saved, machine::ENERGY_KEY, Tag::Long(energy));

        let data = data(&saved, &spec, energy, card.is_some());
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
        let card = e.items.first().is_some_and(Option::is_some);
        e.data = data(&saved, &spec, energy, card);
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: 176.0,
            height: 141.0,
            // `PlayerTransmitterMenu`: the card at (4, 29), the inventory at (8, 59).
            slots: vec![compat::slot(4.0, 29.0)],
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
        GAUGE.draw_scalable_w(draw, fill, o(31.0, 6.0));
        if data.get(D_CARD).copied().unwrap_or(0) != 0 {
            ON.draw(draw, o(9.0, 5.0));
        }
        screen::draw_title(host, draw, origin, 176.0, event.block);
        let line = format!("{}/{} FE", screen::add_commas(stored), screen::num_format(capacity));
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
