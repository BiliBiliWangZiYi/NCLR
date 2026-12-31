// Pure pipe logic for Modern Dynamics (standalone crate lib, injected as
// `crate::game::moderndynamics`). No game access lives here.
//
// Upstream's pipes move nothing by themselves: an attachment on one of six
// sides moves the resource. An `extractor` pulls up to `ITEMS_PER_OPERATION`
// items from the inventory on its side, every `OPERATION_TICK_DELAY` ticks, and
// inserts them into the inventories at the network's other endpoints, nearest
// first (`RoutingMode.CLOSEST`, the default); an `attractor` is the reverse — it
// pulls from the network's other inventories into the inventory on its side.
// A fluid pipe moves millibuckets through its own saved tank at
// `FLUID_PER_TICK`, banking an unused allowance so a whole cauldron level can
// be moved. Connections are per side: another pipe of the same kind continues
// the network, a container of the matching capability is an endpoint, anything
// else is not connected.

use std::collections::BTreeSet;

/// One of a pipe's six sides, in vanilla's `Direction.values()` order.
pub type Face = usize;

/// A block position, as the glue reads it from the level.
pub type Pos = [i32; 3];

pub const FACE_COUNT: usize = 6;

pub const DOWN: Face = 0;
pub const UP: Face = 1;
pub const NORTH: Face = 2;
pub const SOUTH: Face = 3;
pub const WEST: Face = 4;
pub const EAST: Face = 5;

/// `Direction.values()`'s names, which are also the block's state properties.
pub const FACE_NAMES: [&str; FACE_COUNT] = ["down", "up", "north", "south", "west", "east"];

/// Upstream `UpgradeContainer::getItemsPerOperation` with no upgrades: the
/// most items one extraction operation takes.
pub const ITEMS_PER_OPERATION: u32 = 4;

/// Upstream `UpgradeContainer::getItemOperationTickDelay` with no upgrades:
/// the ticks between two extraction operations.
pub const OPERATION_TICK_DELAY: u64 = 40;

/// The most fluid one attachment side moves per tick, unupgraded: upstream
/// `Constants.Fluids.BASE_IO` (`FluidType.BUCKET_VOLUME / 50`, 20 mB).
pub const FLUID_PER_TICK: u32 = 20;

/// The fluid one pipe saves: upstream `Constants.Fluids.CAPACITY`, one bucket.
pub const FLUID_CAPACITY: u32 = 1000;

/// The most one side's unused allowance banks: upstream `TransferLimits`'
/// buffer (`FluidType.BUCKET_VOLUME`), so a cauldron's whole level can be taken.
pub const FLUID_CREDIT_MAX: u32 = 1000;

/// One energy cable tier: upstream `MICableTier`'s base EU, whose `getMax()`
/// (base x 8) is both one cable's buffer and the most one side moves per tick
/// (`getMaxConnectionTransfer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CableTier {
    /// 32 EU: the LV cable.
    Lv,
    /// 128 EU: the MV cable.
    Mv,
    /// 1,024 EU: the HV cable.
    Hv,
    /// 8,192 EU: the EV cable.
    Ev,
    /// 128,000,000 EU: the superconductor cable.
    Superconductor,
}

impl CableTier {
    /// Every tier, weakest first.
    pub const ALL: [CableTier; 5] = [
        CableTier::Lv,
        CableTier::Mv,
        CableTier::Hv,
        CableTier::Ev,
        CableTier::Superconductor,
    ];

    /// The word the cable's id and a readout use (`lv`).
    pub const fn name(self) -> &'static str {
        match self {
            CableTier::Lv => "lv",
            CableTier::Mv => "mv",
            CableTier::Hv => "hv",
            CableTier::Ev => "ev",
            CableTier::Superconductor => "superconductor",
        }
    }

    /// The energy one cable of this tier holds (`MICableTier.getMax()`).
    pub const fn capacity(self) -> u32 {
        match self {
            CableTier::Lv => 256,
            CableTier::Mv => 1024,
            CableTier::Hv => 8192,
            CableTier::Ev => 65_536,
            CableTier::Superconductor => 1_024_000_000,
        }
    }

    /// The most one side moves per tick: upstream's `getMaxConnectionTransfer`,
    /// the same number as the capacity.
    pub const fn transfer(self) -> u32 {
        self.capacity()
    }

    /// The tier a name picks (`lv`), if it names one.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tier| tier.name() == name)
    }
}

/// The energy a saved cable holds: never negative, never above its tier's
/// capacity (upstream `readNbt`'s `Math.max(0, Math.min(saved, getMaxEnergy()))`).
pub fn clamp_energy(saved: i32, capacity: u32) -> u32 {
    u32::try_from(saved).unwrap_or(0).min(capacity)
}

/// How much room a buffer of `capacity` has left with `stored` in it.
pub fn room(capacity: u32, stored: u32) -> u32 {
    capacity.saturating_sub(stored)
}

/// How much one transfer moves: what the side's rate, the source and the
/// destination's room allow.
pub fn transferable(rate: u32, available: u32, room: u32) -> u32 {
    rate.min(available).min(room)
}

/// Split `stored` across nodes by capacity, as upstream `EnergyCache.doSeparate`
/// does: the lowest capacity first, each taking
/// `min(its capacity, what is left / nodes left)`, so an equal network shares
/// equally and a full node passes the rest on. Callers keep `stored` within the
/// capacities' sum; anything beyond it is dropped, as upstream's would be.
pub fn separate(stored: u32, capacities: &[u32]) -> Vec<u32> {
    let mut order: Vec<usize> = (0..capacities.len()).collect();
    order.sort_unstable_by_key(|&index| (capacities[index], index));
    let mut shares = vec![0u32; capacities.len()];
    let mut left = stored;
    for (done, &index) in order.iter().enumerate() {
        let nodes = (capacities.len() - done) as u32;
        let share = capacities[index].min(left / nodes.max(1));
        shares[index] = share;
        left -= share;
    }
    shares
}

/// Every face's connection bit, for [`connection_bits`]' `u8`.
const ALL_FACES: u8 = (1 << FACE_COUNT) - 1;

/// The most pipes one network walk visits before it stops and says it is
/// incomplete. Upstream has no cap: a pipe line long enough to be a server-thread
/// stall is a griefed or machine-built network, not a design, so one operation
/// walks at most this many pipes and moves items to the endpoints it found. The
/// number is the campaign's budget for one synchronous graph walk (review
/// 1202-moderndynamics: "budget graph traversal").
pub const MAX_NETWORK_PIPES: usize = 256;

/// The operator level `/moderndynamics attach|detach` requires: level 2, "game
/// masters", the level `/setblock` and `/fill` need. The two sides edit another
/// player's pipe from any distance, so they are administrative (review
/// 1202-moderndynamics: "restrict the administrative paths to operators").
pub const ADMIN_LEVEL: u8 = 2;

/// Whether a command source's permission level may run the administrative sides.
pub const fn may_administer(level: u8) -> bool {
    level >= ADMIN_LEVEL
}

/// The side opposite `face`, as `Direction.getOpposite()` gives it (the pairs are
/// `down`/`up`, `north`/`south`, `west`/`east`).
pub const fn opposite(face: Face) -> Face {
    if face < FACE_COUNT { face ^ 1 } else { face }
}

/// The face's unit vector, as `Direction.normal()` gives it.
pub const fn face_normal(face: Face) -> [i32; 3] {
    match face {
        DOWN => [0, -1, 0],
        UP => [0, 1, 0],
        NORTH => [0, 0, -1],
        SOUTH => [0, 0, 1],
        WEST => [-1, 0, 0],
        EAST => [1, 0, 0],
        _ => [0, 0, 0],
    }
}

/// The position one step from `pos` through `face`.
pub const fn step(pos: Pos, face: Face) -> Pos {
    let [dx, dy, dz] = face_normal(face);
    [pos[0] + dx, pos[1] + dy, pos[2] + dz]
}

/// The face a state property or command names (`down`..`east`), if it names one.
pub fn face_named(name: &str) -> Option<Face> {
    FACE_NAMES.iter().position(|known| *known == name)
}

/// What a side of a pipe reaches, read from the block beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neighbour {
    /// Air, or a block that is neither a pipe nor an item container.
    Nothing,
    /// Another item pipe, which the network continues through.
    Pipe,
    /// A block with an item container reachable from the touching side.
    Inventory,
}

/// The drawn connection state: a side connects to another pipe or to a
/// container, as upstream's `pipeConnections | inventoryConnections` does.
pub fn connection_bits(neighbours: [Neighbour; FACE_COUNT]) -> u8 {
    neighbours
        .iter()
        .enumerate()
        .filter(|(_, neighbour)| matches!(neighbour, Neighbour::Pipe | Neighbour::Inventory))
        .fold(0, |bits, (face, _)| bits | (1 << face))
}

/// Whether `face` is connected in a state from [`connection_bits`].
pub fn is_connected(bits: u8, face: Face) -> bool {
    face < FACE_COUNT && bits & (1 << face) != 0
}

/// The water tick delay a waterlogged pipe schedules: vanilla
/// `Fluids.WATER.getTickDelay` is 5 ticks.
pub const WATER_TICK_DELAY: i32 = 5;

/// What the fluid at a placement position is, as the waterlogged rule reads it:
/// upstream compares the fluid state's type with `Fluids.WATER`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementFluid {
    /// No fluid at the position.
    None,
    /// The water fluid, which waterlogs a pipe placed into it.
    Water,
    /// Any other fluid: lava, a mod's, or flowing water's own key.
    Other,
}

/// Whether a pipe placed into `fluid` is waterlogged: upstream
/// `PipeBlock.getStateForPlacement` sets `WATERLOGGED` exactly when
/// `fluidState.getType() == Fluids.WATER`.
pub const fn placement_waterlogged(fluid: PlacementFluid) -> bool {
    matches!(fluid, PlacementFluid::Water)
}

/// The water tick a shape update schedules, or none for a dry pipe: upstream
/// `SimpleWaterloggedBlock.updateShape` schedules `Fluids.WATER` at its tick
/// delay for a waterlogged state.
pub const fn water_tick(waterlogged: bool) -> Option<i32> {
    if waterlogged {
        Some(WATER_TICK_DELAY)
    } else {
        None
    }
}

/// The attachments a pipe's side can carry: upstream's IO attachments
/// (`EXTRACTOR`, `ATTRACTOR`, `FILTER`) plus the inhibitor, which is not an IO
/// attachment but a path-weight one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentKind {
    /// Pulls items out of the inventory on its side into the network.
    Extractor,
    /// Pulls items out of the network into the inventory on its side.
    Attractor,
    /// Gates what may enter the inventory on its side, by its saved list.
    Filter,
    /// Demotes paths through its side, so they are taken last.
    Inhibitor,
}

impl AttachmentKind {
    /// The word a command or a state readout names this kind by.
    pub const fn name(self) -> &'static str {
        match self {
            AttachmentKind::Extractor => "extractor",
            AttachmentKind::Attractor => "attractor",
            AttachmentKind::Filter => "filter",
            AttachmentKind::Inhibitor => "inhibitor",
        }
    }

    /// The kind a command names, if it names one.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "extractor" => Some(AttachmentKind::Extractor),
            "attractor" => Some(AttachmentKind::Attractor),
            "filter" => Some(AttachmentKind::Filter),
            "inhibitor" => Some(AttachmentKind::Inhibitor),
            _ => None,
        }
    }

    /// The title its attachment screen opens with: upstream's item display
    /// name, capitalised.
    pub const fn title(self) -> &'static str {
        match self {
            AttachmentKind::Extractor => "Extractor",
            AttachmentKind::Attractor => "Attractor",
            AttachmentKind::Filter => "Filter",
            AttachmentKind::Inhibitor => "Inhibitor",
        }
    }
}

/// The attachments a pipe carries, one per side at most (upstream's node host
/// keeps one attachment per side), as one bit mask per kind: the saved form is
/// one int per kind, so a pipe from an older slice keeps its attachments.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Attachments {
    extractors: u8,
    attractors: u8,
    filters: u8,
    inhibitors: u8,
}

impl Attachments {
    /// No attachment on any side, as a freshly placed pipe.
    pub const fn new() -> Self {
        Attachments {
            extractors: 0,
            attractors: 0,
            filters: 0,
            inhibitors: 0,
        }
    }

    /// Whether the pipe carries no attachment at all.
    pub const fn is_empty(&self) -> bool {
        self.extractors == 0 && self.attractors == 0 && self.filters == 0 && self.inhibitors == 0
    }

    /// Whether `face` carries an attachment of any kind.
    pub const fn has(&self, face: Face) -> bool {
        self.kind(face).is_some()
    }

    /// The attachment on `face`, if any.
    pub const fn kind(&self, face: Face) -> Option<AttachmentKind> {
        if face >= FACE_COUNT {
            return None;
        }
        let bit = 1 << face;
        if self.extractors & bit != 0 {
            Some(AttachmentKind::Extractor)
        } else if self.attractors & bit != 0 {
            Some(AttachmentKind::Attractor)
        } else if self.filters & bit != 0 {
            Some(AttachmentKind::Filter)
        } else if self.inhibitors & bit != 0 {
            Some(AttachmentKind::Inhibitor)
        } else {
            None
        }
    }

    /// The attachments with `face` carrying `kind`, replacing whatever was
    /// there: one attachment per side.
    pub const fn with(self, face: Face, kind: Option<AttachmentKind>) -> Self {
        if face >= FACE_COUNT {
            return self;
        }
        let bit = 1 << face;
        let mut next = Attachments {
            extractors: self.extractors & !bit,
            attractors: self.attractors & !bit,
            filters: self.filters & !bit,
            inhibitors: self.inhibitors & !bit,
        };
        match kind {
            Some(AttachmentKind::Extractor) => next.extractors |= bit,
            Some(AttachmentKind::Attractor) => next.attractors |= bit,
            Some(AttachmentKind::Filter) => next.filters |= bit,
            Some(AttachmentKind::Inhibitor) => next.inhibitors |= bit,
            None => {}
        }
        next
    }

    /// Whether an inventory beside this side can be a path target: upstream's
    /// `allowsItemConnection`, which is false for a servo only. An extractor
    /// pulls out of its side, so that side is never also a destination; an
    /// attractor's side is where the network's items are pushed.
    pub const fn accepts_endpoints(&self, face: Face) -> bool {
        !matches!(self.kind(face), Some(AttachmentKind::Extractor))
    }

    /// Whether the attachment on `face` stops the pipe network from continuing
    /// into a pipe beside it. The port's rule for the two moving attachments
    /// (slices 1-2); upstream's node connections ignore attachments entirely
    /// (only the wrench's blacklist cuts one), so that is a recorded deviation.
    /// A filter and an inhibitor never cut a connection: they gate what enters
    /// an inventory and weigh a path, and a cut network would make the weight
    /// meaningless.
    pub const fn blocks_pipe_connection(&self, face: Face) -> bool {
        matches!(
            self.kind(face),
            Some(AttachmentKind::Extractor | AttachmentKind::Attractor)
        )
    }

    /// The extractor mask the block entity saves.
    pub const fn extractor_mask(&self) -> i32 {
        self.extractors as i32
    }

    /// The attractor mask the block entity saves.
    pub const fn attractor_mask(&self) -> i32 {
        self.attractors as i32
    }

    /// The filter mask the block entity saves.
    pub const fn filter_mask(&self) -> i32 {
        self.filters as i32
    }

    /// The inhibitor mask the block entity saves.
    pub const fn inhibitor_mask(&self) -> i32 {
        self.inhibitors as i32
    }

    /// Restore the four masks the getters above wrote. Bits past the six sides
    /// are dropped, a value that is not a mask at all falls back to none, and a
    /// side that a damaged save puts in several masks keeps the oldest kind
    /// (extractor, then attractor, then filter) so a side never carries two.
    pub fn from_saved(extractors: i32, attractors: i32, filters: i32, inhibitors: i32) -> Self {
        let mask = |value: i32| u8::try_from(value).map_or(0, |mask| mask & ALL_FACES);
        let extractors = mask(extractors);
        let attractors = mask(attractors) & !extractors;
        let filters = mask(filters) & !(extractors | attractors);
        let inhibitors = mask(inhibitors) & !(extractors | attractors | filters);
        Attachments {
            extractors,
            attractors,
            filters,
            inhibitors,
        }
    }
}

/// A pipe's connection blacklist: one bit per side the wrench turned off
/// (upstream `PipeBlockEntity.connectionBlacklist`). A blacklisted side joins
/// neither pipe nor inventory connections, and the walk does not cross it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Blacklist {
    mask: u8,
}

impl Blacklist {
    /// No side blacklisted, as a freshly placed pipe.
    pub const fn new() -> Self {
        Blacklist { mask: 0 }
    }

    /// The saved form: bits past the six sides are dropped and a value that is
    /// not a mask falls back to none, as the attachments' saved masks do.
    pub fn from_saved(saved: i32) -> Self {
        let mask = u8::try_from(saved).map_or(0, |mask| mask & ALL_FACES);
        Blacklist { mask }
    }

    /// The int the block entity saves.
    pub const fn mask(&self) -> i32 {
        self.mask as i32
    }

    /// Whether no side is blacklisted.
    pub const fn is_empty(&self) -> bool {
        self.mask == 0
    }

    /// Whether `face` is blacklisted.
    pub const fn blocked(&self, face: Face) -> bool {
        face < FACE_COUNT && self.mask & (1 << face) != 0
    }

    /// Blacklists `face`.
    pub fn block(&mut self, face: Face) {
        if face < FACE_COUNT {
            self.mask |= 1 << face;
        }
    }

    /// Re-enables `face`.
    pub fn clear(&mut self, face: Face) {
        if face < FACE_COUNT {
            self.mask &= !(1 << face);
        }
    }

