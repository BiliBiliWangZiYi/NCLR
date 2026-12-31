//! The Energy Cables: upstream's `CableBlock`, `CableBlockEntity`, `CableNet`,
//! `CableMenu` and `CableScreen`, seven tiers.
//!
//! A cable keeps no energy. Energy put into one (through a side its config and
//! redstone allow) goes at once to the blocks around every cable of its
//! network, the touching cables of the same tier, up to the tier's transfer
//! per side: the network's cables in turn from a rotating start, each one's
//! sides in an order that shifts every tick, never back to where it came from.
//!
//! Upstream keeps each network in memory and rebuilds it when a cable comes or
//! goes; here a network is walked from the cable each time energy comes in.
//! The sides that reach a non-cable energy block (`energySides`, saved as
//! `cs`) and the arms the block shows are rechecked by the block entity every
//! few ticks, since the block's own hooks can't ask for capabilities.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockSide, BlockState,
    BlockUpdateFlags, ClientHost, Compound, Direction, ENERGY, EnergyHandler, Host, InteractionResult, LevelHost,
    LevelRef, MenuButtonEvent, Screen, ScreenClickEvent, ScreenDrawEvent, ScreenEvent,
    ScreenTooltipEvent, ServerHost, Tag, Text, Transaction,
};

use crate::compat;
use crate::machine::{self, ALL, BASE_DATA, BTN_REDSTONE, Spec, can_extract, can_receive, dir_index};
use crate::screen::{self, Tex, tr};
use crate::tier::{CABLE_TRANSFER, NORMAL, TIERS};

const PREFIX: &str = "powah:energy_cable_";
/// `NBT_ENERGY_SIDES`: the sides reaching a non-cable energy block, a bit each
/// by 3D data value.
const ENERGY_SIDES_KEY: &str = "cs";
/// The side the screen configures (`CableMenu.side`), from the click.
const GUI_SIDE_KEY: &str = "gui_side";
/// How often the block entity rechecks its sides.
const CHECK_EVERY: i64 = 4;
/// The most cables one network walk visits.
const MAX_NET: usize = 8192;

const D_GUI_SIDE: usize = BASE_DATA;
/// `data/powah/horizon/menu/energy_cable_*.json` must match.
pub(crate) const DATA_SLOTS: usize = BASE_DATA + 1;

/// The state property of each side, by 3D data value.
const PROPS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

const TEX: &str = "powah:gui/container/cable";
const BG: Tex = Tex::new(TEX, 153.0, 29.0, 0.0, 0.0);
/// `Textures.CABLE_CONFIG` by transfer type: all, out, in, off.
const CONFIG: [Tex; 4] = [
    Tex::new(TEX, 18.0, 19.0, 153.0, 0.0),
    Tex::new(TEX, 18.0, 19.0, 171.0, 0.0),
    Tex::new(TEX, 18.0, 19.0, 189.0, 0.0),
    Tex::new(TEX, 18.0, 19.0, 207.0, 0.0),
];
const CONFIG_AT: [f32; 4] = [5.0, 5.0, 18.0, 19.0];
/// `addRedstoneButton(-21, 7)` on a 153 wide screen.
const REDSTONE_AT: [f32; 4] = [134.0, 10.0, 9.0, 8.0];

fn block_id(tier: usize) -> String {
    format!("{PREFIX}{}", TIERS[tier])
}

/// `devices.cables`: no capacity, the cable transfer, both ways.
fn spec(tier: usize) -> Spec {
    Spec {
        capacity: 0,
        transfer: CABLE_TRANSFER.get(tier),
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
        compat::provide(registrar, &ENERGY, &key, false, |_| Some(()), move |at, ()| {
            Box::new(CableEnergy { side: at, tier }) as Box<dyn EnergyHandler>
        });
        registrar.block_part(key, CableBlock);
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        if let Err(error) = registrar.block_entity_part(&kind, CablePart { tier }) {
            context.refuse(&error.to_string());
        }
        let item = registrar.item_key(&id);
        registrar.item_part(item, CableItem { tier });
    }
}

