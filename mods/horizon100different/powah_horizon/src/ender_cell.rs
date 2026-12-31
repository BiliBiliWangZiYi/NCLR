//! The Ender Cell: upstream's `EnderCellBlock`, `EnderCellBlockEntity`
//! (`PowahBaseEnderBlockEntity`), `EnderCellMenu` and `EnderCellScreen`,
//! seven tiers.
//!
//! It keeps no energy of its own: it reaches its owner's network on its
//! channel (`ender_net`), in any dimension. The tier sets its transfer and how
//! many of the 12 channels it may pick. A battery or energy cell put in its
//! hidden slot 0 (shift-click) is eaten and adds its capacity and charge to the
//! network (`IEnderExtender`). Each tick it charges the items in its two slots
//! and offers energy to every neighbour, while redstone allows.
//!
//! The Ender Gate (`EnderGateBlock`, `EnderGateBlockEntity`) is the same on
//! the cable's transfer, without the extender slot, as a small plate on the
//! face of an energy block: energy only through that side (`facing`), placed
//! on the first side the player looks at that has energy, and gone with it.

use std::cell::RefCell;

use mod_api::{
    BlockEntityPart, BlockState, BlockUpdateFlags, Direction, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockSide, ClientHost, ENERGY,
    EnergyHandler, Host, ItemStack, MenuButtonEvent, Screen, ScreenClickEvent, ScreenDrawEvent,
    ScreenEvent, ScreenTooltipEvent, ServerHost, SoundSource, Tag, Transaction,
};

use crate::compat;
use crate::energy_block;
use crate::ender_net::{self, MAX, Net};
use crate::machine::{self, ALL, BASE_DATA, D_CAPACITY, D_STORED, D_TRANSFER, Spec, unpack45};
use crate::screen::{self, Layout, Tex};
use crate::tier::{BATTERY_CAPACITY, BATTERY_TRANSFER, CABLE_TRANSFER, ENERGY_CELL_CAPACITY, NORMAL, TIERS, tier_of};

const SLOTS: usize = 3;
/// `TieredChannelValues.getDefault()`.
const CHANNELS: [i32; NORMAL] = [1, 2, 3, 5, 7, 9, 12];
/// Menu buttons 100 to 111 pick a channel (`SetChannelPacket`).
const BTN_CHANNEL: i32 = 100;

const D_CHANNEL: usize = BASE_DATA;
/// `data/powah/horizon/menu/ender_cell_*.json` must match.
pub(crate) const DATA_SLOTS: usize = BASE_DATA + 1;

const TEX: &str = "powah:gui/container/ender_cell";
const BG: Tex = Tex::new(TEX, 176.0, 164.0, 0.0, 0.0);
const GAUGE: Tex = Tex::new(TEX, 139.0, 37.0, 0.0, 164.0);
const BTN_ON: Tex = Tex::new(TEX, 12.0, 12.0, 176.0, 0.0);
const BTN_OFF: Tex = Tex::new(TEX, 12.0, 12.0, 188.0, 0.0);
const LAYOUT: Layout = Layout { width: 176.0, config: true, redstone: true };
/// `ARGB.color(0.4f, 0x4affde)`.
const TEXT: u32 = 0x664A_FFDE;

fn block_id(gate: bool, tier: usize) -> String {
    format!("powah:ender_{}_{}", if gate { "gate" } else { "cell" }, TIERS[tier])
}

/// `devices.ender_cells` / `ender_gates`: no capacity of their own, the
/// battery or the cable transfer.
fn spec(gate: bool, tier: usize) -> Spec {
    Spec {
        capacity: 0,
        transfer: if gate { CABLE_TRANSFER.get(tier) } else { BATTERY_TRANSFER.get(tier) },
        transfer_type: ALL,
        creative: false,
        redstone_gates_io: true,
        down_only: false,
    }
}