    /// Flips `face`: the wrench's second click re-enables a side.
    pub fn toggle(&mut self, face: Face) {
        if face < FACE_COUNT {
            self.mask ^= 1 << face;
        }
    }

    /// The neighbours with every blacklisted side read as nothing, which is
    /// upstream's `inventoryConnections = ALL - (pipeConnections | blacklist)`:
    /// a blocked side is neither a pipe continuation nor an inventory endpoint.
    pub fn mask_neighbours(self, neighbours: [Neighbour; FACE_COUNT]) -> [Neighbour; FACE_COUNT] {
        std::array::from_fn(|face| {
            if self.blocked(face) {
                Neighbour::Nothing
            } else {
                neighbours[face]
            }
        })
    }
}

/// What a wrench click on one side of a pipe does (upstream
/// `PipeBlockEntity.useItemOn`): an attachment there is taken off first, a
/// blacklisted side is re-enabled, and any other side is blacklisted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrenchAction {
    /// Take the attachment on the side off.
    Remove(AttachmentKind),
    /// Disable the side's connection.
    Block,
    /// Re-enable the side's connection.
    Unblock,
}

/// The wrench's decision for one side, from what the pipe carries there.
pub fn wrench_action(attachments: &Attachments, blacklist: Blacklist, face: Face) -> WrenchAction {
    match attachments.kind(face) {
        Some(kind) => WrenchAction::Remove(kind),
        None if blacklist.blocked(face) => WrenchAction::Unblock,
        None => WrenchAction::Block,
    }
}

/// The filter slots a side has with no upgrades: upstream
/// `UpgradeContainer.getFilterSize`'s base (`3 + addFilterSlots`).
pub const FILTER_SLOTS: usize = 3;

/// The most filter slots upgrades can grow a side to: upstream
/// `Constants.Upgrades.MAX_FILTER`.
pub const MAX_FILTER: u32 = 15;

/// The upgrade stacks one attachment holds: upstream `AttachedIo.UPGRADE_SLOTS`.
pub const UPGRADE_SLOTS: usize = 4;

/// One side's row of the attachment screen: its filter slots (at most
/// [`MAX_FILTER`]) and then its [`UPGRADE_SLOTS`] upgrade slots.
pub const ROW_SLOTS: usize = MAX_FILTER as usize + UPGRADE_SLOTS;

/// The attachment screen's container: one [`ROW_SLOTS`] row per side.
pub const SCREEN_SLOTS: usize = FACE_COUNT * ROW_SLOTS;

/// The attachment screen's slot of one side and filter index: sides in
/// `Direction.values()` order, one row each (`side_slot(SOUTH, 0) == 3 * 19`).
pub const fn side_slot(face: Face, index: usize) -> usize {
    face * ROW_SLOTS + index
}

/// The attachment screen's slot of one side and upgrade index, after that
/// side's filter slots.
pub const fn upgrade_slot(face: Face, index: usize) -> usize {
    face * ROW_SLOTS + MAX_FILTER as usize + index
}

/// The side and filter index a screen slot belongs to, or `None` for a slot
/// that is not a filter slot (an upgrade slot, or the player's inventory).
pub const fn slot_side(slot: usize) -> Option<(Face, usize)> {
    if slot >= SCREEN_SLOTS || slot % ROW_SLOTS >= MAX_FILTER as usize {
        return None;
    }
    Some((slot / ROW_SLOTS, slot % ROW_SLOTS))
}

/// The side and upgrade index a screen slot belongs to, or `None` for a slot
/// that is not an upgrade slot.
pub const fn slot_upgrade(slot: usize) -> Option<(Face, usize)> {
    if slot >= SCREEN_SLOTS || slot % ROW_SLOTS < MAX_FILTER as usize {
        return None;
    }
    Some((slot / ROW_SLOTS, slot % ROW_SLOTS - MAX_FILTER as usize))
}

/// Which items a filter passes, upstream's `FilterInversionMode`: a whitelist
/// passes only what it lists, a blacklist passes everything else (and an empty
/// blacklist passes all, upstream's default).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FilterMode {
    /// Only the listed items pass.
    Whitelist,
    /// Everything but the listed items passes (the default).
    #[default]
    Blacklist,
}

impl FilterMode {
    /// The word a command or a readout names this mode by.
    pub const fn name(self) -> &'static str {
        match self {
            FilterMode::Whitelist => "whitelist",
            FilterMode::Blacklist => "blacklist",
        }
    }

    /// The mode a command names, if it names one.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "whitelist" => Some(FilterMode::Whitelist),
            "blacklist" => Some(FilterMode::Blacklist),
            _ => None,
        }
    }
}

/// How a side's attachment follows the pipe's redstone signal (upstream
/// `RedstoneMode`): `IGNORED` always runs, `HIGH` only while the pipe is powered
/// and `LOW` only while it is not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RedstoneMode {
    /// Runs whatever the signal (upstream's default).
    #[default]
    Ignored,
    /// Runs only while the pipe has a neighbour signal.
    High,
    /// Runs only while it has none.
    Low,
}

impl RedstoneMode {
    /// The word a command, a saved string or a readout names this mode by.
    pub const fn name(self) -> &'static str {
        match self {
            RedstoneMode::Ignored => "ignored",
            RedstoneMode::High => "high",
            RedstoneMode::Low => "low",
        }
    }

    /// The mode a command or a saved string names, if it names one.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "ignored" => Some(RedstoneMode::Ignored),
            "high" => Some(RedstoneMode::High),
            "low" => Some(RedstoneMode::Low),
            _ => None,
        }
    }

    /// Whether an attachment with this mode may operate, given whether the pipe
    /// has a neighbour signal: upstream `AttachedIo.isEnabledViaRedstone`.
    pub const fn allows(self, powered: bool) -> bool {
        match self {
            RedstoneMode::Ignored => true,
            RedstoneMode::High => powered,
            RedstoneMode::Low => !powered,
        }
    }
}

/// Whether a transfer may end at a side carrying an attachment with `mode`:
/// upstream gates insertion at a destination attachment by the same
/// `AttachedIo.isEnabledViaRedstone` check as the moving one (`ItemHost` travel
/// end), and a side with no attachment is always open.
pub const fn destination_allows(attached: bool, mode: RedstoneMode, powered: bool) -> bool {
    !attached || mode.allows(powered)
}

/// An id as a readout prints it: vanilla's namespace is left out, a mod's is kept.
pub fn short_id(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id)
}

/// Whether a filter tells items apart by their components, upstream
/// `FilterNbtMode`: `RESPECT_NBT` compares whole stacks (item and component
/// patch), `IGNORE_NBT` matches the item id alone. A saved `IGNORE_NBT` answers
/// only while an upgrade allows the advanced behaviour (upstream
/// `ItemAttachedIo.getFilterNbt`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FilterNbt {
    /// A stack is listed only if its item and components match (the default).
    #[default]
    Respect,
    /// Any stack of a listed item is listed.
    Ignore,
}

impl FilterNbt {
    /// The word a command or a readout names this mode by.
    pub const fn name(self) -> &'static str {
        match self {
            FilterNbt::Respect => "respect",
            FilterNbt::Ignore => "ignore",
        }
    }

    /// The mode a command names, if it names one.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "respect" => Some(FilterNbt::Respect),
            "ignore" => Some(FilterNbt::Ignore),
            _ => None,
        }
    }

    /// The mode that actually applies: a saved [`FilterNbt::Ignore`] needs the
    /// advanced behaviour, else the default is answered (upstream's gated getter).
    pub const fn allowed(self, advanced: bool) -> Self {
        if advanced { self } else { FilterNbt::Respect }
    }
}

/// Whether a filter tells stacks apart by their damage value, upstream
/// `FilterDamageMode`: `RESPECT_DAMAGE` compares the damage component too,
/// `IGNORE_DAMAGE` matches on everything else. Like the NBT mode beside it the
/// port gates the saved mode on the advanced behaviour: upstream's
/// `getFilterDamage` is not gated, but at 0.9.6 the mode is never consulted at
/// all (a dead setting), and the port enforces its meaning under one gate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FilterDamage {
    /// A stack is listed only if its damage matches too (the default).
    #[default]
    Respect,
    /// The damage value is ignored.
    Ignore,
}

impl FilterDamage {
    /// The word a command or a readout names this mode by.
    pub const fn name(self) -> &'static str {
        match self {
            FilterDamage::Respect => "respect",
            FilterDamage::Ignore => "ignore",
        }
    }

    /// The mode a command names, if it names one.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "respect" => Some(FilterDamage::Respect),
            "ignore" => Some(FilterDamage::Ignore),
            _ => None,
        }
    }

    /// The mode that actually applies: a saved [`FilterDamage::Ignore`] needs the
    /// advanced behaviour, else the default is answered.
    pub const fn allowed(self, advanced: bool) -> Self {
        if advanced {
            self
        } else {
            FilterDamage::Respect
        }
    }
}

/// Whether a filter matches the listed stacks only or every item of the mods they
/// belong to, upstream `FilterModMode`: `IGNORE_MOD` compares the listed stacks,
/// `INCLUDE_ALL_OF_MOD` supersedes them by the listed items' mod ids (their
/// namespaces), as `ItemCachedFilter.isItemListed` does. A saved
/// `INCLUDE_ALL_OF_MOD` answers only while an upgrade allows the advanced
/// behaviour in this port (upstream's `getFilterMod` is not gated, but the port
/// gates every matching mode beside the NBT one).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FilterMod {
    /// Only the listed stacks match (the default).
    #[default]
    Ignore,
    /// Every item of the mods the listed items belong to matches.
    IncludeAll,
}

impl FilterMod {
    /// The word a command or a readout names this mode by.
    pub const fn name(self) -> &'static str {
        match self {
            FilterMod::Ignore => "ignore",
            FilterMod::IncludeAll => "include_all",
        }
    }

    /// The mode a command names, if it names one.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "ignore" => Some(FilterMod::Ignore),
            "include_all" => Some(FilterMod::IncludeAll),
            _ => None,
        }
    }

    /// The mode that actually applies: a saved [`FilterMod::IncludeAll`] needs
    /// the advanced behaviour, else the default is answered.
    pub const fn allowed(self, advanced: bool) -> Self {
        if advanced { self } else { FilterMod::Ignore }
    }
}

/// Whether a filter treats the listed stacks as representatives of their whole
/// item, upstream `FilterSimilarMode`: `IGNORE_SIMILAR` compares the listed
/// stacks, `INCLUDE_SIMILAR` matches every stack of a listed item whatever its
/// components or damage. A saved `INCLUDE_SIMILAR` answers only while an
/// upgrade allows the advanced behaviour in this port (upstream's
/// `getFilterSimilar` is not gated, but the port gates every matching mode
/// beside the NBT one; at 0.9.6 the mode is never consulted at all).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FilterSimilar {
    /// Only the listed stacks match (the default).
    #[default]
    Ignore,
    /// Every stack of a listed item matches, whatever its components or damage.
    Include,
}

impl FilterSimilar {
    /// The word a command or a readout names this mode by.
    pub const fn name(self) -> &'static str {
        match self {
            FilterSimilar::Ignore => "ignore",
            FilterSimilar::Include => "include",
        }
    }

    /// The mode a command names, if it names one.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "ignore" => Some(FilterSimilar::Ignore),
            "include" => Some(FilterSimilar::Include),
            _ => None,
        }
    }

    /// The mode that actually applies: a saved [`FilterSimilar::Include`] needs
    /// the advanced behaviour, else the default is answered.
    pub const fn allowed(self, advanced: bool) -> Self {
        if advanced {
            self
        } else {
            FilterSimilar::Ignore
        }
    }
}

/// The mod id of an item id: its namespace, the part before the colon
/// (`minecraft` for an id without one), upstream's `getCreatorModId`.
pub fn mod_id(id: &str) -> &str {
    id.split_once(':').map_or(id, |(namespace, _)| namespace)
}

/// The matching modes one filter comparison runs under: how much of a stack's
/// identity is compared beside its item id (upstream's `ItemCachedFilter`
/// constructor arguments).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FilterModes {
    /// Whether the component patch must match.
    pub nbt: FilterNbt,
    /// Whether the damage component must match.
    pub damage: FilterDamage,
    /// Whether every item of the listed items' mods matches.
    pub mods: FilterMod,
    /// Whether every stack of the listed items matches, whatever its components.
    pub similar: FilterSimilar,
}

impl FilterModes {
    /// The modes that actually apply: each saved mode gated by the advanced
    /// behaviour (upstream's gated getters).
    pub const fn allowed(self, advanced: bool) -> Self {
        FilterModes {
            nbt: self.nbt.allowed(advanced),
            damage: self.damage.allowed(advanced),
            mods: self.mods.allowed(advanced),
            similar: self.similar.allowed(advanced),
        }
    }
}

/// One listed filter entry: an item id, the identity of the stack's component
/// patch (none when the stack keeps the item's defaults) and its damage value
/// (none at full durability). The patch identity is opaque here: the game half
/// supplies a stack's saved form without its damage component, so two patches
/// are the same entry exactly when their strings are equal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilterEntry {
    id: String,
    nbt: Option<String>,
    damage: Option<i32>,
}

impl FilterEntry {
    /// The entry one slot stack is.
    pub fn new(id: &str, nbt: Option<&str>, damage: Option<i32>) -> Self {
        Self {
            id: id.to_owned(),
            nbt: nbt.map(str::to_owned),
            damage,
        }
    }

    /// The item id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The component identity, when the stack carries components.
    pub fn nbt(&self) -> Option<&str> {
        self.nbt.as_deref()
    }

    /// The damage value, when the stack is damaged.
    pub fn damage(&self) -> Option<i32> {
        self.damage
    }

    /// Whether `id` with `nbt` and `damage` is this entry under `modes`: the item
    /// id always, the patch unless the NBT mode ignores it, the damage unless the
    /// damage mode ignores it - and nothing else once the similar mode includes
    /// the whole item.
    pub fn matches(
        &self,
        id: &str,
        nbt: Option<&str>,
        damage: Option<i32>,
        modes: FilterModes,
    ) -> bool {
        if self.id != id {
            return false;
        }
        if modes.similar == FilterSimilar::Include {
            return true;
        }
        (modes.nbt == FilterNbt::Ignore || self.nbt.as_deref() == nbt)
            && (modes.damage == FilterDamage::Ignore || self.damage == damage)
    }
}

/// One side's filter: up to [`MAX_FILTER`] listed entries and a mode
/// (upstream's `ItemCachedFilter` over an attachment's saved filter list).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    items: Vec<FilterEntry>,
    mode: FilterMode,
}

impl Filter {
    /// An empty blacklist, upstream's default: it passes everything.
    pub fn new() -> Self {
        Self::default()
    }

    /// The filter a saved compound describes: the mode by name (an unknown one
    /// is the default) and at most [`MAX_FILTER`] non-empty item ids.
    pub fn from_saved(mode: Option<&str>, items: impl IntoIterator<Item = String>) -> Self {
        let mut filter = Filter {
            items: Vec::new(),
            mode: mode.and_then(FilterMode::named).unwrap_or_default(),
        };
        for item in items {
            filter.add(&item);
        }
        filter
    }

    /// A whitelist of one item.
    pub fn with_item(item: &str) -> Self {
        Filter {
            items: vec![FilterEntry::new(item, None, None)],
            mode: FilterMode::Whitelist,
        }
    }

    /// A blacklist of one item.
    pub fn blacklisting(item: &str) -> Self {
        Filter {
            items: vec![FilterEntry::new(item, None, None)],
            mode: FilterMode::Blacklist,
        }
    }

    /// The mode it passes by.
    pub fn mode(&self) -> FilterMode {
        self.mode
    }

    /// Changes the mode, keeping the list.
    pub fn set_mode(&mut self, mode: FilterMode) {
        self.mode = mode;
    }

    /// The listed entries, in listing order.
    pub fn items(&self) -> &[FilterEntry] {
        &self.items
    }

    /// Lists one more plain item (no components): false when the list is full
    /// (up to [`MAX_FILTER`], upstream's list maximum) or already has it.
    pub fn add(&mut self, item: &str) -> bool {
        self.add_variant(item, None, None)
    }

    /// Lists one more stack identity: false when the list is full, the id is
    /// empty, or the same id with the same components and damage is already
    /// listed.
    pub fn add_variant(&mut self, id: &str, nbt: Option<&str>, damage: Option<i32>) -> bool {
        if id.is_empty()
            || self.items.len() >= MAX_FILTER as usize
            || self.items.iter().any(|known| {
                known.id == id && known.nbt.as_deref() == nbt && known.damage == damage
            })
        {
            return false;
        }
        self.items.push(FilterEntry::new(id, nbt, damage));
        true
    }

    /// Empties the list, keeping the mode.
    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// Whether `item` passes by its id alone: upstream
    /// `ItemCachedFilter.matchesItem`, `isListed == (inversion == WHITELIST)`.
    pub fn accepts(&self, item: &str) -> bool {
        let listed = self.items.iter().any(|known| known.id == item);
        listed == (self.mode == FilterMode::Whitelist)
    }

    /// Whether `id` with `nbt` and `damage` passes under `modes`: like
    /// [`Filter::accepts`], but the listed entries are compared whole, by id or by
    /// damage as the modes say (upstream's `ItemCachedFilter` with its matching
    /// modes), or by the mods the listed items belong to when the mod mode
    /// includes them.
    pub fn accepts_variant(
        &self,
        id: &str,
        nbt: Option<&str>,
        damage: Option<i32>,
        modes: FilterModes,
    ) -> bool {
        let listed = if modes.mods == FilterMod::IncludeAll {
            let namespace = mod_id(id);
            self.items
                .iter()
                .any(|known| mod_id(&known.id) == namespace)
        } else {
            self.items
                .iter()
                .any(|known| known.matches(id, nbt, damage, modes))
        };
        listed == (self.mode == FilterMode::Whitelist)
    }

