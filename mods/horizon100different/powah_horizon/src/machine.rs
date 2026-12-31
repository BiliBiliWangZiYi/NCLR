//! Upstream's `lib/block` energy base: `PowahBaseBlockEntity`,
//! `PowahBaseTickingBlockEntity`, `PowahBaseEnergyStorageBlockEntity`, the
//! `Energy` buffer, `SideConfig`, `Transfer`, `Redstone` and `ChargeUtil`.
//!
//! The saved data keeps upstream's keys: `energy_stored_main_energy` (long),
//! `side_transfer_type` (int array, one `Transfer` ordinal per `Direction`
//! in 3D-data order: down, up, north, south, west, east) and `redstone_mode`
//! (`Redstone` ordinal). Sides are absolute, as upstream's.
//!
//! The block entity's menu shows its state through data slots
//! ([`base_data`]), and the screen's buttons come back as menu buttons
//! ([`menu_button`]): 0..=5 one side's next type
//! (`NextEnergyConfigPacket(side)`), 6 every side (`NextEnergyConfigPacket(6)`),
//! 7 the next redstone mode (`NextRedstoneModePacket`).

use mod_api::{
    BlockSide, Compound, Direction, ENERGY, EnergyHandler, HostTransaction, ITEM_ENERGY, ItemStack, LevelRef,
    ServerHost, Tag, Transaction,
};

// ---------------------------------------------------------------------------
// Saved data
// ---------------------------------------------------------------------------

/// `Energy.write(output, "main_energy", ..)`'s stored amount.
pub(crate) const ENERGY_KEY: &str = "energy_stored_main_energy";
/// `SideConfig.write`.
pub(crate) const SIDES_KEY: &str = "side_transfer_type";
/// `PowahBaseBlockEntity.writeSync`.
pub(crate) const REDSTONE_KEY: &str = "redstone_mode";

pub(crate) fn long(saved: &Tag, key: &str) -> i64 {
    match saved.get(key) {
        Some(Tag::Long(v)) => *v,
        Some(Tag::Int(v)) => i64::from(*v),
        _ => 0,
    }
}

pub(crate) fn int(saved: &Tag, key: &str) -> i32 {
    crate::kit::nbt::int(saved, key)
}

pub(crate) fn put(saved: &mut Tag, key: &str, value: Tag) {
    if let Tag::Compound(nbt) = saved {
        nbt.insert(key.into(), value);
    }
}

// ---------------------------------------------------------------------------
// Transfer (lib/logistics/Transfer)
// ---------------------------------------------------------------------------

pub(crate) const ALL: i32 = 0;
pub(crate) const EXTRACT: i32 = 1;
pub(crate) const RECEIVE: i32 = 2;
pub(crate) const NONE: i32 = 3;

pub(crate) const fn can_extract(t: i32) -> bool {
    matches!(t, ALL | EXTRACT)
}

pub(crate) const fn can_receive(t: i32) -> bool {
    matches!(t, ALL | RECEIVE)
}

/// `Transfer.next(type)`: the side's type after `cur` on a block whose
/// transfer type is `kind`.
pub(crate) const fn next_transfer(cur: i32, kind: i32) -> i32 {
    match kind {
        ALL => {
            if cur < 3 {
                cur + 1
            } else {
                0
            }
        }
        EXTRACT => {
            if cur != NONE {
                NONE
            } else {
                EXTRACT
            }
        }
        RECEIVE => {
            if cur != NONE {
                NONE
            } else {
                RECEIVE
            }
        }
        _ => NONE,
    }
}

/// The lang key of a transfer type (`Transfer.getDisplayName`).
pub(crate) const TRANSFER_KEYS: [&str; 4] =
    ["info.lollipop.io.mode.all", "info.lollipop.io.mode.extract", "info.lollipop.io.mode.receive", "info.lollipop.io.mode.none"];
pub(crate) const TRANSFER_FALLBACK: [&str; 4] = ["Rec/Ext", "Extract", "Receive", "Off"];