pub(crate) fn declare(registrar: &mut dyn mod_api::Registrar, context: &mod_api::RegistrationContext) {
    for gate in [false, true] {
        for tier in 0..NORMAL {
            declare_one(registrar, context, gate, tier);
        }
    }
}

fn declare_one(registrar: &mut dyn mod_api::Registrar, context: &mod_api::RegistrationContext, gate: bool, tier: usize) {
    {
        let id = block_id(gate, tier);
        let key = registrar.block_key(&id);
        registrar.block_container(
            &key,
            compat::container(SLOTS, vec![0, 1, 2], vec![0, 1, 2], vec![0, 1, 2], Some(id.clone())),
        );
        let s = spec(gate, tier);
        // `isEnergyPresent`: a gate only through its face.
        let present = move |asked: &compat::Asked<'_>| (!gate || through_face(asked)).then_some(());
        compat::provide(registrar, &ENERGY, &key, false, present, move |at, ()| {
            Box::new(EnderEnergy { side: at, spec: s }) as Box<dyn EnergyHandler>
        });
        registrar.menu_part(&id, EnderSlots { gate });
        if gate {
            registrar.block_part(key, GateBlock);
        }
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        if let Err(error) = registrar.block_entity_part(&kind, EnderPart { gate, tier }) {
            context.refuse(&error.to_string());
        }
        let after: energy_block::AfterPlace = if gate { place_gate } else { set_owner };
        energy_block::register_with(registrar, &id, s, None, Some(after));
    }
}

/// Whether a gate or rod is asked through its `facing`.
pub(crate) fn through_face(asked: &compat::Asked<'_>) -> bool {
    asked.side.is_some_and(|side| {
        asked.property("facing").as_deref() == Some(crate::screen::SIDE_NAMES[machine::dir_index(side)])
    })
}

/// A gate's `facing`.
pub(crate) fn facing(host: &dyn Host, state: BlockState) -> Option<Direction> {
    let s = host.block_state_string(state)?;
    let value = s.split(['[', ',', ']']).find_map(|p| p.strip_prefix("facing="))?;
    Direction::ALL.into_iter().find(|d| crate::screen::SIDE_NAMES[machine::dir_index(*d)] == value)
}

pub(crate) fn offset(pos: [i32; 3], dir: Direction) -> [i32; 3] {
    let [dx, dy, dz] = dir.normal();
    [pos[0] + dx, pos[1] + dy, pos[2] + dz]
}

/// `Direction.orderedByNearest`, then `BlockPlaceContext.getNearestLookingDirections`
/// putting the clicked face's opposite first.
pub(crate) fn looking_directions(ctx: &mod_api::PlacementContext) -> [Direction; 6] {
    use Direction::*;
    let (yaw, pitch) = compat::view(ctx);
    let f = pitch.to_radians();
    let g = -yaw.to_radians();
    let (h, i, j, k) = (f.sin(), f.cos(), g.sin(), g.cos());
    let (east, up, south) = (j > 0.0, h < 0.0, k > 0.0);
    let l = if east { j } else { -j };
    let m = if up { -h } else { h };
    let n = if south { k } else { -k };
    let (o, p) = (l * i, n * i);
    let d1 = if east { East } else { West };
    let d2 = if up { Up } else { Down };
    let d3 = if south { South } else { North };
    let [a, b, c] = if l > n {
        if m > o {
            [d2, d1, d3]
        } else if p > m {
            [d1, d3, d2]
        } else {
            [d1, d2, d3]
        }
    } else if m > p {
        [d2, d3, d1]
    } else if o > m {
        [d3, d1, d2]
    } else {
        [d3, d2, d1]
    };
    let mut dirs = vec![a, b, c, c.opposite(), b.opposite(), a.opposite()];
    if !ctx.replace_clicked {
        let first = ctx.face.opposite();
        dirs.retain(|d| *d != first);
        dirs.insert(0, first);
    }
    dirs.try_into().unwrap_or(Direction::ALL)
}