    /// The readout `info` prints: the listed ids, or `none`, a blacklist's
    /// mode marked and a component-bearing entry marked `[nbt]` (a damaged one
    /// carries its damage in the same bracket).
    pub fn readout(&self) -> String {
        if self.items.is_empty() {
            return "none".to_string();
        }
        let names: Vec<String> = self
            .items
            .iter()
            .map(|entry| {
                let mut name = short_id(&entry.id).to_string();
                match (entry.nbt.is_some(), entry.damage) {
                    (true, Some(damage)) => name.push_str(&format!("[nbt,damage={damage}]")),
                    (true, None) => name.push_str("[nbt]"),
                    (false, Some(damage)) => name.push_str(&format!("[damage={damage}]")),
                    (false, None) => {}
                }
                name
            })
            .collect();
        let list = names.join(",");
        match self.mode {
            FilterMode::Whitelist => list,
            FilterMode::Blacklist => format!("{list} (blacklist)"),
        }
    }
}

/// Every side's filter, one per side (an unattached side keeps the default,
/// which passes everything).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    sides: [Filter; FACE_COUNT],
}

impl Filters {
    /// No side filtered.
    pub fn new() -> Self {
        Self::default()
    }

    /// The filter on `face` (the default one when the side has none).
    pub fn get(&self, face: Face) -> &Filter {
        self.sides.get(face).unwrap_or(&self.sides[0])
    }

    /// Sets `face`'s filter.
    pub fn set(&mut self, face: Face, filter: Filter) {
        if face < FACE_COUNT {
            self.sides[face] = filter;
        }
    }

    /// Whether `item` passes the filter on `face`.
    pub fn accepts(&self, face: Face, item: &str) -> bool {
        self.get(face).accepts(item)
    }

    /// Whether `id` with `nbt` and `damage` passes the filter on `face` under
    /// `modes`.
    pub fn accepts_variant(
        &self,
        face: Face,
        id: &str,
        nbt: Option<&str>,
        damage: Option<i32>,
        modes: FilterModes,
    ) -> bool {
        self.get(face).accepts_variant(id, nbt, damage, modes)
    }

    /// The filters a screen's slots and the sides' saved modes describe: each
    /// side lists what its first `sizes[side]` slots hold (a duplicate, an entry
    /// past the side's size or a slot past the rows is ignored, as
    /// [`Filter::add_variant`] refuses them) and passes by its mode. Each entry
    /// is a slot's item id, its component identity and its damage value.
    pub fn from_slots(
        entries: impl IntoIterator<Item = (usize, String, Option<String>, Option<i32>)>,
        modes: [FilterMode; FACE_COUNT],
        sizes: [usize; FACE_COUNT],
    ) -> Self {
        let mut filters = Filters::new();
        for (face, mode) in modes.into_iter().enumerate() {
            filters.sides[face].set_mode(mode);
        }
        for (slot, id, nbt, damage) in entries {
            let Some((face, index)) = slot_side(slot) else {
                continue;
            };
            if index >= sizes.get(face).copied().unwrap_or(0) {
                continue;
            }
            filters.sides[face].add_variant(&id, nbt.as_deref(), damage);
        }
        filters
    }
}

/// A pipe's operation phase, from its position: it spreads a level's pipes
/// over the 40-tick cadence instead of moving them all on the same tick
/// (upstream ticks each attachment on its own counter).
pub fn phase_of(pos: Pos) -> u64 {
    (i64::from(pos[0]) + i64::from(pos[1]) + i64::from(pos[2]))
        .rem_euclid(OPERATION_TICK_DELAY as i64) as u64
}

/// Whether this tick is the pipe's extraction tick.
pub fn is_operation_tick(game_time: u64, phase: u64) -> bool {
    is_operation_tick_with(game_time, phase, OPERATION_TICK_DELAY)
}

/// Whether this tick is the extraction tick of a side whose upgrades set its own
/// delay: upstream ticks each attachment on its own `lastOperationTick`, so a
/// repeater's halved delay belongs to that side alone. A zero delay never runs.
pub fn is_operation_tick_with(game_time: u64, phase: u64, delay: u64) -> bool {
    delay > 0 && game_time.wrapping_add(phase).is_multiple_of(delay)
}

/// Every pipe reachable from `start` through pipe-to-pipe links, with its graph
/// distance, as one bounded breadth-first walk. The walk keeps the nearest pipes
/// ([`MAX_NETWORK_PIPES`] of them) and reports whether it finished, so one
/// operation can never walk an unbounded network on the server thread. `linked(pos,
/// face)` answers whether the pipe at `pos` continues into the pipe beside that face.
pub struct Reach {
    found: Vec<(Pos, u32)>,
    complete: bool,
}

impl Reach {
    /// A walk's result from its parts (the tests build one directly).
    pub fn from_parts(found: Vec<(Pos, u32)>) -> Self {
        Self {
            found,
            complete: true,
        }
    }

    /// The pipes the walk visited, with their distance from the start.
    pub fn found(&self) -> &[(Pos, u32)] {
        &self.found
    }

    /// Whether the walk visited the whole network (false when it hit the budget).
    pub fn complete(&self) -> bool {
        self.complete
    }

    /// The distance from the start to `pos`, or `None` for a pipe this walk did not reach.
    pub fn distance(&self, pos: Pos) -> Option<u32> {
        self.found
            .iter()
            .find(|(seen, _)| *seen == pos)
            .map(|(_, distance)| *distance)
    }
}

/// Walk the network from `start`: breadth first over pipe-to-pipe links, at most
/// [`MAX_NETWORK_PIPES`] pipes, with a set for membership (the old walk asked a
/// `Vec` twice per link, which made it quadratic). `start` is always in the
/// result, as before.
pub fn reachable(pipes: &[Pos], start: Pos, linked: impl Fn(Pos, Face) -> bool) -> Reach {
    let known: BTreeSet<Pos> = pipes.iter().copied().collect();
    let mut found: Vec<(Pos, u32)> = vec![(start, 0)];
    let mut seen: BTreeSet<Pos> = BTreeSet::new();
    seen.insert(start);
    let mut next = 0;
    let mut complete = true;
    while next < found.len() {
        let (pos, distance) = found[next];
        next += 1;
        for face in 0..FACE_COUNT {
            let beside = step(pos, face);
            if !known.contains(&beside) || !linked(pos, face) || seen.contains(&beside) {
                continue;
            }
            if found.len() >= MAX_NETWORK_PIPES {
                complete = false;
                break;
            }
            seen.insert(beside);
            found.push((beside, distance + 1));
        }
        if !complete {
            break;
        }
    }
    Reach { found, complete }
}

/// One inventory a pipe reaches: the pipe and the face that reaches it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Endpoint {
    pub pipe: Pos,
    pub face: Face,
}

/// The order an extraction operation tries the network's destinations in: the
/// endpoints nearest the extracting pipe first, then face order (upstream's
/// `RoutingMode.CLOSEST`, its default). The extractor's own side is left out,
/// so it never sends items back into the inventory it took them from, and an
/// endpoint with no pipe in `reachable` is not in this network at all.
pub fn destination_order(
    reachable: &Reach,
    endpoints: &[Endpoint],
    source: Endpoint,
) -> Vec<usize> {
    let mut order: Vec<(u32, Face, usize)> = endpoints
        .iter()
        .enumerate()
        .filter(|(_, endpoint)| **endpoint != source)
        .filter_map(|(index, endpoint)| {
            let distance = reachable.distance(endpoint.pipe)?;
            Some((distance, endpoint.face, index))
        })
        .collect();
    order.sort_unstable();
    order.into_iter().map(|(_, _, index)| index).collect()
}

/// `order` with the demoted endpoints moved behind every other one, keeping
/// each group's order: upstream's path distances charge +1000 for a side that
/// carries an inhibitor, so such a path is taken only after every plain one.
pub fn demote(
    order: Vec<usize>,
    endpoints: &[Endpoint],
    demoted: impl Fn(Pos, Face) -> bool,
) -> Vec<usize> {
    let mut plain: Vec<usize> = Vec::new();
    let mut inhibited: Vec<usize> = Vec::new();
    for index in order {
        let endpoint = endpoints[index];
        if demoted(endpoint.pipe, endpoint.face) {
            inhibited.push(index);
        } else {
            plain.push(index);
        }
    }
    plain.extend(inhibited);
    plain
}

/// The order an attractor's operation tries the network's sources in: the same
/// nearest-first walk an extractor uses, minus every endpoint that carries an
/// attractor of its own (upstream's `tickAttractor`: "don't allow attractors to
/// pull from other attractors"), so two attractors never pump the same chest in
/// opposite directions.
pub fn attractor_sources(
    reachable: &Reach,
    endpoints: &[Endpoint],
    source: Endpoint,
    is_attractor_site: impl Fn(Pos, Face) -> bool,
) -> Vec<usize> {
    destination_order(reachable, endpoints, source)
        .into_iter()
        .filter(|&index| {
            let endpoint = endpoints[index];
            !is_attractor_site(endpoint.pipe, endpoint.face)
        })
        .collect()
}

/// The debug tool's readout of one pipe's network: a `Debug: <title> at x,y,z`
/// header for the clicked pipe, then one `node x,y,z` line per pipe of the
/// network and one `endpoint x,y,z face` line per inventory endpoint. A pipe
/// alone in its network names no node - there is nothing beside it to name -
/// which is upstream's "No node found." seen from the only node there is; an
/// endpoint beside it is still listed.
pub fn debug_readout(
    title: &str,
    origin: Pos,
    pipes: &[Pos],
    endpoints: &[Endpoint],
) -> Vec<String> {
    let mut lines = vec![format!(
        "Debug: {title} at {},{},{}",
        origin[0], origin[1], origin[2]
    )];
    if pipes.len() <= 1 {
        lines.push("no node".to_string());
    } else {
        for pos in pipes {
            lines.push(format!("node {},{},{}", pos[0], pos[1], pos[2]));
        }
    }
    for endpoint in endpoints {
        lines.push(format!(
            "endpoint {},{},{} {}",
            endpoint.pipe[0], endpoint.pipe[1], endpoint.pipe[2], FACE_NAMES[endpoint.face]
        ));
    }
    lines
}

/// How an operation orders the destinations it tries: upstream's `RoutingMode`, a
/// saved setting of each IO attachment. `CLOSEST` keeps the nearest-first order,
/// `FURTHEST` reverses it, `RANDOM` shuffles it, and `ROUND_ROBIN` rotates it by a
/// saved cursor so successive operations take turns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RoutingMode {
    /// Nearest first (upstream's default).
    #[default]
    Closest,
    /// Farthest first.
    Furthest,
    /// A shuffled order.
    Random,
    /// The nearest-first order rotated by the side's saved cursor.
    RoundRobin,
}

impl RoutingMode {
    /// Every mode, in upstream's enum order.
    pub const ALL: [RoutingMode; 4] = [
        RoutingMode::Closest,
        RoutingMode::Furthest,
        RoutingMode::Random,
        RoutingMode::RoundRobin,
    ];

    /// The word a command, a saved string or a readout names this mode by.
    pub const fn name(self) -> &'static str {
        match self {
            RoutingMode::Closest => "closest",
            RoutingMode::Furthest => "furthest",
            RoutingMode::Random => "random",
            RoutingMode::RoundRobin => "round_robin",
        }
    }

    /// The mode a command or a saved string names, if it names one.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name() == name)
    }

    /// The mode actually used: upstream `ItemAttachedIo.getRoutingMode` answers
    /// CLOSEST unless the advanced behaviour is allowed.
    pub const fn allowed(self, advanced: bool) -> Self {
        if advanced { self } else { RoutingMode::Closest }
    }
}

/// One side's saved oversending setting: upstream `OversendingMode`, the
/// screen's over-sending cycle button. It is honoured only while the side's
/// upgrades allow the advanced behaviour (upstream `ItemAttachedIo.getOversendingMode`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Oversending {
    /// Only what the destinations take leaves the source (upstream's default).
    #[default]
    Prevent,
    /// A whole operation's batch leaves the source; what no destination takes
    /// waits in the side's stuffed buffer.
    Allow,
}

impl Oversending {
    /// Both settings, in upstream's enum order.
    pub const ALL: [Oversending; 2] = [Oversending::Prevent, Oversending::Allow];

    /// The word a command, a saved string or a readout names this setting by.
    pub const fn name(self) -> &'static str {
        match self {
            Oversending::Prevent => "prevent",
            Oversending::Allow => "allow",
        }
    }

    /// The setting a command or a saved string names, if it names one.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name() == name)
    }

    /// The setting actually used: upstream's getter answers PREVENT unless the
    /// advanced behaviour is allowed.
    pub const fn allowed(self, advanced: bool) -> Self {
        if advanced { self } else { Oversending::Prevent }
    }
}

/// The order one operation tries `order` in under `mode`, as upstream's
/// `ItemHost.rearrangePaths`: the nearest-first list unchanged, reversed, shuffled,
/// or rotated by `cursor` (the side's saved round-robin index). A list of one path
/// is left alone by every mode, as upstream returns it early.
pub fn route_order(order: Vec<usize>, mode: RoutingMode, cursor: u32, seed: u64) -> Vec<usize> {
    if order.len() <= 1 {
        return order;
    }
    match mode {
        RoutingMode::Closest => order,
        RoutingMode::Furthest => order.into_iter().rev().collect(),
        RoutingMode::Random => shuffled(order, seed),
        RoutingMode::RoundRobin => {
            let start = (cursor as usize) % order.len();
            let mut order = order;
            order.rotate_left(start);
            order
        }
    }
}

/// The round-robin cursor after an operation that walked `tried` paths: only the
/// round-robin mode advances it (upstream `incrementRoundRobin` checks the mode),
/// so the other modes leave the saved index alone.
pub fn advance_cursor(mode: RoutingMode, cursor: u32, tried: usize) -> u32 {
    match mode {
        RoutingMode::RoundRobin => cursor.wrapping_add(u32::try_from(tried).unwrap_or(u32::MAX)),
        _ => cursor,
    }
}

/// A random-mode seed for one operation: the game time mixed with the pipe's
/// position and the side, so every operation draws a different shuffle while a
/// replayed one is reproducible (upstream shuffles with an unseeded random).
pub fn route_seed(game_time: u64, pos: Pos, face: Face) -> u64 {
    let place = (pos[0] as u32 as u64) << 40 | (pos[1] as u32 as u64) << 20 | pos[2] as u32 as u64;
    let tick = game_time.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    tick.rotate_left(face as u32 * 7 % 64) ^ place
}

/// Fisher-Yates over `order` with a deterministic xorshift stream, so a seeded
/// operation shuffles reproducibly. The stream never starts at zero (a zero
/// xorshift state would stay zero and never shuffle).
fn shuffled(mut order: Vec<usize>, seed: u64) -> Vec<usize> {
    let mut state = seed;
    if state == 0 {
        state = 0x9E37_79B9_7F4A_7C15;
    }
    for index in (1..order.len()).rev() {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let draw = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
        let pick = (draw % (index as u64 + 1)) as usize;
        order.swap(index, pick);
    }
    order
}

/// Run one operation's budget down the destination `order`: each destination
/// takes what it can, and the rest goes to the next. Returns how much moved,
/// never more than `budget`.
pub fn spend_budget(
    budget: u32,
    order: &[usize],
    mut insert: impl FnMut(usize, u32) -> u32,
) -> u32 {
    let mut spent = 0;
    for &index in order {
        let remaining = budget - spent;
        if remaining == 0 {
            break;
        }
        spent += insert(index, remaining).min(remaining);
    }
    spent
}

/// One side's saved max-items setting: upstream `AttachedIo.maxItemsExtracted`,
/// the screen's "max items extracted" ("Maximum Amount Extracted per Operation").
/// Upstream caps it at `UpgradeContainer.getMaxItemsExtractedMaximum()`, which is
/// the side's `getItemsPerOperation()` ([`ITEMS_PER_OPERATION`] with no upgrades);
/// an unset setting is that maximum, which is also upstream's default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MaxItems(u32);

impl MaxItems {
    /// No saved setting: the side's own maximum (upstream's default).
    pub const DEFAULT: MaxItems = MaxItems(0);

    /// The setting a saved int describes: absent (`0`) or negative is the
    /// default, a positive value is kept and clamped to the ceiling at use.
    pub fn from_saved(saved: i32) -> Self {
        match u32::try_from(saved) {
            Ok(count) if count > 0 => MaxItems(count),
            _ => Self::DEFAULT,
        }
    }

    /// The setting a command names, if the saved int can hold it.
    pub fn named(count: u32) -> Option<Self> {
        (count > 0 && count <= i32::MAX as u32).then_some(MaxItems(count))
    }

    /// Whether nothing was saved, so the setting is the side's ceiling.
    pub const fn is_default(self) -> bool {
        self.0 == 0
    }

    /// The value as saved: `0` for the default.
    pub const fn count(self) -> u32 {
        self.0
    }

    /// How many items one operation may move under a side's `ceiling` (its items
    /// per operation): the saved setting, or the ceiling when unset, never more.
    pub const fn budget(self, ceiling: u32) -> u32 {
        if self.0 == 0 || self.0 > ceiling {
            ceiling
        } else {
            self.0
        }
    }

    /// The readout `info` prints: the effective budget.
    pub fn readout(self, ceiling: u32) -> String {
        self.budget(ceiling).to_string()
    }
}