// ---------------------------------------------------------------------------
// Redstone (lib/logistics/Redstone)
// ---------------------------------------------------------------------------

pub(crate) const RS_IGNORE: i32 = 0;
pub(crate) const RS_ON: i32 = 1;
pub(crate) const RS_OFF: i32 = 2;

pub(crate) const REDSTONE_KEYS: [&str; 3] = ["info.lollipop.ignore", "info.lollipop.on", "info.lollipop.off"];
pub(crate) const REDSTONE_FALLBACK: [&str; 3] = ["Ignore", "On", "Off"];

pub(crate) fn redstone_mode(saved: &Tag) -> i32 {
    int(saved, REDSTONE_KEY).clamp(0, 2)
}

/// `PowahBaseBlockEntity.checkRedstone`.
pub(crate) fn check_redstone(host: &dyn mod_api::Host, level: LevelRef, pos: [i32; 3], mode: i32) -> bool {
    if mode == RS_IGNORE {
        return true;
    }
    let power = level.best_neighbor_signal(host, pos).unwrap_or(0) > 0;
    (power && mode == RS_ON) || (!power && mode == RS_OFF)
}

// ---------------------------------------------------------------------------
// The block entity's shape
// ---------------------------------------------------------------------------

/// What an energy block entity is: its buffer and how its sides behave.
#[derive(Clone, Copy)]
pub(crate) struct Spec {
    /// `getEnergyCapacity()`.
    pub capacity: i64,
    /// `getEnergyTransfer()`: max insert and max extract.
    pub transfer: i64,
    /// `getTransferType()`: what each side may be set to.
    pub transfer_type: i32,
    /// The creative energy cell: always full, gives without losing any.
    pub creative: bool,
    /// `canExtractEnergy`/`canReceiveEnergy` also ask `checkRedstone()`
    /// (the energy cell).
    pub redstone_gates_io: bool,
    /// `isEnergyPresent`: only the bottom face has energy (the solar panel).
    pub down_only: bool,
}

/// The stored energy (`Energy.getStored`).
pub(crate) fn energy(saved: &Tag, spec: &Spec) -> i64 {
    if spec.creative {
        return spec.capacity;
    }
    long(saved, ENERGY_KEY).clamp(0, spec.capacity)
}

/// `SideConfig.read`, `init()` when it was never saved: every side the
/// block's transfer type.
pub(crate) fn sides(saved: &Tag, spec: &Spec) -> [i32; 6] {
    match saved.get(SIDES_KEY) {
        Some(Tag::IntArray(arr)) if arr.len() == 6 => std::array::from_fn(|i| arr[i].clamp(0, 3)),
        _ => [spec.transfer_type; 6],
    }
}

pub(crate) fn put_sides(saved: &mut Tag, sides: [i32; 6]) {
    put(saved, SIDES_KEY, Tag::IntArray(sides.to_vec()));
}

pub(crate) fn dir_index(dir: Direction) -> usize {
    Direction::ALL.iter().position(|d| *d == dir).unwrap_or(0)
}

/// `canExtractEnergy(side)`: an internal query (no side) always may.
fn may_extract(host: &dyn mod_api::Host, at: &BlockSide, saved: &Tag, spec: &Spec) -> bool {
    if spec.redstone_gates_io && !check_redstone(host, at.level, at.pos, redstone_mode(saved)) {
        return false;
    }
    at.side.is_none_or(|dir| can_extract(sides(saved, spec)[dir_index(dir)]))
}

/// `canReceiveEnergy(side)`.
fn may_receive(host: &dyn mod_api::Host, at: &BlockSide, saved: &Tag, spec: &Spec) -> bool {
    if spec.redstone_gates_io && !check_redstone(host, at.level, at.pos, redstone_mode(saved)) {
        return false;
    }
    at.side.is_none_or(|dir| can_receive(sides(saved, spec)[dir_index(dir)]))
}