thread_local! {
    /// The sides a gate being placed may face, by its spot, from
    /// `state_for_placement` to the server's check after it is placed.
    static PLACING: RefCell<Option<([i32; 3], [Direction; 6])>> = const { RefCell::new(None) };
}

/// `canSurvive` on the server: the block at the face is a cable
/// (`IEnergyConnector`) or has energy on that side.
pub(crate) fn survives(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3], dir: Direction) -> bool {
    let at = offset(pos, dir);
    let cable = level
        .block_state(&*host, at)
        .and_then(|s| host.block_state_string(s))
        .is_some_and(|n| n.starts_with("powah:energy_cable_"));
    cable || level.capability(host, &ENERGY, at, Some(dir.opposite())).is_some()
}

/// A gate's `getStateForPlacement` on the server: the first side looked at that
/// survives; with none, the gate drops (upstream places nothing).
fn place_gate(host: &mut dyn ServerHost, event: &mod_api::OnBlockPlacedByEvent<'_>) {
    set_owner(host, event);
    place_on_energy(host, event);
}

/// `facing(context, true)` with `checkValidEnergySideProperty` (the gate, the
/// energizing rod): faces the first side looked at that survives, or drops.
/// False when it dropped.
pub(crate) fn place_on_energy(host: &mut dyn ServerHost, event: &mod_api::OnBlockPlacedByEvent<'_>) -> bool {
    let pos = event.pos;
    let Some(level) = host.level(host.dimension()) else {
        return false;
    };
    let current = facing(&*host, event.state);
    let order = PLACING
        .with(|p| p.borrow_mut().take())
        .filter(|(at, _)| *at == pos)
        .map_or(Direction::ALL, |(_, order)| order);
    let candidates = current.into_iter().chain(order);
    let Some(dir) = candidates.into_iter().find(|d| survives(host, level, pos, *d)) else {
        let _ = level.destroy_block(host, pos, true, None, false);
        return false;
    };
    if Some(dir) != current
        && let Some(name) = host.block_state_string(event.state)
        && let Some(state) = host.block_state_id(&format!(
            "{}[facing={}]",
            name.split('[').next().unwrap_or_default(),
            crate::screen::SIDE_NAMES[machine::dir_index(dir)]
        ))
    {
        let _ = level.set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
    true
}

/// `EnderGateBlock` (and `EnergizingRodBlock`): placed against what it
/// looks at, gone with it.
pub(crate) struct GateBlock;

#[mod_api::horizon_part]
impl mod_api::BlockPart for GateBlock {
    /// `facing(context, true)`: here the first side looked at that is not
    /// air; the server checks for energy once it is placed.
    fn state_for_placement(
        &self,
        host: &dyn mod_api::LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let p = event.context.pos;
        let pos = [p.x, p.y, p.z];
        let order = looking_directions(event.context);
        PLACING.with(|slot| *slot.borrow_mut() = Some((pos, order)));
        let dir = order
            .into_iter()
            .find(|d| host.block_state(offset(pos, *d)).and_then(|s| host.state_block(s)).is_some_and(|b| b != "minecraft:air"))
            .unwrap_or(order[0]);
        host.state_with_property(event.state, "facing", crate::screen::SIDE_NAMES[machine::dir_index(dir)]).map(Some)
    }

    /// `updateShape` over `canSurvive`: the block it sits on gone, it goes.
    fn update_shape(&self, host: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::UpdateShapeEvent) -> Option<BlockState> {
        let value = host.state_property(event.state, "facing")?;
        if crate::screen::SIDE_NAMES[machine::dir_index(event.direction)] != value
            || host.state_block(event.neighbour) != Some("minecraft:air")
        {
            return None;
        }
        host.block_state_id("minecraft:air")
    }
}

/// `onPlaced`: a block without an owner gets the player who placed it.
fn set_owner(host: &mut dyn ServerHost, event: &mod_api::OnBlockPlacedByEvent<'_>) {
    let Some(player) = event.placer else {
        return;
    };
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let Some(entity) = host.block_entity(level, event.pos) else {
        return;
    };
    let saved = entity.data(&*host).map(Tag::Compound);
    if saved.as_ref().and_then(ender_net::owner).is_some() {
        return;
    }
    let patch = mod_api::Compound::from([(ender_net::OWNER_KEY.into(), ender_net::owner_tag(player.uuid()))]);
    let _ = entity.merge_data(host, patch);
}

/// `IEnderExtender`: what a battery or energy cell adds, (capacity, energy).
fn extender(host: &dyn Host, stack: &ItemStack) -> Option<(i64, i64)> {
    let id = stack.item().id(host);
    let tier = tier_of(&id).filter(|&t| t < NORMAL)?;
    let capacity = if id.starts_with("powah:battery_") {
        // The port's batteries hold at most an int (`items::battery_capacity`).
        BATTERY_CAPACITY.get(tier).clamp(0, i64::from(i32::MAX))
    } else if id.starts_with("powah:energy_cell_") {
        ENERGY_CELL_CAPACITY.get(tier)
    } else {
        return None;
    };
    Some((capacity, crate::items::stored(stack)))
}

/// `canInsert`: slot 0 an extender (a gate's nothing), the others chargeable
/// items; one each.
struct EnderSlots {
    gate: bool,
}

#[mod_api::horizon_part]
impl mod_api::MenuPart for EnderSlots {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main || event.slot >= SLOTS {
            return;
        }
        event.max_stack = 1;
        let ok = if event.slot == 0 {
            !self.gate &&
            extender(host, event.stack).is_some_and(|(capacity, _)| capacity > 0)
        } else {
            crate::energy_cell::chargeable_id(&event.stack.item().id(host))
        };
        if !ok {
            event.may_place = false;
        }
    }
}