fn offset(pos: [i32; 3], dir: Direction) -> [i32; 3] {
    let [dx, dy, dz] = dir.normal();
    [pos[0] + dx, pos[1] + dy, pos[2] + dz]
}

fn is_cable(name: Option<&str>) -> bool {
    name.is_some_and(|n| n.starts_with(PREFIX))
}

fn byte(saved: &Tag, key: &str) -> i32 {
    match saved.get(key) {
        Some(Tag::Byte(b)) => i32::from(*b as u8),
        Some(Tag::Int(v)) => *v,
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// The block
// ---------------------------------------------------------------------------

/// `CableBlock`: its arms (`createCableState`) and the side a click picks.
struct CableBlock;

#[mod_api::horizon_part]
impl mod_api::BlockPart for CableBlock {
    /// `getStateForPlacement`: arms to the same cables around; the block
    /// entity adds the energy blocks on its first tick.
    fn state_for_placement(
        &self,
        host: &dyn LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let own = host.state_block(event.state)?.to_owned();
        let p = event.context.pos;
        let pos = [p.x, p.y, p.z];
        let mut state = event.state;
        for dir in Direction::ALL {
            let joined = host.block_state(offset(pos, dir)).and_then(|s| host.state_block(s)) == Some(own.as_str());
            state = host.state_with_property(state, PROPS[dir_index(dir)], if joined { "true" } else { "false" })?;
        }
        Some(Some(state))
    }

    /// An arm follows a cable coming or going at once, and goes with an
    /// emptied spot; one to an energy block waits for the block entity.
    fn update_shape(&self, host: &mut dyn mod_api::LevelTicksHost, event: &mut mod_api::UpdateShapeEvent) -> Option<BlockState> {
        let own = host.state_block(event.state)?.to_owned();
        let other = host.state_block(event.neighbour)?;
        let prop = PROPS[dir_index(event.direction)];
        let value = if other == own {
            "true"
        } else if other == "minecraft:air" || is_cable(Some(other)) {
            "false"
        } else {
            return None;
        };
        host.state_with_property(event.state, prop, value)
    }

    /// `useWithoutItem`: a click on an arm that reaches no energy block does
    /// nothing; otherwise the screen configures the side clicked.
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let pos = click.pos;
        let at = click.hit.point;
        let side = hit_side([at[0] - f64::from(pos[0]), at[1] - f64::from(pos[1]), at[2] - f64::from(pos[2])]);
        let level = host.level(host.dimension())?;
        let entity = host.block_entity(level, pos)?;
        let saved = Tag::Compound(entity.data(&*host)?);
        if let Some(side) = side
            && byte(&saved, ENERGY_SIDES_KEY) & (1 << dir_index(side)) == 0
        {
            return Some(InteractionResult::Fail);
        }
        let side = side.map_or(dir_index(Direction::North), dir_index) as i32;
        let _ = entity.merge_data(host, Compound::from([(GUI_SIDE_KEY.into(), Tag::Int(side))]));
        None
    }
}

/// The Wrench in config mode on a cable: the side clicked goes to its next
/// transfer type (`SideConfig.nextType`). False when `pos` is no cable.
pub(crate) fn wrench_side(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3], hit: [f64; 3]) -> bool {
    let Some(block) = level.block_state(&*host, pos).and_then(|s| host.block_state_string(s)) else {
        return false;
    };
    let Some(tier) = block.split('[').next().and_then(|b| b.strip_prefix(PREFIX)).and_then(|t| crate::tier::TIERS[..crate::tier::NORMAL].iter().position(|x| *x == t)) else {
        return false;
    };
    let side = hit_side([hit[0] - f64::from(pos[0]), hit[1] - f64::from(pos[1]), hit[2] - f64::from(pos[2])]);
    if let Some(side) = side
        && let Some(entity) = host.block_entity(level, pos)
        && let Some(saved) = entity.data(&*host)
    {
        let spec = spec(tier);
        let mut saved = Tag::Compound(saved);
        if machine::menu_button(&mut saved, &spec, dir_index(side) as i32)
            && let Some(sides) = saved.get(machine::SIDES_KEY).cloned()
        {
            let _ = entity.merge_data(host, Compound::from([(machine::SIDES_KEY.into(), sides)]));
            let _ = level.invalidate_capabilities(host, pos);
        }
    }
    true
}