// ---------------------------------------------------------------------------
// The energy capability (ExternalAdapter)
// ---------------------------------------------------------------------------

/// The block's energy as a neighbour reaches it through one side.
pub(crate) struct PowahEnergy {
    pub side: BlockSide,
    pub spec: Spec,
}

impl PowahEnergy {
    fn saved(&self, host: &mut dyn ServerHost) -> Option<Tag> {
        let entity = host.block_entity(self.side.level, self.side.pos)?;
        entity.data(&*host).map(Tag::Compound)
    }

    fn store(&self, host: &mut dyn ServerHost, energy: i64) -> bool {
        let patch = Compound::from([(ENERGY_KEY.into(), Tag::Long(energy))]);
        merge_keeping_slots(host, &self.side, patch, |slots| {
            if slots.len() >= D_STORED + 3 {
                slots[D_STORED..D_STORED + 3].copy_from_slice(&pack45(energy));
            }
        })
    }
}

/// `merge_data` reloads the block entity, and a reload starts its menu data slots
/// over at zero (nothing saves them): a neighbour inserting energy or fluid after the
/// block's own tick left the open screen reading 0/0. Merge, then put the slots back
/// on the reloaded holder, with `edit` bringing the merged values into them.
pub(crate) fn merge_keeping_slots(
    host: &mut dyn ServerHost,
    side: &BlockSide,
    patch: Compound,
    edit: impl FnOnce(&mut Vec<i32>),
) -> bool {
    let Some(entity) = host.block_entity(side.level, side.pos) else {
        return false;
    };
    let slots = entity.data_slots(&*host).unwrap_or_default();
    let changed = entity.merge_data(host, patch).ok().is_some_and(|changed| changed);
    if changed && !slots.is_empty() {
        if let Some(fresh) = host.block_entity(side.level, side.pos) {
            let mut slots = slots;
            edit(&mut slots);
            let _ = fresh.set_data_slots(host, slots);
        }
    }
    changed
}

fn to_u32(v: i64) -> u32 {
    v.clamp(0, i64::from(u32::MAX)) as u32
}

impl EnergyHandler for PowahEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        self.saved(host).map_or(0, |saved| to_u32(energy(&saved, &self.spec)))
    }

    fn capacity(&self, _: &mut dyn ServerHost) -> u32 {
        to_u32(self.spec.capacity)
    }

    /// `insertEnergy`: `Energy.insertEnergy` past the side check.
    fn insert(&self, host: &mut dyn ServerHost, _: &Transaction, amount: u32) -> u32 {
        let Some(saved) = self.saved(host) else {
            return 0;
        };
        if amount == 0 || !may_receive(&*host, &self.side, &saved, &self.spec) {
            return 0;
        }
        let stored = energy(&saved, &self.spec);
        let went = (self.spec.capacity - stored).min(self.spec.transfer).min(i64::from(amount)).max(0);
        if went == 0 || self.spec.creative {
            return 0;
        }
        if self.store(host, stored + went) { to_u32(went) } else { 0 }
    }

    /// `extractEnergy`: the creative cell gives whatever is asked.
    fn extract(&self, host: &mut dyn ServerHost, _: &Transaction, amount: u32) -> u32 {
        if self.spec.creative {
            return amount;
        }
        let Some(saved) = self.saved(host) else {
            return 0;
        };
        if amount == 0 || !may_extract(&*host, &self.side, &saved, &self.spec) {
            return 0;
        }
        let stored = energy(&saved, &self.spec);
        let took = stored.min(self.spec.transfer).min(i64::from(amount)).max(0);
        if took == 0 {
            return 0;
        }
        if self.store(host, stored - took) { to_u32(took) } else { 0 }
    }
}

// ---------------------------------------------------------------------------
// Ticking helpers
// ---------------------------------------------------------------------------