/// The network as a neighbour reaches it through one side.
struct EnderEnergy {
    side: BlockSide,
    spec: Spec,
}

impl EnderEnergy {
    /// The block's saved data, owner and channel.
    fn at(&self, host: &mut dyn ServerHost) -> Option<(Tag, Option<u128>, i32)> {
        let entity = host.block_entity(self.side.level, self.side.pos)?;
        let saved = Tag::Compound(entity.data(&*host)?);
        let owner = ender_net::owner(&saved);
        let channel = ender_net::channel(&saved);
        Some((saved, owner, channel))
    }

    /// `canReceiveEnergy`/`canExtractEnergy`: redstone, then the side.
    fn may(&self, host: &dyn Host, saved: &Tag, receive: bool) -> bool {
        if !machine::check_redstone(host, self.side.level, self.side.pos, machine::redstone_mode(saved)) {
            return false;
        }
        let Some(side) = self.side.side else {
            return true;
        };
        let t = machine::sides(saved, &self.spec)[machine::dir_index(side)];
        if receive { machine::can_receive(t) } else { machine::can_extract(t) }
    }
}

fn to_u32(v: i64) -> u32 {
    v.clamp(0, i64::from(u32::MAX)) as u32
}

impl EnergyHandler for EnderEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.at(host).map_or(0, |(_, owner, channel)| to_u32(ender_net::get(&*host, owner, channel).stored))
    }

    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        self.at(host).map_or(0, |(_, owner, channel)| to_u32(ender_net::get(&*host, owner, channel).capacity))
    }

    fn insert(&self, host: &mut dyn ServerHost, _: &Transaction, amount: u32) -> u32 {
        let Some((saved, owner, channel)) = self.at(host) else {
            return 0;
        };
        if amount == 0 || !self.may(&*host, &saved, true) {
            return 0;
        }
        let mut net = ender_net::get(&*host, owner, channel);
        let went = (net.capacity - net.stored).min(self.spec.transfer).min(i64::from(amount)).max(0);
        if went > 0 {
            net.stored += went;
            ender_net::set(&*host, owner, channel, net);
        }
        to_u32(went)
    }

    fn extract(&self, host: &mut dyn ServerHost, _: &Transaction, amount: u32) -> u32 {
        let Some((saved, owner, channel)) = self.at(host) else {
            return 0;
        };
        if amount == 0 || !self.may(&*host, &saved, false) {
            return 0;
        }
        let mut net = ender_net::get(&*host, owner, channel);
        let went = net.stored.min(self.spec.transfer).min(i64::from(amount)).max(0);
        if went > 0 {
            net.stored -= went;
            ender_net::set(&*host, owner, channel, net);
        }
        to_u32(went)
    }
}