/// One upgrade type's effects, upstream `UpgradeType`: what one item of an
/// upgrade adds. A side's stacks multiply them by their count before the rate
/// formulas apply. The default is upstream's `createDummy()`: no effect and no
/// slot, so an item with no data is never accepted as an upgrade.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UpgradeType {
    /// The most one stack of it holds (`slotLimit`).
    pub slot_limit: u32,
    /// Whether it unlocks the advanced behaviour (`enableAdvancedBehavior`).
    pub advanced: bool,
    /// Filter slots it adds (`addFilterSlots`).
    pub filter_slots: u32,
    /// Items per operation it adds (`addItemCount`).
    pub item_count: u32,
    /// Item travel speed it adds (`addItemSpeed`).
    pub item_speed: u32,
    /// Transfer frequency it adds, dividing the operation delay
    /// (`addItemTransferFrequency`).
    pub item_frequency: u32,
    /// Fluid transfer it adds (`addFluidTransfer`).
    pub fluid_add: u32,
    /// Fluid transfer multiplier it adds (`multiplyFluidTransfer`).
    pub fluid_multiply: u32,
}

/// The upgrade stacks one side holds, in slot order: an item id and its count,
/// at most [`UPGRADE_SLOTS`] distinct items with one stack each (upstream
/// `UpgradeContainer`'s list).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Upgrades {
    slots: Vec<(String, u32)>,
}

impl Upgrades {
    /// No upgrades, as a fresh attachment.
    pub fn new() -> Self {
        Self::default()
    }

    /// The slots a saved pair of lists describes: ids paired with their counts,
    /// in saved order. A repeat merges into its first slot, an empty id or a
    /// non-positive count is dropped, and only [`UPGRADE_SLOTS`] survive.
    pub fn from_saved(
        ids: impl IntoIterator<Item = String>,
        counts: impl IntoIterator<Item = i32>,
    ) -> Self {
        let mut upgrades = Upgrades::new();
        for (id, count) in ids.into_iter().zip(counts) {
            let Ok(count) = u32::try_from(count) else {
                continue;
            };
            if id.is_empty() || count == 0 {
                continue;
            }
            if let Some((_, known)) = upgrades.slots.iter_mut().find(|(saved, _)| *saved == id) {
                *known = known.saturating_add(count);
            } else if upgrades.slots.len() < UPGRADE_SLOTS {
                upgrades.slots.push((id, count));
            }
        }
        upgrades
    }

    /// The stacks, in slot order.
    pub fn entries(&self) -> &[(String, u32)] {
        &self.slots
    }

    /// Whether it holds nothing.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Puts `amount` of `item` in: a stack already there grows up to its
    /// `slot_limit`, else a free slot takes it (upstream `mayPlaceUpgrade`: one
    /// stack per item, and only an item whose type has a slot limit). Answers
    /// how many were accepted.
    pub fn insert(&mut self, item: &str, amount: u32, slot_limit: u32) -> u32 {
        if item.is_empty() || amount == 0 || slot_limit == 0 {
            return 0;
        }
        if let Some((_, held)) = self.slots.iter_mut().find(|(id, _)| id == item) {
            let took = amount.min(slot_limit.saturating_sub(*held));
            *held += took;
            return took;
        }
        if self.slots.len() >= UPGRADE_SLOTS {
            return 0;
        }
        let took = amount.min(slot_limit);
        self.slots.push((item.to_owned(), took));
        took
    }

    /// Empties every slot.
    pub fn clear(&mut self) {
        self.slots.clear();
    }

    /// The summed effects of the stacks: each count multiplies its type's values.
    pub fn totals(&self, type_of: impl Fn(&str) -> UpgradeType) -> UpgradeTotals {
        let mut totals = UpgradeTotals::default();
        for (id, count) in &self.slots {
            let kind = type_of(id);
            totals.filter_slots = totals
                .filter_slots
                .saturating_add(count.saturating_mul(kind.filter_slots));
            totals.item_count = totals
                .item_count
                .saturating_add(count.saturating_mul(kind.item_count));
            totals.item_speed = totals
                .item_speed
                .saturating_add(count.saturating_mul(kind.item_speed));
            totals.item_frequency = totals
                .item_frequency
                .saturating_add(count.saturating_mul(kind.item_frequency));
            totals.fluid_add = totals
                .fluid_add
                .saturating_add(count.saturating_mul(kind.fluid_add));
            totals.fluid_multiply = totals
                .fluid_multiply
                .saturating_add(count.saturating_mul(kind.fluid_multiply));
            totals.advanced |= kind.advanced;
        }
        totals
    }

    /// The readout `info` prints: each stack's id and count, comma separated, or `none`.
    pub fn readout(&self) -> String {
        if self.slots.is_empty() {
            return "none".to_string();
        }
        self.slots
            .iter()
            .map(|(id, count)| format!("{id} x{count}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// One side's summed upgrade effects, upstream `UpgradeContainer`'s reduced
/// values, and the rates they set (each formula is upstream's, with its clamps).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UpgradeTotals {
    filter_slots: u32,
    item_count: u32,
    item_speed: u32,
    item_frequency: u32,
    fluid_add: u32,
    fluid_multiply: u32,
    advanced: bool,
}

impl UpgradeTotals {
    /// The most items one operation takes: `4 + addItemCount`, at least one.
    pub fn items_per_operation(self) -> u32 {
        ITEMS_PER_OPERATION.saturating_add(self.item_count).max(1)
    }

    /// The ticks between two operations: `40 / (1 + frequency)`, 1 to 200.
    pub fn operation_tick_delay(self) -> u64 {
        (OPERATION_TICK_DELAY / (1 + u64::from(self.item_frequency))).clamp(1, 200)
    }

    /// The item travel speed factor: `1 + addItemSpeed`, 0.25 to 20. The port
    /// moves a batch in one call, so nothing reads it yet.
    pub fn item_speedup_factor(self) -> f64 {
        (1.0 + f64::from(self.item_speed)).clamp(0.25, 20.0)
    }

    /// The most fluid one side transfers per tick: `(1+add) x (1+multiply)` x
    /// [`FLUID_PER_TICK`], clamped as upstream clamps the multiplier.
    pub fn fluid_per_tick(self) -> u32 {
        let add = 1u32.saturating_add(self.fluid_add);
        let multiply = 1u32.saturating_add(self.fluid_multiply);
        add.saturating_mul(multiply)
            .clamp(1, 1_000_000)
            .saturating_mul(FLUID_PER_TICK)
    }

    /// How many filter slots a side has: `3 + addFilterSlots`, at most [`MAX_FILTER`].
    pub fn filter_size(self) -> usize {
        (FILTER_SLOTS as u32)
            .saturating_add(self.filter_slots)
            .min(MAX_FILTER) as usize
    }

    /// Whether the advanced behaviour is allowed (upstream gates the NBT filter,
    /// the routing modes and oversending on it).
    pub fn advanced_behavior(self) -> bool {
        self.advanced
    }

    /// The routing mode a side actually uses: its saved one, gated by the
    /// advanced behaviour (upstream `getRoutingMode`).
    pub fn routing(self, saved: RoutingMode) -> RoutingMode {
        saved.allowed(self.advanced_behavior())
    }

    /// The oversending setting a side actually uses: its saved one, gated by
    /// the advanced behaviour (upstream `getOversendingMode`).
    pub fn oversending(self, saved: Oversending) -> Oversending {
        saved.allowed(self.advanced_behavior())
    }

    /// The filter NBT mode a side actually uses: its saved one, gated by the
    /// advanced behaviour (upstream `getFilterNbt`).
    pub fn filter_nbt(self, saved: FilterNbt) -> FilterNbt {
        saved.allowed(self.advanced_behavior())
    }

    /// The filter damage mode a side actually uses: its saved one, gated by the
    /// advanced behaviour beside the NBT mode.
    pub fn filter_damage(self, saved: FilterDamage) -> FilterDamage {
        saved.allowed(self.advanced_behavior())
    }

    /// The filter mod mode a side actually uses: its saved one, gated by the
    /// advanced behaviour beside the NBT and damage modes.
    pub fn filter_mod(self, saved: FilterMod) -> FilterMod {
        saved.allowed(self.advanced_behavior())
    }

    /// The filter similar mode a side actually uses: its saved one, gated by the
    /// advanced behaviour beside the other matching modes.
    pub fn filter_similar(self, saved: FilterSimilar) -> FilterSimilar {
        saved.allowed(self.advanced_behavior())
    }
}

/// The data file an upgrade item's type is read from, as a resource id:
/// upstream's `attachment_upgrades` folder keeps one file per item, named after
/// it (`minecraft:repeater` is `repeater.json`, `ae2:speed_card` is
/// `ae2/speed_card.json`). None for a malformed id.
pub fn upgrade_resource_path(item: &str) -> Option<String> {
    let (namespace, path) = item.split_once(':')?;
    if namespace.is_empty() || path.is_empty() {
        return None;
    }
    if namespace == "minecraft" {
        Some(format!("moderndynamics:attachment_upgrades/{path}.json"))
    } else {
        Some(format!(
            "moderndynamics:attachment_upgrades/{namespace}/{path}.json"
        ))
    }
}

/// One side's saved max-in-inventory setting: upstream `AttachedIo.maxItemsInInventory`,
/// the screen's "Maximum Total Number of Items in Inventory" with its "Infinite" option
/// (a saved `0`). It caps the total items the inventory a side faces may hold, across all
/// its slots, so an insertion stops at the cap instead of filling the inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaxInInventory(u32);

impl MaxInInventory {
    /// No cap: upstream's default and its "Infinite" option, saved as `0`.
    pub const INFINITE: MaxInInventory = MaxInInventory(0);

    /// The setting a saved int describes: absent, zero or negative is infinite
    /// (upstream drops the key at 0); a positive value is the cap.
    pub fn from_saved(saved: i32) -> Self {
        match u32::try_from(saved) {
            Ok(count) if count > 0 => MaxInInventory(count),
            _ => Self::INFINITE,
        }
    }

    /// The setting a command names (`maxinv <pos> <side> 3`), if it is in range: `0` is
    /// the "Infinite" option, and the saved int bounds the rest.
    pub fn named(count: u32) -> Option<Self> {
        (count <= i32::MAX as u32).then_some(MaxInInventory(count))
    }

    /// Whether it caps nothing.
    pub const fn is_infinite(self) -> bool {
        self.0 == 0
    }

    /// The value as saved: `0` is infinite, a positive value the cap.
    pub const fn count(self) -> u32 {
        self.0
    }

    /// How many more items an inventory holding `total` may take: everything when the
    /// setting is infinite, otherwise what is left under the cap.
    pub const fn allowance(self, total: u32) -> u32 {
        if self.is_infinite() {
            u32::MAX
        } else {
            self.0.saturating_sub(total)
        }
    }

    /// The readout `info` prints: the number, or the screen's own word for no cap.
    pub fn readout(self) -> String {
        if self.is_infinite() {
            "infinite".to_string()
        } else {
            self.0.to_string()
        }
    }
}

impl Default for MaxInInventory {
    fn default() -> Self {
        Self::INFINITE
    }
}

/// One side's stuffed items: what its operation pulled out of an inventory but
/// could not insert anywhere yet, kept for a later operation to retry. Upstream
/// `ItemAttachedIo.stuffedItems` is the same map from item to count, saved in the
/// attachment's config tag and emptied into the destination before the attachment
/// starts anything new.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stuffed {
    entries: Vec<(String, u32)>,
}

impl Stuffed {
    /// Nothing waiting, as a fresh pipe.
    pub fn new() -> Self {
        Self::default()
    }

    /// The buffer a saved compound describes: ids paired with their counts, in
    /// saved order. An empty id, a count that is not positive and a repeat
    /// (which adds to its first entry, as upstream's map merge does) are
    /// resolved here, so a damaged save never waits on nothing.
    pub fn from_saved(
        ids: impl IntoIterator<Item = String>,
        counts: impl IntoIterator<Item = i32>,
    ) -> Self {
        let mut stuffed = Stuffed::new();
        for (id, count) in ids.into_iter().zip(counts) {
            match u32::try_from(count) {
                Ok(amount) if !id.is_empty() && amount > 0 => stuffed.merge(&id, amount),
                _ => {}
            }
        }
        stuffed
    }

    /// The waiting entries, oldest first (upstream's `LinkedHashMap` order: a
    /// retry empties the first-stuffed item first).
    pub fn entries(&self) -> &[(String, u32)] {
        &self.entries
    }

    /// Whether nothing is waiting.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// How many items wait in all.
    pub fn total(&self) -> u32 {
        self.entries.iter().map(|(_, amount)| *amount).sum()
    }

    /// Waits `amount` more of `item`: a listed item adds to its count
    /// (upstream's `merge`), a new one joins at the end. Nothing waits of an
    /// empty id or for zero items.
    pub fn merge(&mut self, item: &str, amount: u32) {
        if item.is_empty() || amount == 0 {
            return;
        }
        if let Some((_, known)) = self.entries.iter_mut().find(|(id, _)| id == item) {
            *known = known.saturating_add(amount);
        } else {
            self.entries.push((item.to_owned(), amount));
        }
    }

    /// Takes up to `amount` of `item` back out: how much was there. An entry
    /// that reaches zero leaves, as upstream removes it from its map.
    pub fn take(&mut self, item: &str, amount: u32) -> u32 {
        let Some(index) = self.entries.iter().position(|(id, _)| id == item) else {
            return 0;
        };
        let (_, known) = &mut self.entries[index];
        let took = amount.min(*known);
        *known -= took;
        if *known == 0 {
            self.entries.remove(index);
        }
        took
    }

    /// The readout `info` prints: the count and short id of each entry, comma
    /// separated (`4 stone,1 dirt`), or `none`.
    pub fn readout(&self) -> String {
        if self.entries.is_empty() {
            return "none".to_string();
        }
        let parts: Vec<String> = self
            .entries
            .iter()
            .map(|(id, amount)| format!("{amount} {}", short_id(id)))
            .collect();
        parts.join(",")
    }
}

/// One pipe's saved fluid: one variant at a time, up to [`FLUID_CAPACITY`]
/// (upstream `FluidHost`'s `variant` + `amount`; this port keeps a share on every
/// pipe instead of one combined network storage).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tank {
    fluid: Option<String>,
    amount: u32,
}

impl Tank {
    /// An empty tank, as a freshly placed pipe.
    pub const fn new() -> Self {
        Tank {
            fluid: None,
            amount: 0,
        }
    }

    /// The tank a saved compound describes: the capacity clamps the amount, and
    /// a tank with no fluid or no amount is empty.
    pub fn from_saved(fluid: Option<String>, amount: u32) -> Self {
        match fluid {
            Some(fluid) if !fluid.is_empty() && amount > 0 => Tank {
                fluid: Some(fluid),
                amount: amount.min(FLUID_CAPACITY),
            },
            _ => Tank::new(),
        }
    }

    /// The fluid it holds, if any.
    pub fn fluid(&self) -> Option<&str> {
        self.fluid.as_deref()
    }

    /// How much of it.
    pub const fn amount(&self) -> u32 {
        self.amount
    }

    /// Whether it holds nothing.
    pub const fn is_empty(&self) -> bool {
        self.amount == 0
    }

    /// How much more it can take.
    pub const fn free(&self) -> u32 {
        FLUID_CAPACITY - self.amount
    }

    /// Whether `fluid` may go in: an empty tank takes any fluid, a filled one only
    /// its own (upstream's one variant per network).
    pub fn accepts(&self, fluid: &str) -> bool {
        !fluid.is_empty() && (self.fluid.is_none() || self.fluid() == Some(fluid))
    }

    /// Puts up to `amount` of `fluid` in: how much went in. Another fluid is
    /// refused whole.
    pub fn insert(&mut self, fluid: &str, amount: u32) -> u32 {
        if !self.accepts(fluid) {
            return 0;
        }
        let took = amount.min(self.free());
        if took > 0 {
            self.fluid = Some(fluid.to_owned());
            self.amount += took;
        }
        took
    }