/// `extractFromSides`: offer up to the transfer rate to each side that may
/// extract, in `Direction` order. Takes what went from `energy` (not on the
/// creative cell). Returns the total.
pub(crate) fn extract_from_sides(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    saved: &Tag,
    spec: &Spec,
    energy: &mut i64,
) -> i64 {
    let mut extracted = 0;
    let side_types = sides(saved, spec);
    let redstone_ok = !spec.redstone_gates_io || check_redstone(&*host, level, pos, redstone_mode(saved));
    for dir in Direction::ALL {
        let amount = spec.transfer.min(*energy);
        if amount <= 0 {
            return extracted;
        }
        if !redstone_ok || !can_extract(side_types[dir_index(dir)]) || (spec.down_only && dir != Direction::Down) {
            continue;
        }
        let [dx, dy, dz] = dir.normal();
        let at = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        let Some(target) = level.capability(host, &ENERGY, at, Some(dir.opposite())) else {
            continue;
        };
        let went = host
            .transaction(|host, tx| Ok::<u32, ()>(target.insert(host, tx, to_u32(amount))))
            .unwrap_or(0);
        let went = i64::from(went);
        extracted += went;
        if !spec.creative {
            *energy -= went;
        }
    }
    extracted
}

/// `ChargeUtil.chargeItemsInInventory`: each stack in `slots` that answers
/// item energy takes up to `per_slot`, `energy` in all. Returns what went;
/// the caller takes it from its buffer.
pub(crate) fn charge_items(
    host: &mut dyn ServerHost,
    items: &mut [Option<ItemStack>],
    slots: std::ops::Range<usize>,
    per_slot: i64,
    energy: i64,
) -> i64 {
    let mut charged = 0;
    for slot in slots {
        let budget = per_slot.min(energy - charged);
        if budget <= 0 {
            break;
        }
        let Some(stack) = items.get(slot).cloned().flatten() else {
            continue;
        };
        let (went, after) = transfer_item(host, stack, budget, true);
        if went > 0 {
            items[slot] = after;
            charged += went;
        }
    }
    charged
}

/// `ChargeUtil.dischargeItemsInInventory` over `slots`: what came out, at
/// most `per_slot` each and `room` in all.
pub(crate) fn discharge_items(
    host: &mut dyn ServerHost,
    items: &mut [Option<ItemStack>],
    slots: std::ops::Range<usize>,
    per_slot: i64,
    room: i64,
) -> i64 {
    let mut got = 0;
    for slot in slots {
        let budget = per_slot.min(room - got);
        if budget <= 0 {
            break;
        }
        let Some(stack) = items.get(slot).cloned().flatten() else {
            continue;
        };
        let (went, after) = transfer_item(host, stack, budget, false);
        if went > 0 {
            items[slot] = after;
            got += went;
        }
    }
    got
}

/// Charge (`insert`) or drain one stack held outside the world through its
/// item energy: what moved and the stack after.
fn transfer_item(host: &mut dyn ServerHost, stack: ItemStack, budget: i64, insert: bool) -> (i64, Option<ItemStack>) {
    let result = host.transaction(|host, tx| -> Result<(i64, Option<ItemStack>), ()> {
        let place = host.scratch_stack(tx, stack).ok().flatten().ok_or(())?;
        let Some(cap) = place.capability(host, &ITEM_ENERGY) else {
            return Err(());
        };
        let went = if insert { cap.insert(host, tx, to_u32(budget)) } else { cap.extract(host, tx, to_u32(budget)) };
        if went == 0 {
            return Err(());
        }
        let after = host.scratch_take(tx, &place);
        Ok((i64::from(went), after))
    });
    result.unwrap_or((0, None))
}

/// `ChargeUtil.isChargeableItem` for a stack in a slot rule (server side).
pub(crate) fn is_chargeable(host: &mut dyn ServerHost, stack: &ItemStack) -> bool {
    // Always aborted: the stack only stands in for the check.
    host.transaction(|host, tx| -> Result<bool, bool> {
        let Some(place) = host.scratch_stack(tx, stack.clone()).ok().flatten() else {
            return Err(false);
        };
        let ok = place.capability(host, &ITEM_ENERGY).is_some_and(|cap| cap.capacity(host) > 0);
        Err(ok)
    })
    .unwrap_or_else(|b| b)
}