/// `CableBlock.getHitSide`, from the click's spot inside the block.
fn hit_side([x, y, z]: [f64; 3]) -> Option<Direction> {
    let inside = |v: f64, lo: f64, hi: f64| v > lo && v < hi;
    if inside(x, 0.0, 0.4) {
        Some(Direction::West)
    } else if inside(x, 0.6, 1.0) {
        Some(Direction::East)
    } else if inside(z, 0.0, 0.4) {
        Some(Direction::North)
    } else if inside(z, 0.6, 1.0) {
        Some(Direction::South)
    } else if inside(y, 0.6, 1.0) {
        Some(Direction::Up)
    } else if inside(y, 0.0, 0.4) {
        Some(Direction::Down)
    } else {
        None
    }
}

/// `PowahBaseEnergyBlock.appendHoverText` for a cable: no capacity, so the
/// transfer line only.
struct CableItem {
    tier: usize,
}

#[mod_api::horizon_part]
impl mod_api::ItemPart for CableItem {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut mod_api::TooltipEvent<'_>) {
        let rate = tr(host, "info.lollipop.fe.pet.tick", "%s FE/t")
            .replacen("%s", &screen::num_format(CABLE_TRANSFER.get(self.tier)), 1);
        let label = tr(host, "info.lollipop.max.io", "Max I/O");
        event.lines.push((Text::literal(format!("§7{label}: §8{rate}")), u32::MAX));
    }
}

// ---------------------------------------------------------------------------
// The network (`CableNet`, `CableBlockEntity.insertEnergy`)
// ---------------------------------------------------------------------------

/// A cable of the network, read once per insertion.
struct NetCable {
    pos: [i32; 3],
    energy_sides: i32,
    sides: [i32; 6],
}

/// Each network's rotating start (`startIndex`), by level and its first cable.
static START: Mutex<Option<HashMap<(LevelRef, [i32; 3]), usize>>> = Mutex::new(None);

thread_local! {
    /// The networks energy is going into now (`netInsertionGuard`).
    static INSERTING: RefCell<HashSet<(LevelRef, [i32; 3])>> = RefCell::new(HashSet::new());
}

/// `CableNet.calculateNetwork`: the same cables touching, breadth first.
fn walk(host: &dyn Host, level: LevelRef, from: [i32; 3], own: &str) -> Vec<[i32; 3]> {
    let mut seen = HashSet::from([from]);
    let mut list = vec![from];
    let mut queue = VecDeque::from([from]);
    while let Some(cur) = queue.pop_front() {
        for dir in Direction::ALL {
            let adj = offset(cur, dir);
            if seen.contains(&adj) || list.len() >= MAX_NET {
                continue;
            }
            let same = level
                .block_state(host, adj)
                .and_then(|s| host.block_state_string(s))
                .is_some_and(|n| n.split('[').next() == Some(own));
            if same {
                seen.insert(adj);
                list.push(adj);
                queue.push_back(adj);
            }
        }
    }
    list
}

struct CableEnergy {
    side: BlockSide,
    tier: usize,
}

impl EnergyHandler for CableEnergy {
    fn amount(&self, _: &mut dyn ServerHost) -> u32 {
        0
    }

    fn capacity(&self, _: &mut dyn ServerHost) -> u32 {
        0
    }