struct EnderPart {
    gate: bool,
    tier: usize,
}

/// A gate's side config: only its face moves energy (`SideConfig.setType`
/// skips the others).
fn face_only(saved: &Tag, spec: &Spec, face: Option<Direction>) -> Tag {
    let mut masked = saved.clone();
    let mut sides = machine::sides(saved, spec);
    for (i, side) in sides.iter_mut().enumerate() {
        if face.map(machine::dir_index) != Some(i) {
            *side = machine::NONE;
        }
    }
    machine::put_sides(&mut masked, sides);
    masked
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for EnderPart {}

/// The menu's data: the network's energy as the block's own.
fn data(saved: &Tag, spec: &Spec, net: Net) -> Vec<i32> {
    let shown = Spec { capacity: net.capacity, ..*spec };
    let mut data = machine::base_data(saved, &shown, net.stored);
    data.resize(DATA_SLOTS, 0);
    data[D_CHANNEL] = ender_net::channel(saved);
    data
}

#[mod_api::horizon_part]
impl BlockEntityPart for EnderPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let spec = spec(self.gate, self.tier);
        let pos = event.pos;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let e = &mut *event.entity;
        if e.items.len() != SLOTS {
            e.items.resize(SLOTS, None);
        }
        let before_items = e.items.clone();
        let mut saved = Tag::Compound(e.nbt.clone());
        let original = saved.clone();
        if saved.get(machine::SIDES_KEY).is_none() {
            let sides = machine::sides(&saved, &spec);
            machine::put_sides(&mut saved, sides);
        }
        let owner = ender_net::owner(&saved);
        let channel = ender_net::channel(&saved);
        let face = if self.gate { level.block_state(&*host, pos).and_then(|s| facing(&*host, s)) } else { None };
        // `canSurvive` once a second: what the gate sits on lost its energy.
        if self.gate
            && level.game_time(&*host).unwrap_or(0) % 20 == 0
            && face.is_some_and(|d| !survives(host, level, pos, d))
        {
            let _ = level.destroy_block(host, pos, true, None, false);
            return;
        }

        // `onSlotChanged(0)`: an extender raises the network and is eaten.
        if let Some(stack) = e.items[0].clone()
            && !self.gate
            && owner.is_some()
            && let Some((cap, energy)) = extender(&*host, &stack)
        {
            let mut net = ender_net::get(&*host, owner, channel);
            let new_cap = net.capacity + cap;
            if cap <= MAX && new_cap > 0 && new_cap <= MAX {
                net.capacity = new_cap;
                net.stored = (energy + net.stored).min(new_cap);
                ender_net::set(&*host, owner, channel, net);
                e.items[0] = None;
                let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
                let _ = level.play_sound(host, "minecraft:entity.ender_eye.death", at, SoundSource::Blocks, 1.0, 1.0);
            }
        }

        // `postTick`: `chargeItems(1, 3) + extractFromSides`, on the network.
        let start = ender_net::get(&*host, owner, channel).stored;
        let mut energy = start;
        if owner.is_some() && energy > 0 {
            if machine::check_redstone(&*host, level, pos, machine::redstone_mode(&saved)) {
                energy -= machine::charge_items(host, &mut e.items, 1..SLOTS, spec.transfer, energy);
            }
            let sides = if self.gate { face_only(&saved, &spec, face) } else { saved.clone() };
            machine::extract_from_sides(host, level, pos, &sides, &spec, &mut energy);
            if energy != start {
                // What a neighbour on the same network did meanwhile stays.
                let mut net = ender_net::get(&*host, owner, channel);
                net.stored -= start - energy;
                ender_net::set(&*host, owner, channel, net);
            }
        }

        let net = ender_net::get(&*host, owner, channel);
        let data = data(&saved, &spec, net);
        let changed = saved != original || e.items != before_items || e.data != data;
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
        e.data = data;
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let spec = spec(self.gate, self.tier);
        let mut id = event.context.id;
        if self.gate && (0..=machine::BTN_ALL_SIDES).contains(&id) {
            // Only the face takes a type; `isAllEquals` sees only the face.
            let face = host
                .level(host.dimension())
                .and_then(|level| level.block_state(&*host, event.context.pos))
                .and_then(|s| facing(&*host, s))
                .map(|d| machine::dir_index(d) as i32);
            match face {
                Some(face) if id == face || id == machine::BTN_ALL_SIDES => id = face,
                _ => return,
            }
        }
        let e = &mut *event.entity;
        let mut saved = Tag::Compound(e.nbt.clone());
        if (BTN_CHANNEL..BTN_CHANNEL + CHANNELS[self.tier]).contains(&id) {
            machine::put(&mut saved, ender_net::CHANNEL_KEY, Tag::Int(id - BTN_CHANNEL));
        } else if !machine::menu_button(&mut saved, &spec, id) {
            return;
        }
        let net = ender_net::get(&*host, ender_net::owner(&saved), ender_net::channel(&saved));
        e.data = data(&saved, &spec, net);
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: 176.0,
            height: 164.0,
            // `EnderCellMenu`: slot 0 far below (shift-click still reaches it),
            // then (4, 4) and (4, 29); the inventory at (8, 82).
            slots: vec![compat::slot(0.0, 1000.0), compat::slot(4.0, 4.0), compat::slot(4.0, 29.0)],
            inventory_x: 8.0,
            inventory_y: 82.0,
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
        let channel = data.get(D_CHANNEL).copied().unwrap_or(0);
        let max = CHANNELS[self.tier];
        for i in 0..max {
            let btn = if i == channel { BTN_ON } else { BTN_OFF };
            btn.draw(draw, o(5.0 + i as f32 * 14.0, 55.0));
        }
        // `drawForeground`.
        screen::draw_title(host, draw, origin, 176.0, event.block);
        let line = format!("{}/{} FE", screen::add_commas(stored), screen::num_format(capacity));
        draw.text(&line, o(38.0, 13.0), TEXT, false);
        let rate = format!("{} FE/t", screen::num_format(unpack45(data, D_TRANSFER)));
        draw.text(&rate, o(38.0, 27.0), TEXT, false);
        // The channel numbers, upstream at half size; here full size, centred
        // on each button.
        for i in 1..=12 {
            let n = i.to_string();
            let color = if i <= max { 0xFF3E_8087 } else { 0x663E_8087 };
            let x = 5.0 + (i - 1) as f32 * 14.0 + (12.0 - draw.text_width(&n)) / 2.0;
            draw.text(&n, o(x, 57.0), color, false);
        }
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let [x, y] = event.at;
        if (55.0..67.0).contains(&y) {
            for i in 0..CHANNELS[self.tier] {
                let left = 5.0 + i as f32 * 14.0;
                if (left..left + 12.0).contains(&x) {
                    return Some(BTN_CHANNEL + i);
                }
            }
        }
        LAYOUT.click(event.at)
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        if let Some(lines) = LAYOUT.tooltip(host, event.at, event.data) {
            event.lines.extend(lines);
        }
    }
}