// ---------------------------------------------------------------------------
// Menu data and buttons
// ---------------------------------------------------------------------------

/// A value up to 2^45 - 1 in three 15-bit data slots, low first.
pub(crate) fn pack45(v: i64) -> [i32; 3] {
    let v = v.clamp(0, (1 << 45) - 1);
    [(v & 0x7FFF) as i32, ((v >> 15) & 0x7FFF) as i32, ((v >> 30) & 0x7FFF) as i32]
}

pub(crate) fn unpack45(data: &[i32], at: usize) -> i64 {
    let d = |i: usize| i64::from(data.get(at + i).copied().unwrap_or(0) & 0x7FFF);
    d(0) | (d(1) << 15) | (d(2) << 30)
}

/// Data slots shared by every energy screen.
pub(crate) const D_STORED: usize = 0;
pub(crate) const D_CAPACITY: usize = 3;
pub(crate) const D_TRANSFER: usize = 6;
/// Six 2-bit transfer types, down first.
pub(crate) const D_SIDES: usize = 9;
pub(crate) const D_REDSTONE: usize = 10;
/// Bit 0 creative, bits 1..=2 the block's transfer type.
pub(crate) const D_FLAGS: usize = 11;
pub(crate) const BASE_DATA: usize = 12;

pub(crate) fn base_data(saved: &Tag, spec: &Spec, energy: i64) -> Vec<i32> {
    let side_types = sides(saved, spec);
    let packed = side_types.iter().enumerate().fold(0, |acc, (i, t)| acc | ((t & 3) << (i * 2)));
    let mut data = Vec::with_capacity(BASE_DATA);
    data.extend(pack45(energy));
    data.extend(pack45(spec.capacity));
    data.extend(pack45(spec.transfer));
    data.push(packed);
    data.push(redstone_mode(saved));
    data.push(i32::from(spec.creative) | ((spec.transfer_type & 3) << 1));
    data
}

pub(crate) fn data_side(data: &[i32], i: usize) -> i32 {
    (data.get(D_SIDES).copied().unwrap_or(0) >> (i * 2)) & 3
}

pub(crate) const BTN_ALL_SIDES: i32 = 6;
pub(crate) const BTN_REDSTONE: i32 = 7;

/// `NextEnergyConfigPacket` and `NextRedstoneModePacket` on the server.
/// True when the button was one of these.
pub(crate) fn menu_button(saved: &mut Tag, spec: &Spec, id: i32) -> bool {
    match id {
        0..=5 => {
            let mut s = sides(saved, spec);
            let next = next_transfer(s[id as usize], spec.transfer_type);
            set_side(&mut s, spec, id as usize, next);
            put_sides(saved, s);
        }
        BTN_ALL_SIDES => {
            let mut s = sides(saved, spec);
            // `isAllEquals` compares sides 1..6 (upstream skips down).
            let first = s[1];
            if (1..6).all(|i| s[i] == first) {
                for i in 0..6 {
                    let next = next_transfer(s[i], spec.transfer_type);
                    set_side(&mut s, spec, i, next);
                }
            } else {
                for i in 0..6 {
                    set_side(&mut s, spec, i, ALL);
                }
            }
            put_sides(saved, s);
        }
        BTN_REDSTONE => {
            let next = (redstone_mode(saved) + 1) % 3;
            put(saved, REDSTONE_KEY, Tag::Int(next));
        }
        _ => return false,
    }
    true
}

/// `SideConfig.setType`: nothing changes on a block that moves no energy.
fn set_side(s: &mut [i32; 6], spec: &Spec, i: usize, t: i32) {
    if spec.transfer_type != NONE {
        s[i] = t;
    }
}