    fn extract(&self, _: &mut dyn ServerHost, _: &Transaction, _: u32) -> u32 {
        0
    }

    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, amount: u32) -> u32 {
        let Some(direction) = self.side.side else {
            return 0;
        };
        let (level, pos) = (self.side.level, self.side.pos);
        let spec = spec(self.tier);
        let Some(saved) = host.block_entity(level, pos).and_then(|e| e.data(&*host)).map(Tag::Compound) else {
            return 0;
        };
        if amount == 0
            || !machine::check_redstone(&*host, level, pos, machine::redstone_mode(&saved))
            || !can_receive(machine::sides(&saved, &spec)[dir_index(direction)])
        {
            return 0;
        }
        let Some(own) = level.block_state(&*host, pos).and_then(|s| host.block_state_string(s)) else {
            return 0;
        };
        let own = own.split('[').next().unwrap_or_default().to_owned();
        let net = walk(&*host, level, pos, &own);
        let key = (level, net.iter().copied().min().unwrap_or(pos));
        if !INSERTING.with(|i| i.borrow_mut().insert(key)) {
            return 0;
        }
        let start = {
            let mut guard = START.lock().unwrap_or_else(|e| e.into_inner());
            let map = guard.get_or_insert_with(HashMap::new);
            let slot = map.entry(key).or_insert(0);
            let start = *slot % net.len();
            *slot = start + 1;
            start
        };
        let cables: Vec<NetCable> = net[start..]
            .iter()
            .chain(&net[..start])
            .filter_map(|&p| {
                let saved = Tag::Compound(host.block_entity(level, p)?.data(&*host)?);
                Some(NetCable { pos: p, energy_sides: byte(&saved, ENERGY_SIDES_KEY), sides: machine::sides(&saved, &spec) })
            })
            .collect();
        let tick = level.game_time(&*host).unwrap_or(0).rem_euclid(6) as usize;
        let source = offset(pos, direction);
        let mut received = 0i64;
        'net: for cable in &cables {
            if cable.energy_sides == 0 {
                continue;
            }
            // `pushEnergy`.
            for i in 0..6 {
                let side = Direction::ALL[(i + tick) % 6];
                let index = dir_index(side);
                if cable.energy_sides & (1 << index) == 0 {
                    continue;
                }
                let want = (i64::from(amount) - received).min(spec.transfer);
                if want <= 0 {
                    break 'net;
                }
                if (cable.pos == pos && side == direction) || !can_extract(cable.sides[index]) {
                    continue;
                }
                let target = offset(cable.pos, side);
                if target == source {
                    continue;
                }
                if let Some(energy) = level.capability(host, &ENERGY, target, Some(side.opposite())) {
                    received += i64::from(energy.insert(host, tx, want.clamp(0, i64::from(u32::MAX)) as u32));
                }
            }
        }
        INSERTING.with(|i| i.borrow_mut().remove(&key));
        received.clamp(0, i64::from(amount)) as u32
    }
}

// ---------------------------------------------------------------------------
// The block entity
// ---------------------------------------------------------------------------