    /// Takes up to `amount` out: how much came out. The fluid is forgotten with
    /// the last drop.
    pub fn extract(&mut self, amount: u32) -> u32 {
        let took = amount.min(self.amount);
        self.amount -= took;
        if self.amount == 0 {
            self.fluid = None;
        }
        took
    }
}

/// The allowance after a tick that banked [`FLUID_PER_TICK`], up to the buffer:
/// upstream `TransferLimits` keeps a side's unused transfer allowance for later
/// ticks, so a cauldron level (333 mB or more, in whole levels) is takeable
/// although one tick allows 20.
pub fn grant_credit(credit: u32) -> u32 {
    grant_credit_with(credit, FLUID_PER_TICK)
}

/// The allowance after a side whose upgrades set its own fluid rate banked one
/// tick of it, up to the buffer: upstream `TransferLimits` per attachment.
pub fn grant_credit_with(credit: u32, per_tick: u32) -> u32 {
    credit.saturating_add(per_tick).min(FLUID_CREDIT_MAX)
}

/// How much one step may move: what the banked allowance, the source and the
/// tank's room allow.
pub fn affordable(credit: u32, available: u32, room: u32) -> u32 {
    credit.min(available).min(room)
}

/// The order the network's tanks are filled in: sides carrying an attractor first
/// (upstream distributes into attractors before the other endpoints), nearest
/// first then face order inside each group.
pub fn fluid_distribution_order(
    reachable: &Reach,
    endpoints: &[Endpoint],
    is_attractor_site: impl Fn(Pos, Face) -> bool,
) -> Vec<usize> {
    let mut order: Vec<(bool, u32, Face, usize)> = endpoints
        .iter()
        .enumerate()
        .filter_map(|(index, endpoint)| {
            let distance = reachable.distance(endpoint.pipe)?;
            Some((
                !is_attractor_site(endpoint.pipe, endpoint.face),
                distance,
                endpoint.face,
                index,
            ))
        })
        .collect();
    order.sort_unstable();
    order.into_iter().map(|(_, _, _, index)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_follow_vanillas_direction_order() {
        assert_eq!(FACE_NAMES, ["down", "up", "north", "south", "west", "east"]);
        for (index, name) in FACE_NAMES.iter().enumerate() {
            assert_eq!(face_named(name), Some(index), "{name}");
        }
        assert_eq!(face_named("sideways"), None);
        assert_eq!(face_normal(NORTH), [0, 0, -1]);
        assert_eq!(face_normal(EAST), [1, 0, 0]);
        assert_eq!(face_normal(SOUTH), [0, 0, 1]);
        assert_eq!(step([4, 5, 6], UP), [4, 6, 6]);
        assert_eq!(step([4, 5, 6], WEST), [3, 5, 6]);
        // The opposite of a side is its pair, as `Direction.getOpposite()` gives it.
        for face in 0..FACE_COUNT {
            assert_eq!(opposite(opposite(face)), face);
            assert_eq!(face_normal(opposite(face)), face_normal(face).map(|v| -v));
        }
        assert_eq!(opposite(EAST), WEST);
        assert_eq!(opposite(NORTH), SOUTH);
    }

    #[test]
    fn the_rate_is_four_items_every_forty_ticks() {
        assert_eq!(ITEMS_PER_OPERATION, 4, "upstream `getItemsPerOperation`");
        assert_eq!(OPERATION_TICK_DELAY, 40, "upstream 40 / (1 + upgrades)");
    }

    #[test]
    fn an_operation_runs_every_forty_ticks_offset_by_the_pipe_position() {
        // The pipe at (1, 100, 0) has phase 101 % 40 == 21.
        let phase = phase_of([1, 100, 0]);
        assert_eq!(phase, 21);
        assert!(is_operation_tick(19, phase));
        assert!(!is_operation_tick(20, phase));
        assert!(is_operation_tick(59, phase));
        assert!(!is_operation_tick(60, phase));
    }

    #[test]
    fn a_face_connects_to_a_pipe_or_an_inventory_only() {
        let neighbours = [
            Neighbour::Inventory,
            Neighbour::Pipe,
            Neighbour::Nothing,
            Neighbour::Inventory,
            Neighbour::Nothing,
            Neighbour::Nothing,
        ];
        let bits = connection_bits(neighbours);
        assert!(is_connected(bits, DOWN));
        assert!(is_connected(bits, UP));
        assert!(!is_connected(bits, NORTH));
        assert!(is_connected(bits, SOUTH));
        assert!(!is_connected(bits, WEST));
        assert!(!is_connected(bits, EAST));
        assert_eq!(connection_bits([Neighbour::Nothing; FACE_COUNT]), 0);
    }

    #[test]
    fn a_side_carries_at_most_one_attachment_and_names_its_kind() {
        let none = Attachments::new();
        assert!(none.is_empty());
        assert_eq!(none.kind(EAST), None);
        assert_eq!(none.extractor_mask(), 0);
        assert_eq!(none.attractor_mask(), 0);
        // Placing a kind names it; placing the other kind on the same side replaces it,
        // because upstream's node host keeps one attachment per side.
        let extractor = none.with(EAST, Some(AttachmentKind::Extractor));
        assert_eq!(extractor.kind(EAST), Some(AttachmentKind::Extractor));
        assert!(extractor.has(EAST));
        let attractor = extractor.with(EAST, Some(AttachmentKind::Attractor));
        assert_eq!(attractor.kind(EAST), Some(AttachmentKind::Attractor));
        assert_eq!(attractor.extractor_mask(), 0);
        assert_eq!(attractor.attractor_mask(), 1 << EAST);
        // A side is cleared on its own; the other sides keep their kind.
        let both = attractor.with(WEST, Some(AttachmentKind::Extractor));
        let cleared = both.with(EAST, None);
        assert_eq!(cleared.kind(EAST), None);
        assert_eq!(cleared.kind(WEST), Some(AttachmentKind::Extractor));
        assert!(!cleared.is_empty());
        // The other two kinds fill the remaining sides; a side is one kind.
        let filter = both.with(NORTH, Some(AttachmentKind::Filter));
        let inhibitor = filter.with(SOUTH, Some(AttachmentKind::Inhibitor));
        assert_eq!(inhibitor.kind(NORTH), Some(AttachmentKind::Filter));
        assert_eq!(inhibitor.kind(SOUTH), Some(AttachmentKind::Inhibitor));
        assert_eq!(inhibitor.filter_mask(), 1 << NORTH);
        assert_eq!(inhibitor.inhibitor_mask(), 1 << SOUTH);
        // All four masks survive the save/restore round trip, and a damaged
        // save behaves as a fresh pipe: one kind per side, six sides.
        assert_eq!(
            Attachments::from_saved(
                inhibitor.extractor_mask(),
                inhibitor.attractor_mask(),
                inhibitor.filter_mask(),
                inhibitor.inhibitor_mask(),
            ),
            inhibitor
        );
        assert_eq!(Attachments::from_saved(-1, -1, -1, -1), Attachments::new());
        let contested = Attachments::from_saved(1 << EAST, 1 << EAST, 1 << EAST, 1 << EAST);
        assert_eq!(contested.kind(EAST), Some(AttachmentKind::Extractor));
        assert_eq!(contested.attractor_mask(), 0, "one kind per side");
        assert_eq!(
            Attachments::from_saved(0, 0, 1 << EAST, 1 << EAST).kind(EAST),
            Some(AttachmentKind::Filter),
            "the older kind wins a damaged side"
        );
        // The command and the placement read kinds by name.
        assert_eq!(
            AttachmentKind::named("attractor"),
            Some(AttachmentKind::Attractor)
        );
        assert_eq!(
            AttachmentKind::named("extractor"),
            Some(AttachmentKind::Extractor)
        );
        assert_eq!(
            AttachmentKind::named("filter"),
            Some(AttachmentKind::Filter)
        );
        assert_eq!(
            AttachmentKind::named("inhibitor"),
            Some(AttachmentKind::Inhibitor)
        );
        assert_eq!(AttachmentKind::named("wrench"), None);
        for kind in [
            AttachmentKind::Extractor,
            AttachmentKind::Attractor,
            AttachmentKind::Filter,
            AttachmentKind::Inhibitor,
        ] {
            assert_eq!(AttachmentKind::named(kind.name()), Some(kind));
            // The screen's title is the display name, and the command names the
            // same kind in lower case.
            assert_eq!(
                AttachmentKind::named(&kind.title().to_lowercase()),
                Some(kind),
                "{}",
                kind.title()
            );
        }
        assert_eq!(AttachmentKind::Extractor.title(), "Extractor");
        assert_eq!(AttachmentKind::Inhibitor.title(), "Inhibitor");
    }

    #[test]
    fn an_extractor_side_is_never_a_network_endpoint() {
        // Upstream's `allowsItemConnection` is false for one attachment only: a servo,
        // whose source inventory must not also be a destination. An attractor's side,
        // by contrast, is where other attachments push their items.
        let bare = Attachments::new();
        assert!(bare.accepts_endpoints(NORTH));
        let attractor = bare.with(NORTH, Some(AttachmentKind::Attractor));
        assert!(
            attractor.accepts_endpoints(NORTH),
            "an attractor side is a valid destination"
        );
        let extractor = bare.with(NORTH, Some(AttachmentKind::Extractor));
        assert!(!extractor.accepts_endpoints(NORTH));
        // A filter and an inhibitor gate or demote a side; they do not take it
        // out of the network.
        let filter = bare.with(NORTH, Some(AttachmentKind::Filter));
        assert!(filter.accepts_endpoints(NORTH));
        let inhibitor = bare.with(NORTH, Some(AttachmentKind::Inhibitor));
        assert!(inhibitor.accepts_endpoints(NORTH));
    }

    #[test]
    fn a_filter_and_an_inhibitor_do_not_sever_a_pipe_connection() {
        let bare = Attachments::new();
        assert!(!bare.blocks_pipe_connection(NORTH));
        let moving = [AttachmentKind::Extractor, AttachmentKind::Attractor];
        for kind in moving {
            let attachments = bare.with(NORTH, Some(kind));
            assert!(attachments.blocks_pipe_connection(NORTH), "{}", kind.name());
        }
        for kind in [AttachmentKind::Filter, AttachmentKind::Inhibitor] {
            let attachments = bare.with(NORTH, Some(kind));
            assert!(
                !attachments.blocks_pipe_connection(NORTH),
                "{} must not cut the network",
                kind.name()
            );
        }
    }

    #[test]
    fn a_blacklisted_side_never_connects() {
        // Upstream: `inventoryConnections = ALL - (pipeConnections | connectionBlacklist)`
        // and `NodeHost.canConnectTo` refuses a blacklisted side of either pipe.
        let neighbours = [
            Neighbour::Inventory,
            Neighbour::Pipe,
            Neighbour::Nothing,
            Neighbour::Inventory,
            Neighbour::Nothing,
            Neighbour::Nothing,
        ];
        let mut blacklist = Blacklist::new();
        assert!(blacklist.is_empty());
        assert_eq!(blacklist.mask_neighbours(neighbours), neighbours);
        blacklist.block(UP);
        blacklist.block(SOUTH);
        let masked = blacklist.mask_neighbours(neighbours);
        assert_eq!(masked[UP], Neighbour::Nothing, "a blocked pipe side");
        assert_eq!(masked[SOUTH], Neighbour::Nothing, "a blocked chest side");
        assert_eq!(
            masked[DOWN],
            Neighbour::Inventory,
            "other sides keep theirs"
        );
        let bits = connection_bits(masked);
        assert!(!is_connected(bits, UP));
        assert!(!is_connected(bits, SOUTH));
        assert!(is_connected(bits, DOWN));
        blacklist.clear(UP);
        assert!(!blacklist.blocked(UP));
        assert!(blacklist.blocked(SOUTH));
    }

    #[test]
    fn a_saved_blacklist_keeps_only_the_six_sides() {
        assert_eq!(Blacklist::from_saved(-1), Blacklist::new());
        assert_eq!(Blacklist::from_saved(0b11_1111).mask(), 0b11_1111);
        assert_eq!(
            Blacklist::from_saved(0b1111_1111).mask(),
            0b11_1111,
            "bits past the six sides are dropped"
        );
        let mut blacklist = Blacklist::new();
        blacklist.toggle(EAST);
        assert!(blacklist.blocked(EAST));
        blacklist.toggle(EAST);
        assert!(!blacklist.blocked(EAST), "the second click re-enables it");
    }

    #[test]
    fn the_wrench_takes_an_attachment_first_then_toggles_the_side() {
        let attachments = Attachments::new()
            .with(NORTH, Some(AttachmentKind::Extractor))
            .with(SOUTH, Some(AttachmentKind::Filter));
        let mut blacklist = Blacklist::new();
        assert_eq!(
            wrench_action(&attachments, blacklist, NORTH),
            WrenchAction::Remove(AttachmentKind::Extractor)
        );
        assert_eq!(
            wrench_action(&attachments, blacklist, SOUTH),
            WrenchAction::Remove(AttachmentKind::Filter)
        );
        assert_eq!(
            wrench_action(&attachments, blacklist, EAST),
            WrenchAction::Block
        );
        blacklist.block(EAST);
        assert_eq!(
            wrench_action(&attachments, blacklist, EAST),
            WrenchAction::Unblock
        );
    }

    #[test]
    fn an_attractor_pulls_nearest_first_and_never_from_another_attractor() {
        let reachable = Reach::from_parts(vec![([0, 0, 0], 0), ([1, 0, 0], 1), ([2, 0, 0], 2)]);
        let endpoints = [
            Endpoint {
                pipe: [2, 0, 0],
                face: UP,
            },
            Endpoint {
                pipe: [1, 0, 0],
                face: NORTH,
            },
            Endpoint {
                pipe: [0, 0, 0],
                face: WEST,
            },
            // The attractor's own side, the inventory it fills.
            Endpoint {
                pipe: [0, 0, 0],
                face: EAST,
            },
        ];
        let source = endpoints[3];
        // Nothing else carries an attractor: nearest first, its own side left out.
        assert_eq!(
            attractor_sources(&reachable, &endpoints, source, |_, _| false),
            vec![2, 1, 0]
        );
        // The nearest endpoint carries an attractor too: it is not a source, the
        // next-nearest is (upstream's "don't allow attractors to pull from other attractors").
        let is_attractor = |pipe: Pos, face: Face| pipe == [1, 0, 0] && face == NORTH;
        assert_eq!(
            attractor_sources(&reachable, &endpoints, source, is_attractor),
            vec![2, 0]
        );
        // A network of attractors only has no source at all.
        assert!(
            attractor_sources(&reachable, &endpoints, source, |_, _| true).is_empty(),
            "an attractor never pulls from another attractor"
        );
    }

    #[test]
    fn a_walk_stops_at_the_network_budget() {
        // A line of 5,000 pipes is far past the cap. The walk visits at most
        // MAX_NETWORK_PIPES of them, says so, and never looks at more than six
        // links per pipe it visited (the old walk was quadratic on top of that).
        let pipes: Vec<Pos> = (0..5_000).map(|x| [x, 0, 0]).collect();
        let looked = std::cell::Cell::new(0usize);
        let linked = |pos: Pos, face: Face| {
            looked.set(looked.get() + 1);
            face == EAST && pos[0] < 4_999
        };
        let reach = reachable(&pipes, [0, 0, 0], linked);
        assert_eq!(MAX_NETWORK_PIPES, 256, "one walk's pipe budget");
        assert_eq!(reach.found().len(), MAX_NETWORK_PIPES);
        assert!(
            !reach.complete(),
            "a walk that hit the cap says it did not finish"
        );
        assert!(
            looked.get() <= MAX_NETWORK_PIPES * FACE_COUNT,
            "the walk looked at {} links for {} pipes",
            looked.get(),
            MAX_NETWORK_PIPES
        );
        assert_eq!(
            reach.distance([255, 0, 0]),
            Some(255),
            "the nearest pipes are kept"
        );
        assert_eq!(
            reach.distance([4_999, 0, 0]),
            None,
            "the far end is past the budget"
        );
    }

    #[test]
    fn a_walk_that_fits_is_complete_and_finds_every_pipe() {
        let pipes = [[0, 0, 0], [1, 0, 0], [2, 0, 0]];
        let reach = reachable(&pipes, [0, 0, 0], |pos, face| {
            matches!(
                (pos, face),
                ([0, 0, 0], EAST) | ([1, 0, 0], WEST) | ([1, 0, 0], EAST) | ([2, 0, 0], WEST)
            )
        });
        assert!(reach.complete());
        assert_eq!(reach.found().len(), 3);
        assert_eq!(reach.distance([2, 0, 0]), Some(2));
    }

    /// The debug tool's readout names every pipe of the network and every
    /// inventory endpoint, one line each, under a header for the clicked pipe.
    #[test]
    fn a_debug_readout_names_every_node_and_endpoint() {
        let lines = debug_readout(
            "Item Pipe",
            [1, 100, 0],
            &[[1, 100, 0], [1, 100, 1]],
            &[
                Endpoint {
                    pipe: [1, 100, 1],
                    face: EAST,
                },
                Endpoint {
                    pipe: [1, 100, 0],
                    face: WEST,
                },
            ],
        );
        assert_eq!(
            lines,
            [
                "Debug: Item Pipe at 1,100,0",
                "node 1,100,0",
                "node 1,100,1",
                "endpoint 1,100,1 east",
                "endpoint 1,100,0 west"
            ]
        );
    }

    /// A pipe alone in its network names no node (there is nothing beside it to
    /// name); an inventory endpoint beside it is still listed.
    #[test]
    fn a_lone_pipe_names_no_node() {
        assert_eq!(
            debug_readout("Item Pipe", [0, 100, 0], &[[0, 100, 0]], &[]),
            ["Debug: Item Pipe at 0,100,0", "no node"]
        );
        assert_eq!(
            debug_readout(
                "Item Pipe",
                [0, 100, 0],
                &[[0, 100, 0]],
                &[Endpoint {
                    pipe: [0, 100, 0],
                    face: NORTH,
                }]
            ),
            [
                "Debug: Item Pipe at 0,100,0",
                "no node",
                "endpoint 0,100,0 north"
            ]
        );
    }

    #[test]
    fn the_administrative_sides_need_an_operator() {
        assert_eq!(ADMIN_LEVEL, 2, "the level /setblock needs");
        assert!(!may_administer(0));
        assert!(!may_administer(1));
        assert!(may_administer(2));
        assert!(may_administer(3));
        assert!(may_administer(4));
    }

    #[test]
    fn reachable_follows_pipe_links_and_reports_their_distance() {
        let pipes = [[0, 0, 0], [1, 0, 0], [2, 0, 0], [9, 9, 9]];
        let linked = |pos: Pos, face: Face| {
            matches!(
                (pos, face),
                ([0, 0, 0], EAST) | ([1, 0, 0], WEST) | ([1, 0, 0], EAST) | ([2, 0, 0], WEST)
            )
        };
        let reach = reachable(&pipes, [0, 0, 0], linked);
        let mut found = reach.found().to_vec();
        found.sort_unstable();
        assert_eq!(found, vec![([0, 0, 0], 0), ([1, 0, 0], 1), ([2, 0, 0], 2)]);
        assert!(reach.complete());
    }

    #[test]
    fn destinations_are_nearest_first_then_face_order() {
        let reachable = Reach::from_parts(vec![([0, 0, 0], 0), ([1, 0, 0], 1), ([2, 0, 0], 2)]);
        let endpoints = [
            Endpoint {
                pipe: [2, 0, 0],
                face: UP,
            },
            Endpoint {
                pipe: [1, 0, 0],
                face: NORTH,
            },
            Endpoint {
                pipe: [1, 0, 0],
                face: DOWN,
            },
            Endpoint {
                pipe: [0, 0, 0],
                face: EAST,
            },
        ];
        let source = endpoints[3];
        assert_eq!(
            destination_order(&reachable, &endpoints, source),
            vec![2, 1, 0]
        );
    }

    #[test]
    fn the_extractors_own_side_is_never_a_destination() {
        let reachable = Reach::from_parts(vec![([0, 0, 0], 0)]);
        let endpoints = [
            Endpoint {
                pipe: [0, 0, 0],
                face: WEST,
            },
            Endpoint {
                pipe: [0, 0, 0],
                face: EAST,
            },
        ];
        assert_eq!(
            destination_order(&reachable, &endpoints, endpoints[0]),
            vec![1]
        );
        // A pipe whose network is not in `reachable` has no destination.
        assert!(
            destination_order(&Reach::from_parts(Vec::new()), &endpoints, endpoints[0]).is_empty()
        );
    }

    #[test]
    fn the_budget_is_four_items_per_operation_and_spills_to_the_next_destination() {
        let mut calls: Vec<(usize, u32)> = Vec::new();
        let spent = spend_budget(ITEMS_PER_OPERATION, &[0, 1], |index, remaining| {
            calls.push((index, remaining));
            // The first destination takes two, the second takes one.
            remaining.min(if index == 0 { 2 } else { 1 })
        });
        assert_eq!(spent, 3);
        assert_eq!(calls, vec![(0, 4), (1, 2)]);
    }

    #[test]
    fn a_sides_max_items_setting_budgets_its_operation() {
        // Upstream `AttachedIo.maxItemsExtracted` is the screen's "max items
        // extracted" setting, capped by `UpgradeContainer.getMaxItemsExtractedMaximum()`
        // = the side's `getItemsPerOperation()` (4 with no upgrades). An unset (or
        // damaged) setting is that maximum, which is also the default.
        assert_eq!(ITEMS_PER_OPERATION, 4, "upstream `getItemsPerOperation`");
        assert_eq!(MaxItems::default(), MaxItems::DEFAULT);
        assert!(MaxItems::default().is_default());
        assert_eq!(MaxItems::from_saved(0), MaxItems::DEFAULT);
        assert_eq!(MaxItems::from_saved(-2), MaxItems::DEFAULT);
        assert_eq!(MaxItems::from_saved(2).budget(ITEMS_PER_OPERATION), 2);
        assert_eq!(
            MaxItems::from_saved(9).budget(ITEMS_PER_OPERATION),
            ITEMS_PER_OPERATION,
            "no upgrades: 4 is the cap"
        );
        assert_eq!(
            MaxItems::from_saved(9).budget(9),
            9,
            "a count upgrade raises the cap"
        );
        assert_eq!(MaxItems::from_saved(2).budget(9), 2);
        assert_eq!(MaxItems::named(2), Some(MaxItems::from_saved(2)));
        assert_eq!(MaxItems::named(0), None);
        assert_eq!(MaxItems::named(9), Some(MaxItems::from_saved(9)));
        // The readout is the effective budget.
        assert_eq!(MaxItems::DEFAULT.readout(9), "9");
        assert_eq!(MaxItems::from_saved(2).readout(9), "2");
        // The budget is the side's setting, not the constant: with max 2 one
        // operation spends 2 across its destinations.
        let mut calls = Vec::new();
        let spent = spend_budget(
            MaxItems::from_saved(2).budget(ITEMS_PER_OPERATION),
            &[0, 1],
            |index, remaining| {
                calls.push((index, remaining));
                remaining.min(1)
            },
        );
        assert_eq!(spent, 2);
        assert_eq!(calls, vec![(0, 2), (1, 1)]);
    }

    #[test]
    fn a_sides_max_in_inventory_setting_caps_its_insertion() {
        // Upstream `AttachedIo.maxItemsInInventory` is the screen's "Maximum Total
        // Number of Items in Inventory" with an "Infinite" option: an unset (or 0)
        // setting caps nothing, a positive one caps the destination inventory's total.
        assert_eq!(MaxInInventory::default(), MaxInInventory::INFINITE);
        assert!(MaxInInventory::default().is_infinite());
        assert_eq!(MaxInInventory::from_saved(0), MaxInInventory::INFINITE);
        assert_eq!(MaxInInventory::from_saved(-5), MaxInInventory::INFINITE);
        assert_eq!(MaxInInventory::from_saved(3).count(), 3);
        // The allowance is what is left under the cap, and never negative.
        assert_eq!(MaxInInventory::from_saved(3).allowance(0), 3);
        assert_eq!(MaxInInventory::from_saved(3).allowance(2), 1);
        assert_eq!(MaxInInventory::from_saved(3).allowance(3), 0);
        assert_eq!(
            MaxInInventory::from_saved(3).allowance(10),
            0,
            "an inventory past the cap takes nothing"
        );
        assert_eq!(MaxInInventory::INFINITE.allowance(1_000), u32::MAX);
        // The command range: 0 is the infinite option, the rest fits the saved int.
        assert_eq!(MaxInInventory::named(0), Some(MaxInInventory::INFINITE));
        assert_eq!(
            MaxInInventory::named(3),
            Some(MaxInInventory::from_saved(3))
        );
        assert_eq!(MaxInInventory::named(u32::MAX), None);
        // The readout names both forms.
        assert_eq!(MaxInInventory::INFINITE.readout(), "infinite");
        assert_eq!(MaxInInventory::from_saved(3).readout(), "3");
    }

    #[test]
    fn a_full_network_takes_nothing_and_keeps_the_budget_zero() {
        let mut calls = 0;
        let spent = spend_budget(ITEMS_PER_OPERATION, &[0], |_, _| {
            calls += 1;
            0
        });
        assert_eq!(spent, 0);
        assert_eq!(calls, 1);
        assert_eq!(
            spend_budget(ITEMS_PER_OPERATION, &[], |_, _| unreachable!()),
            0
        );
    }

    #[test]
    fn the_fluid_rate_is_twenty_millibuckets_a_tick_banked_to_a_bucket() {
        assert_eq!(FLUID_PER_TICK, 20, "upstream BASE_IO = BUCKET_VOLUME / 50");
        assert_eq!(FLUID_CAPACITY, 1000, "upstream CAPACITY = BUCKET_VOLUME");
        // A cauldron gives only whole levels (water's first level is 333 mB), so the
        // banked allowance is what lets one be taken at all.
        let mut credit = 0;
        for _ in 0..16 {
            credit = grant_credit(credit);
        }
        assert_eq!(credit, 320);
        assert!(credit < 333, "16 ticks cannot take a water level");
        credit = grant_credit(credit);
        assert!(credit >= 333, "17 ticks can");
        // The bank stops at one bucket, however long a side sits idle.
        for _ in 0..100 {
            credit = grant_credit(credit);
        }
        assert_eq!(credit, FLUID_CREDIT_MAX);
    }

    #[test]
    fn a_pipe_tank_holds_one_fluid_up_to_a_bucket() {
        let mut tank = Tank::new();
        assert!(tank.is_empty());
        assert_eq!(tank.free(), FLUID_CAPACITY);
        assert_eq!(tank.insert("minecraft:water", 600), 600);
        assert_eq!(tank.fluid(), Some("minecraft:water"));
        assert_eq!(tank.amount(), 600);
        // One variant at a time: another fluid is refused whole ...
        assert_eq!(tank.insert("minecraft:lava", 100), 0);
        assert_eq!(tank.fluid(), Some("minecraft:water"));
        // ... and its own fluid fills it to capacity, no further.
        assert_eq!(tank.insert("minecraft:water", 600), 400);
        assert_eq!(tank.amount(), FLUID_CAPACITY);
        assert_eq!(tank.free(), 0);
        assert_eq!(tank.extract(500), 500);
        assert_eq!(tank.amount(), 500);
        assert_eq!(tank.extract(1000), 500);
        assert!(tank.is_empty());
        assert_eq!(tank.fluid(), None);
        // A damaged save is clamped to the capacity; an empty tank forgets its fluid.
        assert_eq!(
            Tank::from_saved(Some("minecraft:water".into()), 5000).amount(),
            FLUID_CAPACITY
        );
        assert!(Tank::from_saved(Some("minecraft:water".into()), 0).is_empty());
        assert!(Tank::from_saved(None, 500).is_empty());
    }

    #[test]
    fn a_transfer_is_what_the_credit_source_and_room_allow() {
        assert_eq!(affordable(0, 1000, 1000), 0);
        assert_eq!(affordable(340, 334, 1000), 334, "the source holds 334");
        assert_eq!(affordable(340, 1000, 7), 7, "the tank has room for 7");
        assert_eq!(affordable(340, 1000, 1000), 340, "the credit is 340");
    }

    #[test]
    fn an_energy_cable_tier_holds_its_upstream_capacity_and_rate() {
        // Upstream `MICableTier.getMax()` = base EU x 8, both one cable's buffer and the
        // most one side moves per tick (`getMaxConnectionTransfer`).
        assert_eq!(CableTier::Lv.capacity(), 256);
        assert_eq!(CableTier::Mv.capacity(), 1024);
        assert_eq!(CableTier::Hv.capacity(), 8192);
        assert_eq!(CableTier::Ev.capacity(), 65_536);
        assert_eq!(CableTier::Superconductor.capacity(), 1_024_000_000);
        for tier in CableTier::ALL {
            assert_eq!(tier.transfer(), tier.capacity(), "{}", tier.name());
        }
        assert_eq!(CableTier::named("lv"), Some(CableTier::Lv));
        assert_eq!(
            CableTier::named("superconductor"),
            Some(CableTier::Superconductor)
        );
        assert_eq!(CableTier::named("hv_cable"), None);
        assert_eq!(CableTier::Lv.name(), "lv");
    }

    #[test]
    fn a_saved_cable_energy_is_clamped_to_its_tier() {
        // Upstream `readNbt`: Math.max(0, Math.min(saved, getMaxEnergy())).
        assert_eq!(clamp_energy(-5, 256), 0);
        assert_eq!(clamp_energy(200, 256), 200);
        assert_eq!(clamp_energy(5000, 256), 256);
        assert_eq!(clamp_energy(i32::MAX, 1_024_000_000), 1_024_000_000);
        assert_eq!(room(256, 200), 56);
        assert_eq!(room(256, 256), 0);
        assert_eq!(room(256, 300), 0);
    }

    #[test]
    fn a_transfer_moves_no_more_than_the_rate_the_source_and_the_room() {
        assert_eq!(transferable(256, 1000, 1000), 256);
        assert_eq!(transferable(256, 100, 1000), 100);
        assert_eq!(transferable(256, 1000, 7), 7);
        assert_eq!(transferable(256, 0, 1000), 0);
        assert_eq!(transferable(256, 1000, 0), 0);
    }

    #[test]
    fn a_networks_energy_is_separated_lowest_capacity_first() {
        // Below the smallest capacity: an equal share each.
        assert_eq!(separate(200, &[256, 256]), vec![100, 100]);
        // Every share is kept when the total fits; beyond the capacities the excess is
        // dropped, as upstream's leftover in the combined storage would be.
        for stored in [0, 1, 137, 511, 512] {
            let shares = separate(stored, &[256, 256]);
            assert_eq!(shares.iter().sum::<u32>(), stored, "stored {stored}");
        }
        assert_eq!(separate(700, &[256, 256]), vec![256, 256]);
        // A full network takes exactly its capacities.
        assert_eq!(separate(256 * 3, &[256, 256, 256]), vec![256, 256, 256]);
        // One node's cap binds: the smallest nodes fill first, the rest flows on.
        assert_eq!(separate(700, &[256, 1024]), vec![256, 444]);
        assert_eq!(separate(400, &[1024, 256]), vec![200, 200]);
    }

    #[test]
    fn an_attractors_side_is_filled_before_other_endpoints() {
        let reachable = Reach::from_parts(vec![([0, 0, 0], 0), ([1, 0, 0], 1), ([2, 0, 0], 2)]);
        let endpoints = [
            Endpoint {
                pipe: [2, 0, 0],
                face: UP,
            },
            Endpoint {
                pipe: [1, 0, 0],
                face: NORTH,
            },
            Endpoint {
                pipe: [0, 0, 0],
                face: WEST,
            },
            Endpoint {
                pipe: [1, 0, 0],
                face: SOUTH,
            },
        ];
        // Plain endpoints: nearest first, then face order.
        assert_eq!(
            fluid_distribution_order(&reachable, &endpoints, |_, _| false),
            vec![2, 1, 3, 0]
        );
        // The far attractor is filled first (upstream distributes into attractors
        // before the other endpoints), the rest keep their order.
        let attractor = |pipe: Pos, face: Face| (pipe, face) == ([2, 0, 0], UP);
        assert_eq!(
            fluid_distribution_order(&reachable, &endpoints, attractor),
            vec![0, 2, 1, 3]
        );
    }

    #[test]
    fn a_filter_passes_what_its_list_and_mode_allow() {
        // Upstream `ItemCachedFilter.matchesItem`: isListed == (inversion == WHITELIST).
        let mut filter = Filter::new();
        assert_eq!(
            filter.mode(),
            FilterMode::Blacklist,
            "upstream's default inversion"
        );
        assert!(
            filter.accepts("minecraft:stone"),
            "an empty blacklist passes everything"
        );
        assert!(filter.add("minecraft:dirt"));
        assert!(!filter.accepts("minecraft:dirt"));
        assert!(filter.accepts("minecraft:stone"));
        assert!(
            !filter.add("minecraft:dirt"),
            "a listed item is not listed twice"
        );
        // Up to MAX_FILTER entries (upstream's Constants.Upgrades.MAX_FILTER);
        // the next is refused.
        for index in 0..(MAX_FILTER as usize - 1) {
            assert!(
                filter.add(&format!("minecraft:extra_{index}")),
                "entry {index} fits"
            );
        }
        assert!(!filter.add("minecraft:sand"), "the filter is full");
        assert_eq!(filter.items().len(), MAX_FILTER as usize);
        // A whitelist passes only what it lists, and an empty one nothing.
        filter.set_mode(FilterMode::Whitelist);
        assert!(filter.accepts("minecraft:dirt"));
        assert!(!filter.accepts("minecraft:sand"));
        filter.clear();
        assert!(
            !filter.accepts("minecraft:dirt"),
            "an empty whitelist refuses"
        );
        // The readout names the items, and a blacklist is marked.
        assert_eq!(filter.readout(), "none");
        assert_eq!(
            Filter::blacklisting("minecraft:stone").readout(),
            "stone (blacklist)"
        );
        assert_eq!(Filter::with_item("minecraft:stone").readout(), "stone");
        // A saved filter keeps its entries up to the list's maximum, and a known mode.
        let ids = ["a", "b", "c", "d"].map(str::to_owned);
        let saved = Filter::from_saved(Some("whitelist"), ids);
        assert_eq!(saved.mode(), FilterMode::Whitelist);
        assert_eq!(saved.items().len(), 4);
        let odd = Filter::from_saved(Some("sideways"), std::iter::empty());
        assert_eq!(odd.mode(), FilterMode::Blacklist);
        assert_eq!(FilterMode::named("whitelist"), Some(FilterMode::Whitelist));
        assert_eq!(FilterMode::named("both"), None);
    }

    #[test]
    fn the_filter_nbt_mode_is_gated_by_the_advanced_upgrade() {
        // Upstream `FilterNbtMode`: RESPECT_NBT is the default; `ItemAttachedIo.getFilterNbt`
        // answers a saved mode only while an upgrade allows the advanced behaviour.
        assert_eq!(FilterNbt::default(), FilterNbt::Respect);
        assert_eq!(FilterNbt::Respect.name(), "respect");
        assert_eq!(FilterNbt::Ignore.name(), "ignore");
        assert_eq!(FilterNbt::named("ignore"), Some(FilterNbt::Ignore));
        assert_eq!(FilterNbt::named("respect"), Some(FilterNbt::Respect));
        assert_eq!(FilterNbt::named("sideways"), None);
        assert_eq!(FilterNbt::Ignore.allowed(false), FilterNbt::Respect);
        assert_eq!(FilterNbt::Ignore.allowed(true), FilterNbt::Ignore);
        // The comparator upgrade is the one that enables the advanced behaviour.
        let comparator = UpgradeType {
            advanced: true,
            ..UpgradeType::default()
        };
        let saved = Upgrades::from_saved(["minecraft:comparator".to_string()], [1]);
        let advanced = saved.totals(|_| comparator);
        assert_eq!(advanced.filter_nbt(FilterNbt::Ignore), FilterNbt::Ignore);
        let saved = Upgrades::from_saved(["minecraft:repeater".to_string()], [1]);
        let plain = saved.totals(|_| UpgradeType::default());
        assert_eq!(plain.filter_nbt(FilterNbt::Ignore), FilterNbt::Respect);
    }

    #[test]
    fn a_filter_entry_matches_a_stack_by_its_components_only_in_respect_mode() {
        // Upstream `ItemCachedFilter.isItemListed`: with RESPECT_NBT the listed
        // ItemVariants are compared whole (item and tag), with IGNORE_NBT by item alone.
        let mut filter = Filter::new();
        filter.set_mode(FilterMode::Whitelist);
        let modes = FilterModes::default();
        assert!(filter.add_variant("minecraft:stone", Some("named"), None));
        assert!(filter.accepts_variant("minecraft:stone", Some("named"), None, modes));
        assert!(!filter.accepts_variant("minecraft:stone", None, None, modes));
        assert!(!filter.accepts_variant("minecraft:dirt", Some("named"), None, modes));
        let ignoring = FilterModes {
            nbt: FilterNbt::Ignore,
            ..FilterModes::default()
        };
        assert!(filter.accepts_variant("minecraft:stone", None, None, ignoring));
        // The same item with another patch is its own entry; an exact repeat is refused.
        assert!(filter.add_variant("minecraft:stone", None, None));
        assert!(!filter.add_variant("minecraft:stone", Some("named"), None));
        // A blacklist inverts every match.
        filter.set_mode(FilterMode::Blacklist);
        assert!(!filter.accepts_variant("minecraft:stone", Some("named"), None, modes));
        assert!(filter.accepts_variant("minecraft:dirt", None, None, modes));
    }

    #[test]
    fn the_filter_damage_mode_is_gated_by_the_advanced_upgrade() {
        // Upstream `FilterDamageMode`: RESPECT_DAMAGE is the default. Its getter is not
        // gated upstream, but the setting is dead there; the port enforces its meaning and
        // gates it on the advanced behaviour exactly like the NBT mode it sits beside.
        assert_eq!(FilterDamage::default(), FilterDamage::Respect);
        assert_eq!(FilterDamage::Respect.name(), "respect");
        assert_eq!(FilterDamage::Ignore.name(), "ignore");
        assert_eq!(FilterDamage::named("ignore"), Some(FilterDamage::Ignore));
        assert_eq!(FilterDamage::named("respect"), Some(FilterDamage::Respect));
        assert_eq!(FilterDamage::named("sideways"), None);
        assert_eq!(FilterDamage::Ignore.allowed(false), FilterDamage::Respect);
        assert_eq!(FilterDamage::Ignore.allowed(true), FilterDamage::Ignore);
        // The comparator upgrade is the one that enables the advanced behaviour.
        let comparator = UpgradeType {
            advanced: true,
            ..UpgradeType::default()
        };
        let saved = Upgrades::from_saved(["minecraft:comparator".to_string()], [1]);
        let advanced = saved.totals(|_| comparator);
        assert_eq!(
            advanced.filter_damage(FilterDamage::Ignore),
            FilterDamage::Ignore
        );
        let saved = Upgrades::from_saved(["minecraft:repeater".to_string()], [1]);
        let plain = saved.totals(|_| UpgradeType::default());
        assert_eq!(
            plain.filter_damage(FilterDamage::Ignore),
            FilterDamage::Respect
        );
    }

    #[test]
    fn a_filter_entry_matches_a_stack_by_its_damage_only_in_respect_mode() {
        // Upstream's `FilterDamageMode` intent (dead at 0.9.6): a damaged entry matches the
        // same item and damage by default, and another damage only when the mode ignores it.
        let mut filter = Filter::new();
        filter.set_mode(FilterMode::Whitelist);
        assert!(filter.add_variant("minecraft:diamond_pickaxe", None, Some(1)));
        let modes = FilterModes::default();
        assert!(filter.accepts_variant("minecraft:diamond_pickaxe", None, Some(1), modes));
        assert!(!filter.accepts_variant("minecraft:diamond_pickaxe", None, Some(2), modes));
        assert!(!filter.accepts_variant("minecraft:diamond_pickaxe", None, None, modes));
        let ignoring = FilterModes {
            damage: FilterDamage::Ignore,
            ..FilterModes::default()
        };
        assert!(filter.accepts_variant("minecraft:diamond_pickaxe", None, Some(2), ignoring));
        assert!(filter.accepts_variant("minecraft:diamond_pickaxe", None, None, ignoring));
        // The two modes are independent: ignoring NBT keeps the damage exact, ignoring
        // damage keeps the components exact.
        let mut named = Filter::new();
        named.set_mode(FilterMode::Whitelist);
        assert!(named.add_variant("minecraft:stone", Some("named"), Some(3)));
        assert!(!named.accepts_variant("minecraft:stone", Some("other"), Some(3), ignoring));
        let ignoring_nbt = FilterModes {
            nbt: FilterNbt::Ignore,
            ..FilterModes::default()
        };
        assert!(named.accepts_variant("minecraft:stone", Some("other"), Some(3), ignoring_nbt));
        assert!(!named.accepts_variant("minecraft:stone", Some("other"), Some(4), ignoring_nbt));
        // The same id with another damage is its own entry; an exact repeat is refused.
        assert!(filter.add_variant("minecraft:diamond_pickaxe", None, Some(2)));
        assert!(!filter.add_variant("minecraft:diamond_pickaxe", None, Some(1)));
        // A blacklist inverts every match.
        filter.set_mode(FilterMode::Blacklist);
        assert!(!filter.accepts_variant("minecraft:diamond_pickaxe", None, Some(1), modes));
        assert!(filter.accepts_variant("minecraft:stone", None, None, modes));
    }

    #[test]
    fn the_filter_mod_mode_is_gated_by_the_advanced_upgrade() {
        // Upstream `FilterModMode`: IGNORE_MOD is the default. Its getter is not gated
        // upstream, but the port gates it on the advanced behaviour like the NBT and
        // damage modes it sits beside.
        assert_eq!(FilterMod::default(), FilterMod::Ignore);
        assert_eq!(FilterMod::Ignore.name(), "ignore");
        assert_eq!(FilterMod::IncludeAll.name(), "include_all");
        assert_eq!(FilterMod::named("include_all"), Some(FilterMod::IncludeAll));
        assert_eq!(FilterMod::named("ignore"), Some(FilterMod::Ignore));
        assert_eq!(FilterMod::named("similar"), None);
        assert_eq!(FilterMod::IncludeAll.allowed(false), FilterMod::Ignore);
        assert_eq!(FilterMod::IncludeAll.allowed(true), FilterMod::IncludeAll);
        // The comparator upgrade is the one that enables the advanced behaviour.
        let comparator = UpgradeType {
            advanced: true,
            ..UpgradeType::default()
        };
        let saved = Upgrades::from_saved(["minecraft:comparator".to_string()], [1]);
        let advanced = saved.totals(|_| comparator);
        assert_eq!(
            advanced.filter_mod(FilterMod::IncludeAll),
            FilterMod::IncludeAll
        );
        let saved = Upgrades::from_saved(["minecraft:repeater".to_string()], [1]);
        let plain = saved.totals(|_| UpgradeType::default());
        assert_eq!(plain.filter_mod(FilterMod::IncludeAll), FilterMod::Ignore);
    }

    #[test]
    fn a_filter_entry_matches_a_stack_by_its_mod_only_in_include_mode() {
        // Upstream `ItemCachedFilter.isItemListed`: INCLUDE_ALL_OF_MOD supersedes the
        // item/NBT sets by the listed items' mod ids.
        assert_eq!(mod_id("minecraft:stone"), "minecraft");
        assert_eq!(mod_id("moderndynamics:item_pipe"), "moderndynamics");
        let mut filter = Filter::new();
        filter.set_mode(FilterMode::Whitelist);
        assert!(filter.add_variant("moderndynamics:item_pipe", Some("named"), Some(1)));
        let modes = FilterModes::default();
        assert!(!filter.accepts_variant("moderndynamics:extractor", None, None, modes));
        assert!(!filter.accepts_variant("minecraft:stone", None, None, modes));
        let all_of_mod = FilterModes {
            mods: FilterMod::IncludeAll,
            ..FilterModes::default()
        };
        // Every item of the listed mod passes, whatever its id, components or damage.
        assert!(filter.accepts_variant("moderndynamics:extractor", None, None, all_of_mod));
        let odd = FilterEntry::new("moderndynamics:extractor", Some("odd"), Some(3));
        assert!(filter.accepts_variant(odd.id(), odd.nbt(), odd.damage(), all_of_mod));
        // Another mod's item is still not listed.
        assert!(!filter.accepts_variant("minecraft:stone", None, None, all_of_mod));
        // An empty whitelist lists nothing, even with the mod mode on.
        let mut empty = Filter::new();
        empty.set_mode(FilterMode::Whitelist);
        assert!(!empty.accepts_variant("moderndynamics:extractor", None, None, all_of_mod));
        // A blacklist inverts the mod match.
        filter.set_mode(FilterMode::Blacklist);
        assert!(!filter.accepts_variant("moderndynamics:extractor", None, None, all_of_mod));
        assert!(filter.accepts_variant("minecraft:stone", None, None, all_of_mod));
    }

    #[test]
    fn the_filter_similar_mode_is_gated_by_the_advanced_upgrade() {
        // Upstream `FilterSimilarMode`: IGNORE_SIMILAR is the default. Its getter is
        // not gated upstream, but at 0.9.6 the mode is never consulted at all; the
        // port enforces its meaning and gates it on the advanced behaviour exactly
        // like the NBT, damage and mod modes it sits beside.
        assert_eq!(FilterSimilar::default(), FilterSimilar::Ignore);
        assert_eq!(FilterSimilar::Ignore.name(), "ignore");
        assert_eq!(FilterSimilar::Include.name(), "include");
        assert_eq!(
            FilterSimilar::named("include"),
            Some(FilterSimilar::Include)
        );
        assert_eq!(FilterSimilar::named("ignore"), Some(FilterSimilar::Ignore));
        assert_eq!(FilterSimilar::named("respect"), None);
        assert_eq!(FilterSimilar::Include.allowed(false), FilterSimilar::Ignore);
        assert_eq!(FilterSimilar::Include.allowed(true), FilterSimilar::Include);
        // The comparator upgrade is the one that enables the advanced behaviour.
        let comparator = UpgradeType {
            advanced: true,
            ..UpgradeType::default()
        };
        let saved = Upgrades::from_saved(["minecraft:comparator".to_string()], [1]);
        let advanced = saved.totals(|_| comparator);
        assert_eq!(
            advanced.filter_similar(FilterSimilar::Include),
            FilterSimilar::Include
        );
        let saved = Upgrades::from_saved(["minecraft:repeater".to_string()], [1]);
        let plain = saved.totals(|_| UpgradeType::default());
        assert_eq!(
            plain.filter_similar(FilterSimilar::Include),
            FilterSimilar::Ignore
        );
    }

    #[test]
    fn a_filter_entry_matches_a_stack_by_its_item_only_in_include_mode() {
        // Upstream `FilterSimilarMode`'s stated meaning (the mode is saved and never
        // read at 0.9.6): INCLUDE_SIMILAR treats a listed stack as its whole item,
        // so another stack of the same id passes whatever its components or damage.
        let mut filter = Filter::new();
        filter.set_mode(FilterMode::Whitelist);
        assert!(filter.add_variant("minecraft:stone", Some("named"), Some(1)));
        let modes = FilterModes::default();
        assert!(!filter.accepts_variant("minecraft:stone", Some("other"), None, modes));
        assert!(!filter.accepts_variant("minecraft:stone", None, Some(2), modes));
        let similar = FilterModes {
            similar: FilterSimilar::Include,
            ..FilterModes::default()
        };
        assert!(filter.accepts_variant("minecraft:stone", Some("other"), None, similar));
        assert!(filter.accepts_variant("minecraft:stone", None, Some(2), similar));
        // Another item is still not similar to the listed one.
        assert!(!filter.accepts_variant("minecraft:dirt", None, None, similar));
        // A blacklist inverts the match.
        filter.set_mode(FilterMode::Blacklist);
        assert!(!filter.accepts_variant("minecraft:stone", None, None, similar));
        assert!(filter.accepts_variant("minecraft:dirt", None, None, similar));
    }

    #[test]
    fn filters_are_per_side_and_an_unfiltered_side_takes_everything() {
        let mut filters = Filters::new();
        assert_eq!(filters.get(EAST), &Filter::new());
        assert!(
            filters.accepts(EAST, "minecraft:stone"),
            "no filter passes all"
        );
        filters.set(EAST, Filter::with_item("minecraft:stone"));
        assert!(filters.accepts(EAST, "minecraft:stone"));
        assert!(!filters.accepts(EAST, "minecraft:dirt"));
        assert!(
            filters.accepts(WEST, "minecraft:dirt"),
            "the other side is unfiltered"
        );
    }

    #[test]
    fn the_attachment_screen_lays_filter_slots_and_upgrades_out_per_side() {
        assert_eq!(FILTER_SLOTS, 3, "the base filter slots");
        assert_eq!(
            MAX_FILTER as usize, 15,
            "upstream Constants.Upgrades.MAX_FILTER"
        );
        assert_eq!(UPGRADE_SLOTS, 4, "upstream AttachedIo.UPGRADE_SLOTS");
        assert_eq!(ROW_SLOTS, 19, "fifteen filter slots and four upgrades");
        assert_eq!(SCREEN_SLOTS, 114, "the menu's container slots");
        assert_eq!(side_slot(DOWN, 0), 0);
        assert_eq!(side_slot(SOUTH, 1), 3 * ROW_SLOTS + 1);
        assert_eq!(side_slot(EAST, 14), 5 * ROW_SLOTS + 14);
        assert_eq!(upgrade_slot(DOWN, 0), MAX_FILTER as usize);
        assert_eq!(upgrade_slot(WEST, 0), 4 * ROW_SLOTS + MAX_FILTER as usize);
        assert_eq!(upgrade_slot(WEST, 3), 4 * ROW_SLOTS + ROW_SLOTS - 1);
        for face in 0..FACE_COUNT {
            for index in 0..MAX_FILTER as usize {
                let slot = side_slot(face, index);
                assert_eq!(slot_side(slot), Some((face, index)));
                assert_eq!(
                    slot_upgrade(slot),
                    None,
                    "a filter slot is not an upgrade slot"
                );
            }
            for index in 0..UPGRADE_SLOTS {
                let slot = upgrade_slot(face, index);
                assert_eq!(slot_upgrade(slot), Some((face, index)));
                assert_eq!(
                    slot_side(slot),
                    None,
                    "an upgrade slot is not a filter slot"
                );
            }
        }
        let beyond = slot_side(SCREEN_SLOTS);
        assert_eq!(beyond, None, "not a filter slot");
        assert_eq!(slot_upgrade(SCREEN_SLOTS), None);
    }

    #[test]
    fn a_sides_filter_is_what_its_slots_hold_up_to_its_size() {
        let ids = [
            (
                side_slot(NORTH, 0),
                "minecraft:stone".to_string(),
                None,
                None,
            ),
            (
                side_slot(NORTH, 1),
                "minecraft:dirt".to_string(),
                None,
                None,
            ),
            (
                side_slot(NORTH, 2),
                "minecraft:gravel".to_string(),
                None,
                None,
            ),
            (
                side_slot(NORTH, 3),
                "minecraft:sand".to_string(),
                Some("named".to_string()),
                Some(2),
            ),
            (
                side_slot(NORTH, 4),
                "minecraft:oak_log".to_string(),
                None,
                None,
            ),
            (
                side_slot(SOUTH, 0),
                "minecraft:sand".to_string(),
                None,
                None,
            ),
            // A duplicate and a slot past the rows are ignored.
            (
                side_slot(NORTH, 2),
                "minecraft:stone".to_string(),
                None,
                None,
            ),
            (SCREEN_SLOTS, "minecraft:oak_log".to_string(), None, None),
        ];
        let mut modes = [FilterMode::Blacklist; FACE_COUNT];
        modes[NORTH] = FilterMode::Whitelist;
        let mut sizes = [FILTER_SLOTS; FACE_COUNT];
        sizes[NORTH] = 5;
        let filters = Filters::from_slots(ids.clone(), modes, sizes);
        let north = filters.get(NORTH).items();
        assert_eq!(north.len(), 5);
        assert_eq!(north[0].id(), "minecraft:stone");
        assert_eq!(north[1].id(), "minecraft:dirt");
        assert_eq!(north[2].id(), "minecraft:gravel");
        assert_eq!(north[3].id(), "minecraft:sand");
        assert_eq!(north[3].nbt(), Some("named"));
        assert_eq!(north[3].damage(), Some(2));
        assert_eq!(north[4].id(), "minecraft:oak_log");
        assert_eq!(filters.get(NORTH).mode(), FilterMode::Whitelist);
        assert!(filters.accepts(NORTH, "minecraft:stone"));
        assert!(!filters.accepts(NORTH, "minecraft:any_item"));
        assert_eq!(filters.get(SOUTH).readout(), "sand (blacklist)");
        assert!(filters.get(EAST).items().is_empty());
        assert!(
            filters.accepts(EAST, "minecraft:any_item"),
            "an empty blacklist passes everything"
        );
        // A side at the base size keeps only its first three slots.
        sizes[NORTH] = FILTER_SLOTS;
        let narrowed = Filters::from_slots(ids, modes, sizes);
        let narrow = narrowed.get(NORTH).items();
        assert_eq!(narrow.len(), 3);
        assert_eq!(narrow[2].id(), "minecraft:gravel");
    }

    #[test]
    fn a_redstone_mode_gates_an_attachment_by_the_pipe_signal() {
        // Upstream `AttachedIo.isEnabledViaRedstone`: IGNORED always runs; REQUIRES_HIGH
        // only while the pipe has a neighbour signal; REQUIRES_LOW only while it has none.
        assert!(RedstoneMode::Ignored.allows(true));
        assert!(RedstoneMode::Ignored.allows(false));
        assert!(RedstoneMode::High.allows(true));
        assert!(!RedstoneMode::High.allows(false));
        assert!(!RedstoneMode::Low.allows(true));
        assert!(RedstoneMode::Low.allows(false));
        // The default is IGNORED (upstream's `AttachedIo` default); a command or a
        // saved string names a mode, and an unknown name is no mode at all.
        assert_eq!(RedstoneMode::default(), RedstoneMode::Ignored);
        assert_eq!(RedstoneMode::named("ignored"), Some(RedstoneMode::Ignored));
        assert_eq!(RedstoneMode::named("high"), Some(RedstoneMode::High));
        assert_eq!(RedstoneMode::named("low"), Some(RedstoneMode::Low));
        assert_eq!(RedstoneMode::named("sideways"), None);
        for mode in [RedstoneMode::Ignored, RedstoneMode::High, RedstoneMode::Low] {
            assert_eq!(RedstoneMode::named(mode.name()), Some(mode));
        }
    }

    #[test]
    fn a_destination_attachment_mode_gates_an_insertion() {
        // Upstream gates insertion at a destination attachment by the same
        // `AttachedIo.isEnabledViaRedstone` check as the moving one (`ItemHost` travel
        // end): a side with no attachment is always open, and an attached side takes
        // items only while its saved mode agrees with the pipe's signal.
        assert!(destination_allows(false, RedstoneMode::Ignored, true));
        assert!(destination_allows(false, RedstoneMode::High, false));
        assert!(destination_allows(false, RedstoneMode::Low, true));
        assert!(destination_allows(true, RedstoneMode::Ignored, true));
        assert!(destination_allows(true, RedstoneMode::Ignored, false));
        assert!(destination_allows(true, RedstoneMode::High, true));
        assert!(!destination_allows(true, RedstoneMode::High, false));
        assert!(!destination_allows(true, RedstoneMode::Low, true));
        assert!(destination_allows(true, RedstoneMode::Low, false));
    }

    #[test]
    fn an_inhibited_endpoint_sorts_after_every_plain_one() {
        let reachable = Reach::from_parts(vec![([0, 0, 0], 0), ([1, 0, 0], 1)]);
        let endpoints = [
            Endpoint {
                pipe: [0, 0, 0],
                face: NORTH,
            },
            Endpoint {
                pipe: [1, 0, 0],
                face: EAST,
            },
        ];
        let source = Endpoint {
            pipe: [0, 0, 0],
            face: WEST,
        };
        let order = destination_order(&reachable, &endpoints, source);
        assert_eq!(order, vec![0, 1]);
        assert_eq!(demote(order.clone(), &endpoints, |_, _| false), order);
        // An inhibitor on the nearest side sends the operation to the far one first.
        let near = |pipe: Pos, face: Face| pipe == [0, 0, 0] && face == NORTH;
        assert_eq!(demote(order, &endpoints, near), vec![1, 0]);
    }

    #[test]
    fn a_routing_mode_reorders_one_operations_destinations() {
        // Upstream `ItemHost.rearrangePaths` over the nearest-first path list:
        // CLOSEST keeps it, FURTHEST reverses it, RANDOM shuffles it and
        // ROUND_ROBIN rotates it by the attachment's saved index.
        let order = vec![0, 1, 2];
        assert_eq!(RoutingMode::default(), RoutingMode::Closest);
        let closest = route_order(order.clone(), RoutingMode::Closest, 0, 7);
        assert_eq!(closest, order);
        let furthest = route_order(order.clone(), RoutingMode::Furthest, 0, 7);
        assert_eq!(furthest, vec![2, 1, 0]);
        // A single path is left alone by every mode (upstream returns early).
        for mode in RoutingMode::ALL {
            assert_eq!(route_order(vec![5], mode, 3, 7), vec![5]);
        }
        // Round robin: the saved cursor picks the first path and wraps by the length.
        let first = route_order(order.clone(), RoutingMode::RoundRobin, 0, 7);
        assert_eq!(first, vec![0, 1, 2]);
        let second = route_order(order.clone(), RoutingMode::RoundRobin, 1, 7);
        assert_eq!(second, vec![1, 2, 0]);
        let wrapped = route_order(order.clone(), RoutingMode::RoundRobin, 4, 7);
        assert_eq!(wrapped, second, "the cursor wraps around the list");
        // Random: a permutation, reproducible for one seed, and it does shuffle.
        let drawn = route_order(order.clone(), RoutingMode::Random, 0, 7);
        let mut sorted = drawn.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, order, "a shuffle keeps every destination once");
        let again = route_order(order.clone(), RoutingMode::Random, 0, 7);
        assert_eq!(again, drawn, "the same seed draws the same order");
        let mut changed = false;
        for seed in 0..16u64 {
            changed |= route_order(order.clone(), RoutingMode::Random, 0, seed) != order;
        }
        assert!(changed, "the random mode shuffles");
        // The modes and their words round-trip, and an unknown word is no mode.
        for mode in RoutingMode::ALL {
            assert_eq!(RoutingMode::named(mode.name()), Some(mode));
        }
        assert_eq!(RoutingMode::named("nearest"), None);
    }

    #[test]
    fn a_round_robin_cursor_advances_only_under_round_robin() {
        // Upstream `incrementRoundRobin` advances the saved index by the paths
        // walked, and only when the routing mode is ROUND_ROBIN.
        assert_eq!(advance_cursor(RoutingMode::RoundRobin, 0, 3), 3);
        assert_eq!(advance_cursor(RoutingMode::RoundRobin, 5, 2), 7);
        assert_eq!(advance_cursor(RoutingMode::Closest, 5, 2), 5);
        assert_eq!(advance_cursor(RoutingMode::Furthest, 5, 2), 5);
        assert_eq!(advance_cursor(RoutingMode::Random, 5, 2), 5);
        // The random seed is a function of time, place and side: one operation
        // replays, another tick, side or place differs.
        let seed = route_seed(100, [1, 2, 3], EAST);
        assert_eq!(seed, route_seed(100, [1, 2, 3], EAST));
        assert_ne!(seed, route_seed(101, [1, 2, 3], EAST));
        assert_ne!(seed, route_seed(100, [1, 2, 3], WEST));
        assert_ne!(seed, route_seed(100, [1, 2, 4], EAST));
        assert_ne!(seed, route_seed(100, [-1, 2, 3], EAST));
    }

    #[test]
    fn the_advanced_upgrade_unlocks_the_routing_modes_and_oversending() {
        // Upstream `ItemAttachedIo.getRoutingMode`/`getOversendingMode`: the saved
        // setting is answered only while an upgrade allows the advanced behaviour;
        // without it the side stays at closest and prevent-oversending.
        for mode in RoutingMode::ALL {
            assert_eq!(mode.allowed(false), RoutingMode::Closest, "{mode:?}");
            assert_eq!(mode.allowed(true), mode);
        }
        for mode in Oversending::ALL {
            assert_eq!(mode.allowed(false), Oversending::Prevent);
            assert_eq!(mode.allowed(true), mode);
        }
        assert_eq!(Oversending::default(), Oversending::Prevent);
        // The words round-trip and an unknown word is no setting.
        for mode in Oversending::ALL {
            assert_eq!(Oversending::named(mode.name()), Some(mode));
        }
        assert_eq!(Oversending::named("bogus"), None);
    }

    #[test]
    fn a_stuffed_buffer_waits_in_order_and_a_retry_empties_it() {
        // Upstream `ItemAttachedIo.stuffedItems`: what an insertion refused waits on
        // the attachment as a map from item to count, merged on every new refusal,
        // saved while non-empty, and emptied into a destination by a later operation.
        let mut stuffed = Stuffed::new();
        assert!(stuffed.is_empty());
        assert_eq!(stuffed.total(), 0);
        assert_eq!(stuffed.readout(), "none");
        stuffed.merge("minecraft:stone", 3);
        stuffed.merge("minecraft:dirt", 1);
        stuffed.merge("minecraft:stone", 1);
        // A repeated item adds to its first entry; the insertion order is kept.
        assert_eq!(
            stuffed.entries(),
            [
                ("minecraft:stone".to_string(), 4),
                ("minecraft:dirt".to_string(), 1)
            ]
        );
        assert_eq!(stuffed.total(), 5);
        assert_eq!(stuffed.readout(), "4 stone,1 dirt");
        // A retry takes from the oldest entry first and an emptied entry leaves.
        assert_eq!(stuffed.take("minecraft:stone", 2), 2);
        assert_eq!(stuffed.take("minecraft:stone", 9), 2);
        assert_eq!(stuffed.take("minecraft:stone", 1), 0);
        assert_eq!(stuffed.take("minecraft:dirt", 1), 1);
        assert!(stuffed.is_empty());
        // An empty id or a zero amount waits for nothing.
        stuffed.merge("", 4);
        stuffed.merge("minecraft:sand", 0);
        assert!(stuffed.is_empty());
        // A saved compound is ids paired with counts: damaged entries are dropped
        // and repeats merged, as upstream's map load does.
        let ids = [
            "minecraft:stone".to_string(),
            String::new(),
            "minecraft:stone".to_string(),
        ];
        let saved = Stuffed::from_saved(ids, [2, 5, 1]);
        assert_eq!(saved.entries(), [("minecraft:stone".to_string(), 3)]);
        assert_eq!(
            Stuffed::from_saved(["minecraft:sand".to_string()], [0]),
            Stuffed::new()
        );
        assert_eq!(
            Stuffed::from_saved(["minecraft:sand".to_string()], [-2]),
            Stuffed::new()
        );
        let repeated = Stuffed::from_saved(
            ["minecraft:sand".to_string(), "minecraft:sand".to_string()],
            [1, 1],
        );
        assert_eq!(repeated.entries(), [("minecraft:sand".to_string(), 2)]);
    }

    #[test]
    fn a_pipe_placed_in_water_is_waterlogged_and_schedules_the_water_tick() {
        // Upstream `PipeBlock.getStateForPlacement` sets the pipe's `waterlogged`
        // property exactly where the position's fluid type is `Fluids.WATER`
        // (`fluidState.getType() == Fluids.WATER`), and
        // `SimpleWaterloggedBlock.updateShape` schedules the water tick of a
        // waterlogged pipe on every shape update at vanilla's tick delay.
        assert!(placement_waterlogged(PlacementFluid::Water));
        assert!(
            !placement_waterlogged(PlacementFluid::None),
            "nothing there is no water"
        );
        assert!(
            !placement_waterlogged(PlacementFluid::Other),
            "another fluid never waterlogs a pipe"
        );
        assert_eq!(WATER_TICK_DELAY, 5, "vanilla Fluids.WATER.getTickDelay");
        assert_eq!(water_tick(true), Some(WATER_TICK_DELAY));
        assert_eq!(water_tick(false), None, "a dry pipe schedules nothing");
    }

    #[test]
    fn an_upgrade_side_holds_four_stacks_one_of_each() {
        // Upstream `UpgradeContainer`: four slots (`AttachedIo.UPGRADE_SLOTS`), one
        // stack per item, and only an item whose type has a slot limit.
        let mut upgrades = Upgrades::new();
        assert!(upgrades.is_empty());
        assert_eq!(
            upgrades.insert("minecraft:repeater", 5, 3),
            3,
            "the slot limit caps the stack"
        );
        assert_eq!(
            upgrades.insert("minecraft:repeater", 1, 3),
            0,
            "one stack per item"
        );
        assert_eq!(upgrades.insert("minecraft:hopper", 1, 6), 1);
        assert_eq!(upgrades.insert("minecraft:sticky_piston", 1, 1), 1);
        assert_eq!(upgrades.insert("minecraft:bucket", 1, 3), 1);
        assert_eq!(
            upgrades.insert("minecraft:cauldron", 1, 1),
            0,
            "the fifth stack has no slot"
        );
        assert_eq!(upgrades.insert("", 1, 3), 0);
        assert_eq!(upgrades.insert("minecraft:sand", 1, 0), 0);
        assert_eq!(upgrades.entries().len(), UPGRADE_SLOTS);
        assert_eq!(
            upgrades.readout(),
            "minecraft:repeater x3, minecraft:hopper x1, minecraft:sticky_piston x1, minecraft:bucket x1"
        );
        // A saved compound is ids paired with counts, in slot order: repeats merge
        // into their first slot, an empty id or a non-positive count is dropped, and
        // only four slots survive a damaged save.
        let saved = Upgrades::from_saved(
            [
                "minecraft:repeater",
                "minecraft:repeater",
                "",
                "minecraft:bucket",
                "a:one",
                "a:two",
            ]
            .map(str::to_owned),
            [2, 3, 4, 0, 1, 1],
        );
        assert_eq!(
            saved.entries(),
            [
                ("minecraft:repeater".to_string(), 5),
                ("a:one".to_string(), 1),
                ("a:two".to_string(), 1),
            ]
        );
        let mut upgrades = saved;
        upgrades.clear();
        assert!(upgrades.is_empty());
        assert_eq!(upgrades.readout(), "none");
    }

    #[test]
    fn the_upgrades_set_an_attachments_rates_as_upstream_computes_them() {
        // Upstream `UpgradeContainer` over `UpgradeType`: every stack's count
        // multiplies its type's values, then the rate formulas apply with their clamps.
        let none = Upgrades::new().totals(|_| UpgradeType::default());
        assert_eq!(none.items_per_operation(), ITEMS_PER_OPERATION);
        assert_eq!(none.operation_tick_delay(), OPERATION_TICK_DELAY);
        assert_eq!(none.fluid_per_tick(), FLUID_PER_TICK);
        assert_eq!(none.filter_size(), FILTER_SLOTS);
        assert_eq!(none.item_speedup_factor(), 1.0);
        assert!(!none.advanced_behavior());
        // A repeater: +1 transfer frequency, so 40 / (1 + 1) = 20 ticks; a stack
        // of three is 40 / 4 = 10.
        let repeater = UpgradeType {
            slot_limit: 3,
            item_frequency: 1,
            ..UpgradeType::default()
        };
        assert_eq!(
            Upgrades::from_saved(["minecraft:repeater".to_string()], [1])
                .totals(|_| repeater)
                .operation_tick_delay(),
            20
        );
        assert_eq!(
            Upgrades::from_saved(["minecraft:repeater".to_string()], [3])
                .totals(|_| repeater)
                .operation_tick_delay(),
            10
        );
        // A hopper: +5 items per operation and +2 filter slots.
        let hopper = UpgradeType {
            slot_limit: 6,
            item_count: 5,
            filter_slots: 2,
            ..UpgradeType::default()
        };
        let counted =
            Upgrades::from_saved(["minecraft:hopper".to_string()], [1]).totals(|_| hopper);
        assert_eq!(counted.items_per_operation(), 9);
        assert_eq!(counted.filter_size(), 5);
        // A bucket adds and a cauldron multiplies the fluid rate: (1+1) x (1+1) x 20.
        let bucket = UpgradeType {
            slot_limit: 3,
            fluid_add: 1,
            ..UpgradeType::default()
        };
        let cauldron = UpgradeType {
            slot_limit: 1,
            fluid_multiply: 1,
            ..UpgradeType::default()
        };
        assert_eq!(
            Upgrades::from_saved(["minecraft:bucket".to_string()], [1])
                .totals(|_| bucket)
                .fluid_per_tick(),
            40
        );
        let both = Upgrades::from_saved(
            [
                "minecraft:bucket".to_string(),
                "minecraft:cauldron".to_string(),
            ],
            [1, 1],
        )
        .totals(|item| {
            if item == "minecraft:bucket" {
                bucket
            } else {
                cauldron
            }
        });
        assert_eq!(both.fluid_per_tick(), 80);
        // A sticky piston adds item speed (the travel factor) and a comparator
        // allows the advanced behaviour.
        let piston = UpgradeType {
            slot_limit: 1,
            item_speed: 1,
            ..UpgradeType::default()
        };
        assert_eq!(
            Upgrades::from_saved(["minecraft:sticky_piston".to_string()], [1])
                .totals(|_| piston)
                .item_speedup_factor(),
            2.0
        );
        let comparator = UpgradeType {
            slot_limit: 1,
            advanced: true,
            ..UpgradeType::default()
        };
        assert!(
            Upgrades::from_saved(["minecraft:comparator".to_string()], [1])
                .totals(|_| comparator)
                .advanced_behavior()
        );
        // The clamps are upstream's: one tick at least, 200 at most, a filter list
        // at most MAX_FILTER, a speedup 0.25..20.
        let huge = UpgradeType {
            slot_limit: 1,
            item_frequency: 1000,
            item_count: 1000,
            filter_slots: 1000,
            item_speed: 1000,
            ..UpgradeType::default()
        };
        let clamped = Upgrades::from_saved(["x:y".to_string()], [1]).totals(|_| huge);
        assert_eq!(clamped.operation_tick_delay(), 1);
        assert_eq!(clamped.items_per_operation(), 1004);
        assert_eq!(clamped.filter_size(), MAX_FILTER as usize);
        assert_eq!(clamped.item_speedup_factor(), 20.0);
        // An item no data describes is the dummy type: no effect and no slot.
        assert_eq!(UpgradeType::default().slot_limit, 0);
    }

    #[test]
    fn a_sides_upgrade_cadence_is_its_own_delay() {
        // The pipe at 21,100,4 has phase (21+100+4) % 40 = 5; a side's operation runs
        // when (game_time + phase) is a multiple of its own delay.
        let phase = phase_of([21, 100, 4]);
        assert_eq!(phase, 5);
        assert!(is_operation_tick_with(35, phase, OPERATION_TICK_DELAY));
        assert!(!is_operation_tick_with(15, phase, OPERATION_TICK_DELAY));
        assert!(is_operation_tick_with(15, phase, 20));
        assert!(is_operation_tick_with(35, phase, 20));
        assert!(!is_operation_tick_with(25, phase, 20));
        assert!(
            !is_operation_tick_with(35, phase, 0),
            "a zero delay never runs"
        );
        // The unupgraded form is the 40-tick one.
        assert_eq!(
            is_operation_tick(35, phase),
            is_operation_tick_with(35, phase, OPERATION_TICK_DELAY)
        );
    }

    #[test]
    fn an_upgrades_credit_is_its_own_rate_banked_to_a_bucket() {
        assert_eq!(grant_credit_with(0, 40), 40);
        assert_eq!(grant_credit_with(20, 40), 60);
        assert_eq!(grant_credit_with(980, 40), FLUID_CREDIT_MAX);
        assert_eq!(grant_credit(0), FLUID_PER_TICK);
    }

    #[test]
    fn an_upgrade_items_data_file_is_named_after_it() {
        // Upstream lists `data/moderndynamics/attachment_upgrades/**/*.json`; the file
        // of an item is its id under that folder (a vanilla item at the root).
        assert_eq!(
            upgrade_resource_path("minecraft:repeater").as_deref(),
            Some("moderndynamics:attachment_upgrades/repeater.json")
        );
        assert_eq!(
            upgrade_resource_path("ae2:speed_card").as_deref(),
            Some("moderndynamics:attachment_upgrades/ae2/speed_card.json")
        );
        assert_eq!(upgrade_resource_path("noseparator"), None);
        assert_eq!(upgrade_resource_path("minecraft:"), None);
    }
}