struct CablePart {
    tier: usize,
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for CablePart {}

fn data(saved: &Tag, spec: &Spec) -> Vec<i32> {
    let mut data = machine::base_data(saved, spec, 0);
    data.resize(DATA_SLOTS, 0);
    data[D_GUI_SIDE] = match saved.get(GUI_SIDE_KEY) {
        Some(Tag::Int(v)) => (*v).clamp(0, 5),
        _ => dir_index(Direction::North) as i32,
    };
    data
}

/// `neighborChanged`/`onPlace`: the sides reaching a non-cable energy block,
/// and the arms the state shows (`canAttach`).
fn check_sides(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<i32> {
    let state = level.block_state(&*host, pos)?;
    let own = host.block_state_string(state)?;
    let own = own.split('[').next().unwrap_or_default().to_owned();
    let mut energy_sides = 0;
    let mut wanted = state;
    for dir in Direction::ALL {
        let adj = offset(pos, dir);
        let name = level.block_state(&*host, adj).and_then(|s| host.block_state_string(s));
        let name = name.as_deref().map(|n| n.split('[').next().unwrap_or_default());
        let energy = !is_cable(name) && level.capability(host, &ENERGY, adj, Some(dir.opposite())).is_some();
        if energy {
            energy_sides |= 1 << dir_index(dir);
        }
        let attach = name == Some(own.as_str()) || energy;
        let next = host.block_state_string(wanted).and_then(|s| {
            let block = s.split('[').next().unwrap_or_default().to_owned();
            let props = s.split('[').nth(1).unwrap_or_default().trim_end_matches(']').to_owned();
            let props: Vec<String> = props
                .split(',')
                .filter(|p| !p.is_empty())
                .map(|p| match p.split_once('=') {
                    Some((k, _)) if k == PROPS[dir_index(dir)] => format!("{k}={attach}"),
                    _ => p.to_owned(),
                })
                .collect();
            host.block_state_id(&format!("{block}[{}]", props.join(",")))
        });
        if let Some(next) = next {
            wanted = next;
        }
    }
    if wanted != state {
        let _ = level.set_block(host, pos, wanted, BlockUpdateFlags::CLIENTS);
    }
    Some(energy_sides)
}

#[mod_api::horizon_part]
impl BlockEntityPart for CablePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let spec = spec(self.tier);
        let pos = event.pos;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let e = &mut *event.entity;
        let mut saved = Tag::Compound(e.nbt.clone());
        let original = saved.clone();
        if saved.get(machine::SIDES_KEY).is_none() {
            let sides = machine::sides(&saved, &spec);
            machine::put_sides(&mut saved, sides);
        }
        let time = level.game_time(&*host).unwrap_or(0);
        let spread = (pos[0] ^ pos[1] ^ pos[2]).rem_euclid(CHECK_EVERY as i32) as i64;
        if saved.get(ENERGY_SIDES_KEY).is_none() || (time + spread) % CHECK_EVERY == 0 {
            if let Some(sides) = check_sides(host, level, pos) {
                machine::put(&mut saved, ENERGY_SIDES_KEY, Tag::Byte(sides as i8));
            }
        }
        let data = data(&saved, &spec);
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
        e.data = data(&saved, &spec);
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: 153.0,
            height: 29.0,
            // `CableMenu` has no slots and no player inventory: Horizon always
            // places one, so it goes far below the screen.
            slots: vec![None],
            inventory_x: 8.0,
            inventory_y: 4000.0,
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
        let side = data.get(D_GUI_SIDE).copied().unwrap_or(2).clamp(0, 5) as usize;
        let t = machine::data_side(data, side).clamp(0, 3) as usize;
        CONFIG[t].draw(draw, o(CONFIG_AT[0], CONFIG_AT[1]));
        screen::draw_redstone(draw, o(REDSTONE_AT[0], REDSTONE_AT[1]), data);
        // `drawForeground`: the side's name, centred.
        let title = tr(host, &format!("info.lollipop.side.{}", screen::SIDE_NAMES[side]), screen::SIDE_FALLBACK[side]);
        let width = draw.text_width(&title);
        draw.text(&title, o(153.0 / 2.0 - width / 2.0, 10.0), 0xFF55_5555, false);
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        if hit(event.at, CONFIG_AT) {
            return Some(event.data.get(D_GUI_SIDE).copied().unwrap_or(2).clamp(0, 5));
        }
        if hit(event.at, REDSTONE_AT) {
            return Some(BTN_REDSTONE);
        }
        None
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let data = event.data;
        if hit(event.at, CONFIG_AT) {
            let side = data.get(D_GUI_SIDE).copied().unwrap_or(2).clamp(0, 5) as usize;
            let name = tr(host, &format!("info.lollipop.side.{}", screen::SIDE_NAMES[side]), screen::SIDE_FALLBACK[side]);
            event.lines.push(format!("§7{name}"));
            event.lines.push(screen::transfer_line(host, machine::data_side(data, side)));
        } else if hit(event.at, REDSTONE_AT) {
            event.lines.push(screen::redstone_line(host, data));
        }
    }
}

fn hit(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[1] >= r[1] && at[0] < r[0] + r[2] && at[1] < r[1] + r[3]
}
