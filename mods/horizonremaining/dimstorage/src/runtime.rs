// DimStorage for Horizon — the frequency store and its merge (pure).
//
// Ported from DimStorage 9.1.1 (Edivad99/DimStorage, AGPL-3.0-only) for
// Minecraft Java 1.21.1 NeoForge. The upstream source was read for behaviour
// only; this is a clean-room Rust rewrite.
//
// Upstream keeps one `DimChestStorage` per `Frequency` (an optional owner
// profile and an integer channel) in a world-global `SavedData`, and every
// dimensional chest with that frequency opens the same 54-slot `Container`.
// Horizon gives a mod block entity its own item slots, so this port keeps the
// frequency store here (the truth) and mirrors it into each chest's slots once
// per block-entity tick. A per-chest snapshot makes the mirror a three-way
// merge: local edits (a player or a hopper) are written to the store, remote
// edits (another chest, another dimension) are adopted, and a slot changed on
// both sides keeps the local value.
//
// Slice 1 is the dimensional chest. The tank, tablet, owner/lock screen,
// upgrades and the custom renderer are deferred; see ../notes.md.

use std::collections::{BTreeMap, BTreeSet};

/// A dimensional chest's slots: six rows of nine, as upstream's
/// `DimChestStorage.getContainerSize()`.
pub const SLOTS: usize = 54;

/// Upstream's container stack limit (`getMaxStackSize`). A menu slot still
/// respects the item's own limit below it.
pub const MAX_STACK: u32 = 64;

/// A store key: upstream's `Frequency(Optional<GameProfile>, int channel)`.
/// Slice 1 only creates public frequencies; the owner field is kept so a
/// saved frequency from a later slice is not lost.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Frequency {
    pub owner: Option<String>,
    pub channel: i32,
}

impl Frequency {
    /// `new Frequency()` upstream: public, channel 1.
    pub const DEFAULT: Frequency = Frequency {
        owner: None,
        channel: 1,
    };

    pub fn new(owner: Option<String>, channel: i32) -> Self {
        Frequency { owner, channel }
    }

    pub fn public(channel: i32) -> Self {
        Frequency {
            owner: None,
            channel,
        }
    }

    /// The store file's and block entity's text: `public,1` or `<uuid>,1`.
    pub fn text(&self) -> String {
        format!(
            "{},{}",
            self.owner.as_deref().unwrap_or("public"),
            self.channel
        )
    }

    /// Parse `public,1` or `<uuid>,1`; none for anything else.
    pub fn parse(text: &str) -> Option<Frequency> {
        let (owner, channel) = text.rsplit_once(',')?;
        let channel = channel.parse().ok()?;
        let owner = if owner == "public" {
            None
        } else if owner.is_empty() {
            return None;
        } else {
            Some(owner.to_owned())
        };
        Some(Frequency::new(owner, channel))
    }

    /// A player-facing label (`public / 1`).
    pub fn label(&self) -> String {
        format!(
            "{} / {}",
            self.owner.as_deref().unwrap_or("public"),
            self.channel
        )
    }

    /// The same owner on another channel: a retune never changes who owns it.
    #[must_use]
    pub fn retuned(&self, channel: i32) -> Frequency {
        Frequency {
            owner: self.owner.clone(),
            channel,
        }
    }

    /// The same channel under another owner (`None` makes it public).
    #[must_use]
    pub fn owned(&self, owner: Option<String>) -> Frequency {
        Frequency {
            owner,
            channel: self.channel,
        }
    }
}

/// One item slot as the store persists it. The glue implements this for the
/// game's item stack (SNBT text); the tests use a small struct.
pub trait Slot: Clone + PartialEq {
    fn encode(&self) -> String;
    fn decode(text: &str) -> Option<Self>;
}

/// A slot value that can be split and merged. Counts are part of the value,
/// but `same_kind` compares only the item and its components, as
/// `ItemStack.isSameItem` does for a container.
pub trait Stack: Slot {
    fn count(&self) -> u32;
    fn with_count(&self, count: u32) -> Self;
    fn same_kind(&self, other: &Self) -> bool;
}

/// Put as much of `item` as fits into these slots, topping up equal stacks
/// first and then using empty slots; answers how many items were left over.
pub fn deposit<T: Stack>(slots: &mut [Option<T>], item: &T, max_stack: u32) -> u32 {
    let mut remaining = item.count();
    if remaining == 0 || max_stack == 0 {
        return remaining;
    }
    // Vanilla `SimpleContainer.addItem` tops up equal stacks before it uses
    // an empty slot.
    for slot in slots.iter_mut() {
        let Some(existing) = slot.as_mut() else {
            continue;
        };
        if !existing.same_kind(item) {
            continue;
        }
        let room = max_stack.saturating_sub(existing.count());
        if room == 0 {
            continue;
        }
        let add = room.min(remaining);
        *existing = existing.with_count(existing.count() + add);
        remaining -= add;
        if remaining == 0 {
            return 0;
        }
    }
    for slot in slots.iter_mut() {
        if slot.is_some() {
            continue;
        }
        let add = max_stack.min(remaining);
        *slot = Some(item.with_count(add));
        remaining -= add;
        if remaining == 0 {
            return 0;
        }
    }
    remaining
}

/// Take up to `count` items from one slot; answers the stack removed.
pub fn withdraw<T: Stack>(slots: &mut [Option<T>], slot: usize, count: u32) -> Option<T> {
    if count == 0 {
        return None;
    }
    let existing = slots.get(slot)?.clone()?;
    let take = count.min(existing.count());
    if take == 0 {
        return None;
    }
    if take == existing.count() {
        slots[slot] = None;
    } else {
        slots[slot] = Some(existing.with_count(existing.count() - take));
    }
    Some(existing.with_count(take))
}

/// The most channels one world's store keeps. A player can mint channel ids with a command, so
/// the map is bounded: past this, a new channel is refused until one empties (an empty channel is
/// dropped). 4096 channels is far beyond any real shared-storage world.
pub const MAX_CHANNELS: usize = 4096;

/// How many slots hold an item.
pub fn used<T>(slots: &[Option<T>]) -> usize {
    slots.iter().filter(|slot| slot.is_some()).count()
}

/// Every frequency's inventory, the world's truth.
#[derive(Clone, Debug, PartialEq)]
pub struct Store<T> {
    frequencies: BTreeMap<Frequency, Vec<Option<T>>>,
}

impl<T: Slot> Default for Store<T> {
    fn default() -> Self {
        Store {
            frequencies: BTreeMap::new(),
        }
    }
}

impl<T: Slot> Store<T> {
    pub fn new() -> Self {
        Store::default()
    }

    /// Whether this frequency has an entry (an empty entry still counts).
    pub fn contains(&self, frequency: &Frequency) -> bool {
        self.frequencies.contains_key(frequency)
    }

    /// Whether this frequency may hold items: a known channel always may, and a new
    /// one while the store is below [`MAX_CHANNELS`]. A new one past the cap cannot
    /// be created, so a write to it is a refusal, not a store change — the chest-side
    /// twin of `TankStore::admits`.
    pub fn admits(&self, frequency: &Frequency) -> bool {
        self.contains(frequency) || self.frequencies.len() < MAX_CHANNELS
    }

    /// The frequency's slots, `SLOTS` long; empty when it has no entry.
    pub fn slots(&self, frequency: &Frequency) -> Vec<Option<T>> {
        self.frequencies
            .get(frequency)
            .cloned()
            .unwrap_or_else(|| vec![None; SLOTS])
    }

    /// Store a channel's slots; answers whether they were taken.
    ///
    /// An empty channel is not retained: syncing a chest that has never held anything (or one
    /// that just emptied) used to materialize a permanent 54-slot entry, and arbitrary signed
    /// channel ids plus a public retune path made that unbounded. A new channel beyond
    /// [`MAX_CHANNELS`] is refused rather than growing the store without limit; an existing one
    /// always accepts.
    pub fn set(&mut self, frequency: &Frequency, slots: Vec<Option<T>>) -> bool {
        let slots = pad(&slots);
        if used(&slots) == 0 {
            self.frequencies.remove(frequency);
            return false;
        }
        if !self.frequencies.contains_key(frequency) && self.frequencies.len() >= MAX_CHANNELS {
            return false;
        }
        self.frequencies.insert(frequency.clone(), slots);
        true
    }

    /// How many channels the store remembers.
    pub fn channels(&self) -> usize {
        self.frequencies.len()
    }

    /// The non-empty slots of a frequency.
    pub fn count(&self, frequency: &Frequency) -> usize {
        self.frequencies
            .get(frequency)
            .map_or(0, |slots| used(slots))
    }

    /// The store file's text: a header, then one `f` line per frequency and
    /// one `i <slot> <snbt>` line per item.
    pub fn encode(&self) -> String {
        let mut out = String::from("# dimstorage 1\n");
        for (frequency, slots) in &self.frequencies {
            out.push_str("f ");
            out.push_str(&frequency.text());
            out.push('\n');
            for (index, slot) in slots.iter().enumerate() {
                if let Some(item) = slot {
                    out.push_str(&format!("i {index} {}\n", item.encode()));
                }
            }
        }
        out
    }

    /// Parse the store file; bad lines are skipped and reported.
    pub fn decode(text: &str) -> (Self, Vec<String>) {
        let mut store = Store::new();
        let mut warnings = Vec::new();
        let mut current = None;
        for (number, raw) in text.lines().enumerate() {
            let line = raw.trim_end_matches('\r').trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("f ") {
                match Frequency::parse(rest.trim()) {
                    Some(frequency) => {
                        store
                            .frequencies
                            .entry(frequency.clone())
                            .or_insert_with(|| vec![None; SLOTS]);
                        current = Some(frequency);
                    }
                    None => {
                        warnings.push(format!(
                            "line {}: bad frequency {:?}",
                            number + 1,
                            rest.trim()
                        ));
                        current = None;
                    }
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("i ") {
                let Some(frequency) = current.as_ref() else {
                    warnings.push(format!("line {}: item before a frequency", number + 1));
                    continue;
                };
                let Some((index_text, item_text)) = rest.split_once(' ') else {
                    warnings.push(format!("line {}: item line without a slot", number + 1));
                    continue;
                };
                let Ok(index) = index_text.parse::<usize>() else {
                    warnings.push(format!("line {}: bad slot {:?}", number + 1, index_text));
                    continue;
                };
                if index >= SLOTS {
                    warnings.push(format!("line {}: slot {index} is past {SLOTS}", number + 1));
                    continue;
                }
                match T::decode(item_text) {
                    Some(item) => {
                        if let Some(slots) = store.frequencies.get_mut(frequency)
                            && let Some(slot) = slots.get_mut(index)
                        {
                            *slot = Some(item);
                        }
                    }
                    None => warnings.push(format!("line {}: bad item {:?}", number + 1, item_text)),
                }
                continue;
            }
            warnings.push(format!("line {}: unknown line {line:?}", number + 1));
        }
        (store, warnings)
    }
}

impl<T: Stack> Store<T> {
    /// Deposit into one frequency; answers the leftover count. A channel the store
    /// cannot admit (a new one at [`MAX_CHANNELS`]) takes nothing: the whole count
    /// is left over, because `set` would refuse the slots deposit just filled.
    pub fn deposit(&mut self, frequency: &Frequency, item: &T, max_stack: u32) -> u32 {
        if item.count() > 0 && !self.admits(frequency) {
            return item.count();
        }
        let mut slots = self.slots(frequency);
        let left = deposit(&mut slots, item, max_stack);
        if left < item.count() {
            self.set(frequency, slots);
        }
        left
    }

    /// Withdraw from one frequency's slot.
    pub fn withdraw(&mut self, frequency: &Frequency, slot: usize, count: u32) -> Option<T> {
        let mut slots = self.slots(frequency);
        let taken = withdraw(&mut slots, slot, count);
        if taken.is_some() {
            self.set(frequency, slots);
        }
        taken
    }
}

/// One slot's edit, applied to the store's value.
///
/// `snap` is what this chest last saw, `local` what it holds now and `remote` what the store holds
/// now. A same-kind edit is a count delta on the store's value (clamped to a slot); a slot whose
/// item changed is a replacement, so the local value wins.
fn merged_slot<T: Stack>(snap: Option<&T>, local: Option<&T>, remote: Option<&T>) -> Option<T> {
    let same_kind = snap.is_some_and(|snap| local.is_none_or(|local| local.same_kind(snap)));
    if !same_kind {
        return local.cloned();
    }
    let snap = snap.expect("same_kind needs a snapshot");
    if remote.is_some_and(|remote| !remote.same_kind(snap)) {
        // Another chest replaced the slot with a different item at the same time: a tie, and the
        // local edit is the newer value.
        return local.cloned();
    }
    let base = i64::from(remote.map_or(0, Stack::count));
    let delta = i64::from(local.map_or(0, Stack::count)) - i64::from(snap.count());
    let want = base + delta;
    if want <= 0 {
        return None;
    }
    let kept = want.min(i64::from(MAX_STACK)).min(i64::from(u32::MAX)) as u32;
    local.unwrap_or(snap).with_count(kept).into()
}

/// What an edited slot shows: the store's value, unless the chest holds more (an insert that did
/// not fit) — then the local stack, which the chest keeps rather than losing.
fn shown_slot<T: Stack>(local: Option<&T>, authoritative: Option<&T>) -> Option<T> {
    match (local, authoritative) {
        (Some(local), Some(authoritative)) if local.count() > authoritative.count() => {
            Some(local.clone())
        }
        _ => authoritative.cloned(),
    }
}

/// How far from a block a player without operator rights may still use a channel command: the
/// vanilla block-interaction reach (4.5 blocks) plus slack, from the player's position to the
/// block centre. The commands name and retune a chest at any loaded coordinates, so a remote use
/// has to be an operator's.
pub const READ_REACH: f64 = 6.0;

/// Whether a command source may use the chest at `pos`: `operator` is its permission level
/// reaching 2; a player below it may use only a chest within [`READ_REACH`], and a non-player
/// source without it nothing.
#[must_use]
pub fn may_read(operator: bool, player: Option<[f64; 3]>, pos: [i32; 3]) -> bool {
    if operator {
        return true;
    }
    player.is_some_and(|player| {
        let centre = [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        ];
        let distance_squared: f64 = (0..3)
            .map(|axis| (player[axis] - centre[axis]).powi(2))
            .sum();
        distance_squared <= READ_REACH * READ_REACH
    })
}

/// Whether a withdrawal may run: it needs a recipient who can hold the items.
#[must_use]
pub fn take_allowed(can_hold: bool, slot: usize, count: u32) -> bool {
    can_hold && slot < SLOTS && count > 0
}

/// Whether a player may set or retune a frequency: an operator may touch any,
/// otherwise it must be public or already the player's own.
#[must_use]
pub fn may_manage(operator: bool, player: Option<&str>, frequency: &Frequency) -> bool {
    operator
        || frequency
            .owner
            .as_deref()
            .is_none_or(|owner| player == Some(owner))
}

/// Whether fluid may move through a tank that is `locked`: a lock closes the tank to
/// every transfer (upstream answers a null fluid handler while `isLocked`), until its
/// owner or an operator unlocks it with `/dimstorage lock`.
#[must_use]
pub fn may_transfer(locked: bool) -> bool {
    !locked
}

/// The item an empty bucket is: the one that takes a tank's waterlogged water.
pub const EMPTY_BUCKET: &str = "minecraft:bucket";

/// The item an empty bucket becomes when it takes water.
pub const WATER_BUCKET: &str = "minecraft:water_bucket";

/// Which fluid an empty bucket on a tank takes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BucketSource {
    /// The water the tank's `waterlogged` state holds: clear the property and hand a
    /// water bucket over (vanilla `SimpleWaterloggedBlock.pickupBlock`).
    Waterlogged,
    /// The tank's channel, moved through the game's fluid handler.
    Channel,
}

/// The bucket-vs-channel precedence of one tank click: upstream's `DimTank` is a
/// `SimpleWaterloggedBlock`, so an empty bucket takes the water its state holds before
/// the channel; every other click belongs to the channel.
#[must_use]
pub fn tank_bucket_source(waterlogged: bool, held: Option<&str>) -> BucketSource {
    if waterlogged && held == Some(EMPTY_BUCKET) {
        BucketSource::Waterlogged
    } else {
        BucketSource::Channel
    }
}

/// Whether a player's break of a frequency-owning block may proceed: upstream's
/// `DimBlockBase.onDestroyedByPlayer` lets it through when the frequency is accessible
/// (`canAccess`: public, or already the player's own) or the player is creative.
#[must_use]
pub fn may_break(creative: bool, player: Option<&str>, frequency: &Frequency) -> bool {
    creative || may_manage(false, player, frequency)
}

/// Whether a player may open a dimensional chest's or tank's menu: upstream's
/// `canAccess` on the block's own use (`BlockEntityFrequencyOwner.useItemOn`) -- a
/// public frequency is open to anyone, an owned one only to its owner. There is no
/// operator exception on this path (the commands are the port's admin surface), so
/// the rule has no operator parameter: the absence is the rule.
#[must_use]
pub fn may_open_menu(player: Option<&str>, frequency: &Frequency) -> bool {
    may_manage(false, player, frequency)
}

/// Which dimensional block a menu belongs to: a chest's 54-slot menu is its
/// inventory, while a tank's screen carries the lock button that reopens it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuBlock {
    Chest,
    Tank,
}

/// Why a menu refuses to open for a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuRefusal {
    /// The frequency belongs to another player (upstream's `canAccess`).
    Foreign,
    /// The chest is locked: its menu exposes the inventory that upstream's
    /// locked chest refuses through its item handler.
    Locked,
}

/// Why a block's menu refuses to open for this player, if it does: upstream's
/// `canAccess` first (a public frequency opens for anyone, an owned one only
/// for its owner), then a chest's lock. A locked tank keeps its screen, because
/// its lock button lives on it; a locked chest's menu is the inventory itself.
#[must_use]
pub fn menu_refusal(
    player: Option<&str>,
    frequency: &Frequency,
    locked: bool,
    block: MenuBlock,
) -> Option<MenuRefusal> {
    if !may_open_menu(player, frequency) {
        return Some(MenuRefusal::Foreign);
    }
    if locked && block == MenuBlock::Chest {
        return Some(MenuRefusal::Locked);
    }
    None
}

/// The root words this mod's commands answer under. Upstream registers `dimtablet` and
/// redirects `dimstorage` to it (`DimCommands.init`); the pin has no redirect, so the port
/// registers the same usages under both roots.
pub const COMMAND_ROOTS: [&str; 2] = ["dimstorage", "dimtablet"];

/// The canonical root the dispatch matches: the `dimtablet` alias is the same command
/// family as `dimstorage`; any other root is left as it is.
#[must_use]
pub fn canonical_root(root: &str) -> &str {
    if root == "dimtablet" {
        "dimstorage"
    } else {
        root
    }
}

// ---------------------------------------------------------------------------
// The dimensional tablet (slice 19): the item's component and the menu's clicks
// ---------------------------------------------------------------------------

/// The tablet's carried state, upstream's `FrequencyTabletComponent`: the frequency it is bound
/// to and whether it collects. The port spells it as one text component
/// (`<frequency>;<0|1>`, e.g. `public,7;1`); upstream's codec is a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabletState {
    pub frequency: Frequency,
    pub autocollect: bool,
}

impl TabletState {
    /// The component's text: the frequency's canonical spelling and the flag.
    pub fn text(&self) -> String {
        format!("{};{}", self.frequency.text(), u8::from(self.autocollect))
    }

    /// Parse the component text; none for anything else (a foreign record-shaped value reads
    /// as an unbound tablet, as the chest's frequency component reads as default).
    pub fn parse(text: &str) -> Option<TabletState> {
        let (frequency, flag) = text.rsplit_once(';')?;
        let frequency = Frequency::parse(frequency)?;
        let autocollect = match flag {
            "0" => false,
            "1" => true,
            _ => return None,
        };
        Some(TabletState {
            frequency,
            autocollect,
        })
    }
}

/// The default autocollect list, upstream's `Config.DimTablet.allow_list` default (the port has
/// no config file yet, so the default is the rule).
pub const TABLET_COLLECTS: [&str; 10] = [
    "minecraft:dirt",
    "minecraft:gravel",
    "minecraft:cobblestone",
    "minecraft:granite",
    "minecraft:diorite",
    "minecraft:andesite",
    "minecraft:sand",
    "minecraft:sandstone",
    "minecraft:netherrack",
    "minecraft:end_stone",
];

/// The tablet's allow list in force, upstream's `Config.DimTablet.allow_list`: the item ids
/// the tablet takes from the player's inventory into its bound channel. The compiled
/// [`TABLET_COLLECTS`] is only the default the config file starts with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabletConfig {
    pub allow_list: Vec<String>,
}

impl Default for TabletConfig {
    fn default() -> Self {
        TabletConfig {
            allow_list: TABLET_COLLECTS.iter().map(|id| (*id).to_owned()).collect(),
        }
    }
}

impl TabletConfig {
    /// Whether `id` is on the list (upstream's `containItem`).
    #[must_use]
    pub fn collects(&self, id: &str) -> bool {
        self.allow_list.iter().any(|allowed| allowed == id)
    }

    /// Append `id` to the list (upstream's `addItem`): refused for an empty id (air) or
    /// one already listed, leaving the list unchanged; whether it was added.
    pub fn add(&mut self, id: &str) -> bool {
        if id.is_empty() || self.collects(id) {
            return false;
        }
        self.allow_list.push(id.to_owned());
        true
    }

    /// Remove `id` from the list (upstream's `removeItem`): refused for an empty id or
    /// one not listed, leaving the list unchanged; whether it was removed.
    pub fn remove(&mut self, id: &str) -> bool {
        let Some(index) = self.allow_list.iter().position(|allowed| allowed == id) else {
            return false;
        };
        self.allow_list.remove(index);
        true
    }

    /// Empty the list (`/dimstorage removeAll`): upstream sets a new empty list.
    pub fn clear(&mut self) {
        self.allow_list.clear();
    }

    /// Parse the mod's config text (TOML): `allow_list` from any section. Unknown keys,
    /// comments and malformed entries are skipped; a missing key keeps the default.
    pub fn parse(text: &str) -> TabletConfig {
        allow_list_value(text).map_or_else(TabletConfig::default, |allow_list| TabletConfig {
            allow_list,
        })
    }

    /// The config text written when the file is missing.
    pub fn format(&self) -> String {
        let mut text = String::from(
            "# DimStorage (Horizon port) config.\n\
             # The items the dimensional tablet takes from the player's inventory into\n\
             # the chest it is bound to.\n\
             \n\
             [DimTablet]\n\
             # Upstream's allow_list: item ids the tablet collects, one per line.\n\
             allow_list = [\n",
        );
        for id in &self.allow_list {
            text.push_str(&format!("    \"{id}\",\n"));
        }
        text.push_str("]\n");
        text
    }
}

/// The `allow_list` array's entries from the config text, or none when the key is absent (or
/// its value is not an array). The array may span lines; entries are the quoted strings
/// between `[` and `]`, and an entry that is not an item id is skipped.
fn allow_list_value(text: &str) -> Option<Vec<String>> {
    let mut gathered: Option<String> = None;
    for raw in text.lines() {
        let line = strip_comment(raw).trim();
        if let Some(gathered) = gathered.as_mut() {
            match line.split_once(']') {
                Some((inner, _)) => {
                    gathered.push(' ');
                    gathered.push_str(inner);
                    return Some(item_ids(gathered));
                }
                None => {
                    gathered.push(' ');
                    gathered.push_str(line);
                }
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "allow_list" {
            continue;
        }
        let value = value.trim();
        let rest = value.strip_prefix('[')?;
        match rest.split_once(']') {
            Some((inner, _)) => return Some(item_ids(inner)),
            None => gathered = Some(rest.to_owned()),
        }
    }
    None
}

/// `line` without its `#` comment: a `#` inside a quoted string is part of the value.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (index, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..index],
            _ => {}
        }
    }
    line
}

/// The quoted strings of `text` that are item ids.
fn item_ids(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('"') {
        let Some((id, tail)) = after.split_once('"') else {
            break;
        };
        if is_item_id(id) {
            ids.push(id.to_owned());
        }
        rest = tail;
    }
    ids
}

/// Whether `id` is shaped like an item id (`namespace:path`): the check upstream's
/// `ResourceLocation.tryParse` makes of each allow-list entry, spelled with one character
/// class for both halves (ASCII lowercase, digits, `_ - . /`).
fn is_item_id(id: &str) -> bool {
    let Some((namespace, path)) = id.split_once(':') else {
        return false;
    };
    !namespace.is_empty()
        && !path.is_empty()
        && !path.contains(':')
        && namespace.chars().chain(path.chars()).all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.' | '/')
        })
}

/// One click's planned move in the tablet menu. `Pickup`/`Split` take from the clicked
/// slot into the cursor; `Place`/`PlaceOne` put the cursor into it; `Swap` exchanges them;
/// `QuickMove` shift-clicks; `None` leaves the click unanswered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Pickup,
    Split,
    Place,
    PlaceOne,
    Swap,
    QuickMove,
    None,
}

/// The count a swap click moves from the cursor into the clicked slot: the whole carried
/// stack when the slot, emptied by the swap, can hold it; none otherwise, leaving both sides
/// as they were (vanilla swaps only what fits, never a remainder).
#[must_use]
pub fn swap_moved(carried: u32, slot_capacity: u32) -> u32 {
    if carried <= slot_capacity { carried } else { 0 }
}

/// What a click should do, from its button and the state it meets: `carried` and `target` say
/// whether the cursor and the clicked slot hold something, `same` whether they are the same kind.
#[must_use]
pub fn plan_click(shift: bool, right: bool, carried: bool, target: bool, same: bool) -> Click {
    if shift {
        return Click::QuickMove;
    }
    match (carried, target) {
        (false, false) => Click::None,
        (false, true) if right => Click::Split,
        (false, true) => Click::Pickup,
        (true, false) if right => Click::PlaceOne,
        (true, false) => Click::Place,
        (true, true) if right && same => Click::PlaceOne,
        (true, true) if right => Click::None,
        (true, true) if same => Click::Place,
        (true, true) => Click::Swap,
    }
}

/// How a tick's merge went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    /// The store was the truth; the chest took its slots.
    Adopted,
    /// The chest was the only copy of an unknown frequency; it filled the store.
    Bootstrapped,
    /// Slot-wise changes went both ways.
    Merged,
}

/// One chest's tick result.
#[derive(Clone, Debug, PartialEq)]
pub struct Synced<T> {
    pub items: Vec<Option<T>>,
    pub store_changed: bool,
    /// The store refused the channel (a new frequency at [`MAX_CHANNELS`]): nothing
    /// was written, and `items` is the chest's own unchanged copy, kept rather than
    /// overwritten with the store's empty answer. The caller drops its snapshot for
    /// a refused chest, so the copy is re-presented as a bootstrap on a later tick.
    pub refused: bool,
    pub how: Tick,
}

/// Merge one chest's slots with the store. `snapshot` is what the chest held
/// after its previous tick; none on the first tick after it loads, when the
/// store (or, for an unknown frequency that has items, the chest) wins.
pub fn sync<T: Stack>(
    items: &[Option<T>],
    snapshot: Option<&[Option<T>]>,
    store: &mut Store<T>,
    frequency: &Frequency,
) -> Synced<T> {
    let current = pad(items);
    let Some(snapshot) = snapshot else {
        let known = store.contains(frequency);
        if !known && current.iter().any(Option::is_some) {
            let taken = store.set(frequency, current.clone());
            return Synced {
                items: current,
                store_changed: taken,
                // A non-empty write `set` refuses is the cap refusal: an empty one
                // cannot reach here. The chest keeps its copy either way.
                refused: !taken,
                how: Tick::Bootstrapped,
            };
        }
        let stored = store.slots(frequency);
        // An empty, never-visited channel stays unrecorded: materializing its 54 empty slots for
        // every channel a chest is retuned through was the unbounded growth the reviewer found.
        let store_changed = !known && store.set(frequency, stored.clone());
        return Synced {
            items: stored,
            store_changed,
            refused: false,
            how: Tick::Adopted,
        };
    };
    let snapshot = pad(snapshot);
    if !store.admits(frequency) {
        // A new channel at the cap: the store has no entry and can take none, so the
        // merge has nothing to merge against. Keeping the local copy (and reporting
        // the refusal) is the chest twin of slice 4's refused tank fluid: the items
        // stay visible in this chest, unshared and unpersisted in the store, instead
        // of being wiped by the store's empty answer or reported as stored.
        let refused = current.iter().any(Option::is_some);
        return Synced {
            items: current,
            store_changed: false,
            refused,
            how: Tick::Merged,
        };
    }
    let mut stored = store.slots(frequency);
    let mut merged = current.clone();
    let mut changed = false;
    for index in 0..SLOTS {
        if current[index] != snapshot[index] {
            // The chest edited this slot. A same-item edit is applied as a **count delta** on
            // top of the store's value, not as a new absolute value: two chests that each
            // withdraw 32 from one stack of 64 must subtract twice, and two that each insert must
            // add twice. Storing the local absolute value let the second withdrawal land on the
            // first's 32 and resurrect items. A slot whose item changed is a replacement, which
            // is the one case a mirrored slot cannot reconcile.
            let authoritative = merged_slot(
                snapshot[index].as_ref(),
                current[index].as_ref(),
                stored[index].as_ref(),
            );
            // What the chest shows: the store's value, or — when an insert did not fit — the
            // whole local stack, so an item is never destroyed by the merge.
            merged[index] = shown_slot(current[index].as_ref(), authoritative.as_ref());
            if stored[index] != authoritative {
                stored[index] = authoritative;
                changed = true;
            }
        } else if stored[index] != snapshot[index] {
            // Another chest changed it: take theirs.
            merged[index] = stored[index].clone();
        }
    }
    if changed || !store.contains(frequency) {
        store.set(frequency, stored);
        changed = true;
    }
    Synced {
        items: merged,
        store_changed: changed,
        // The channel is admitted here (the refused case returned above), so the
        // `set` below can only decline an empty result, which is a removal.
        refused: false,
        how: Tick::Merged,
    }
}

/// What writing one chest's edit to the store did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChestWrite {
    /// The store's saved value changed.
    pub changed: bool,
    /// The store refused the channel: it knows [`MAX_CHANNELS`] already, so nothing
    /// was written and the edit must not be treated as stored (the chest twin of
    /// `TankWrite`).
    pub refused: bool,
}

/// Write a chest's locally changed slots to the store. The answer says whether the
/// store changed and whether it refused the channel, so a caller never mistakes a
/// refused write for a stored one. Nothing happens without a snapshot: the chest
/// is then not authoritative.
pub fn commit<T: Stack>(
    items: &[Option<T>],
    snapshot: Option<&[Option<T>]>,
    store: &mut Store<T>,
    frequency: &Frequency,
) -> ChestWrite {
    let Some(snapshot) = snapshot else {
        return ChestWrite::default();
    };
    let current = pad(items);
    let snapshot = pad(snapshot);
    let mut stored = store.slots(frequency);
    let mut changed = false;
    for index in 0..SLOTS {
        if current[index] != snapshot[index] {
            // The same count delta as the tick merge: an access between ticks must subtract from
            // the authoritative store, not overwrite it with a copy's absolute value.
            let authoritative = merged_slot(
                snapshot[index].as_ref(),
                current[index].as_ref(),
                stored[index].as_ref(),
            );
            if stored[index] != authoritative {
                stored[index] = authoritative;
                changed = true;
            }
        }
    }
    if changed {
        if used(&stored) > 0 && !store.admits(frequency) {
            // `set` would refuse this new channel at the cap: report the refusal
            // instead of a stored change. An empty result is not a refusal — it
            // removes the entry, as before.
            return ChestWrite {
                changed: false,
                refused: true,
            };
        }
        store.set(frequency, stored);
        return ChestWrite {
            changed: true,
            refused: false,
        };
    }
    ChestWrite::default()
}

/// Re-point a chest at another frequency: commit what it held to the old
/// frequency, then show the new frequency's inventory. Returns the new slots
/// and whether the store changed.
pub fn switch<T: Stack>(
    items: &[Option<T>],
    snapshot: Option<&[Option<T>]>,
    store: &mut Store<T>,
    from: &Frequency,
    to: &Frequency,
) -> (Vec<Option<T>>, bool) {
    if from == to {
        return (store.slots(to), false);
    }
    let changed = commit(items, snapshot, store, from).changed;
    (store.slots(to), changed)
}

// ---------------------------------------------------------------------------
// The dimensional tank's fluid store (slice 2)
// ---------------------------------------------------------------------------

/// A dimensional tank's capacity in millibuckets: upstream's
/// `DimTankStorage.CAPACITY` is 16000, sixteen buckets.
pub const TANK_CAPACITY: i32 = 16_000;

/// What one tank holds: a fluid id and an amount in millibuckets. An amount is
/// always positive; an empty tank is [`Tank::None`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TankFluid {
    pub id: String,
    pub amount: i32,
}

impl TankFluid {
    pub fn new(id: impl Into<String>, amount: i32) -> Self {
        TankFluid {
            id: id.into(),
            amount,
        }
    }

    /// Whether both are the same fluid, whatever the amount.
    #[must_use]
    pub fn same_kind(&self, other: &Self) -> bool {
        self.id == other.id
    }

    /// The same fluid, never past [`TANK_CAPACITY`] and never empty.
    #[must_use]
    pub fn clamped(&self) -> Option<Self> {
        (self.amount > 0).then(|| TankFluid {
            id: self.id.clone(),
            amount: self.amount.min(TANK_CAPACITY),
        })
    }
}

/// One tank's contents: `Some` while it holds fluid.
pub type Tank = Option<TankFluid>;

/// Every frequency's tank, the world's truth beside the chest store.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TankStore {
    tanks: BTreeMap<Frequency, TankFluid>,
    /// Channels this world has known, including ones that now hold nothing. A
    /// drained channel drops its fluid entry, but the marker must survive a save:
    /// otherwise a tank's stale saved copy re-seeds the channel it no longer owns.
    known: BTreeSet<Frequency>,
}

impl TankStore {
    pub fn new() -> Self {
        TankStore::default()
    }

    /// Whether this frequency has a tank entry.
    pub fn contains(&self, frequency: &Frequency) -> bool {
        self.tanks.contains_key(frequency)
    }

    /// Whether this world has ever known this channel, even if it holds nothing
    /// now. A channel that is not known may be bootstrapped from a tank; a known
    /// empty one may not.
    pub fn knows(&self, frequency: &Frequency) -> bool {
        self.known.contains(frequency)
    }

    /// Remember a channel, empty or not; whether the marker was new. Bounded by
    /// [`MAX_CHANNELS`], as a new channel with fluid is.
    pub fn know(&mut self, frequency: &Frequency) -> bool {
        if self.known.contains(frequency) {
            return false;
        }
        if self.known.len() >= MAX_CHANNELS {
            return false;
        }
        self.known.insert(frequency.clone())
    }

    /// The frequency's tank, `None` when it is empty or unknown.
    pub fn get(&self, frequency: &Frequency) -> Tank {
        self.tanks.get(frequency).cloned()
    }

    /// Store a channel's tank; an empty one keeps only its known marker, as the
    /// chest store's empty channel is not retained, and a new channel past
    /// [`MAX_CHANNELS`] is refused. Whether the saved file would change.
    pub fn set(&mut self, frequency: &Frequency, tank: Tank) -> bool {
        let tank = tank.and_then(|fluid| fluid.clamped());
        let Some(tank) = tank else {
            let removed = self.tanks.remove(frequency).is_some();
            let known = self.know(frequency);
            return removed || known;
        };
        if !self.known.contains(frequency) {
            if self.known.len() >= MAX_CHANNELS {
                return false;
            }
            self.known.insert(frequency.clone());
        }
        let changed = self.tanks.get(frequency) != Some(&tank);
        self.tanks.insert(frequency.clone(), tank);
        changed
    }

    /// How many channels this world knows (with fluid or emptied).
    pub fn channels(&self) -> usize {
        self.known.len()
    }

    /// Whether this frequency may hold fluid: a known channel always may, and a new
    /// one while the store is below [`MAX_CHANNELS`]. A new one past the cap cannot
    /// be created, so it has no room either — reporting the whole capacity for it
    /// was the reviewer's lost-bucket case.
    pub fn admits(&self, frequency: &Frequency) -> bool {
        self.known.contains(frequency) || self.known.len() < MAX_CHANNELS
    }

    /// Free millibuckets for `id`: the whole capacity on an empty channel, the
    /// capacity minus what it holds when it holds that fluid, none for another
    /// fluid, and none for a channel the store cannot admit.
    pub fn room(&self, frequency: &Frequency, id: &str) -> i32 {
        match self.tanks.get(frequency) {
            Some(held) if held.id != id => 0,
            Some(held) => TANK_CAPACITY.saturating_sub(held.amount),
            None if !self.admits(frequency) => 0,
            None => TANK_CAPACITY,
        }
    }

    /// Whether the channel holds at least `amount` of `id`.
    pub fn holds(&self, frequency: &Frequency, id: &str, amount: i32) -> bool {
        self.tanks
            .get(frequency)
            .is_some_and(|held| held.id == id && held.amount >= amount)
    }

    /// Put `amount` of `id` into a channel; answers how much the store really took,
    /// which is nothing when it refused the channel.
    pub fn fill(&mut self, frequency: &Frequency, id: &str, amount: i32) -> i32 {
        let free = self.room(frequency, id);
        let taken = amount.min(free);
        if taken <= 0 {
            return 0;
        }
        let held = self.tanks.get(frequency).map_or(0, |held| held.amount);
        let want = TankFluid::new(id, held + taken);
        if self.set(frequency, Some(want)) {
            taken
        } else {
            0
        }
    }

    /// Take `amount` of `id` into a channel only when all of it fits: a fill that
    /// does not fit is refused whole, so a container never gives fluid the
    /// channel cannot take. Answers whether it accepted the whole amount.
    pub fn transfer_in(&mut self, frequency: &Frequency, id: &str, amount: i32) -> bool {
        if amount <= 0 || self.room(frequency, id) < amount {
            return false;
        }
        self.fill(frequency, id, amount) == amount
    }

    /// Take up to `amount` of `id` out of a channel; answers what left.
    pub fn drain(&mut self, frequency: &Frequency, id: &str, amount: i32) -> Tank {
        let held = self.tanks.get(frequency)?;
        if held.id != id {
            return None;
        }
        let taken = amount.min(held.amount);
        if taken <= 0 {
            return None;
        }
        self.set(frequency, Some(TankFluid::new(id, held.amount - taken)));
        Some(TankFluid::new(id, taken))
    }

    /// The tank file's text: a header, one `t <frequency> <fluid> <amount>` line
    /// per channel with fluid, and one `e <frequency>` line for a known channel
    /// that holds nothing.
    pub fn encode(&self) -> String {
        let mut out = String::from("# dimstorage-tanks 2\n");
        for frequency in &self.known {
            match self.tanks.get(frequency) {
                Some(tank) => out.push_str(&format!(
                    "t {} {} {}\n",
                    frequency.text(),
                    tank.id,
                    tank.amount
                )),
                None => out.push_str(&format!("e {}\n", frequency.text())),
            }
        }
        out
    }

    /// Parse the tank file; bad lines are skipped and reported.
    pub fn decode(text: &str) -> (Self, Vec<String>) {
        let mut store = TankStore::new();
        let mut warnings = Vec::new();
        for (number, raw) in text.lines().enumerate() {
            let line = raw.trim_end_matches('\r').trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("e ") {
                let mut parts = rest.split_whitespace();
                let (Some(frequency), None) = (parts.next(), parts.next()) else {
                    warnings.push(format!("line {}: bad tank line {line:?}", number + 1));
                    continue;
                };
                if let Some(frequency) = Frequency::parse(frequency) {
                    store.know(&frequency);
                } else {
                    warnings.push(format!("line {}: bad tank line {line:?}", number + 1));
                }
                continue;
            }
            let Some(rest) = line.strip_prefix("t ") else {
                warnings.push(format!("line {}: unknown line {line:?}", number + 1));
                continue;
            };
            let mut parts = rest.split_whitespace();
            let (Some(frequency), Some(id), Some(amount), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                warnings.push(format!("line {}: bad tank line {line:?}", number + 1));
                continue;
            };
            let (Some(frequency), Ok(amount)) =
                (Frequency::parse(frequency), amount.parse::<i32>())
            else {
                warnings.push(format!("line {}: bad tank line {line:?}", number + 1));
                continue;
            };
            if amount <= 0 {
                warnings.push(format!(
                    "line {}: tank amount {amount} is not positive",
                    number + 1
                ));
                continue;
            }
            store.set(&frequency, Some(TankFluid::new(id, amount)));
        }
        (store, warnings)
    }
}

/// One tank's tick result.
#[derive(Clone, Debug, PartialEq)]
pub struct TankSynced {
    pub tank: Tank,
    pub store_changed: bool,
    pub how: Tick,
}

/// One tank's edit, applied to the store's value: a same-fluid edit is an amount
/// delta on the store's value; a tank whose fluid changed is a replacement, so
/// the local value wins. Both are clamped to [`TANK_CAPACITY`].
#[must_use]
pub fn merged_tank(snapshot: &Tank, local: &Tank, remote: &Tank) -> Tank {
    // An empty snapshot is not a fluid a fill could "replace": a tank that was
    // empty and now holds a bucket is a +1000 delta, exactly as a shared
    // container would have taken it, so two tanks that each empty a bucket into
    // one channel add up. Only a tank that held one fluid and now holds another
    // is a replacement.
    let same_kind = match (snapshot, local) {
        (Some(snapshot), Some(local)) => local.same_kind(snapshot),
        _ => true,
    };
    if !same_kind {
        return local.clone().and_then(|fluid| fluid.clamped());
    }
    if let (Some(theirs), Some(mine)) = (remote, local)
        && !theirs.same_kind(mine)
    {
        // Another tank put a different fluid in at the same time: a tie, and the
        // local edit is the newer value (a tank holds one fluid).
        return local.clone().and_then(|fluid| fluid.clamped());
    }
    // The fluid the channel holds: the local copy's, else what the tank last saw,
    // else the store's — a sibling's fill must keep its id when mirrored here.
    let fluid = local.as_ref().or(snapshot.as_ref()).or(remote.as_ref())?;
    let base = i64::from(remote.as_ref().map_or(0, |remote| remote.amount));
    let delta = i64::from(local.as_ref().map_or(0, |local| local.amount))
        - i64::from(snapshot.as_ref().map_or(0, |snapshot| snapshot.amount));
    let want = (base + delta).clamp(0, i64::from(TANK_CAPACITY)) as i32;
    (want > 0).then(|| TankFluid::new(fluid.id.clone(), want))
}

/// What an edited tank shows: the store's value, unless the tank holds more (a
/// fill that did not fit) — then the local amount, so fluid is never destroyed.
#[must_use]
pub fn shown_tank(local: &Tank, authoritative: &Tank) -> Tank {
    match (local, authoritative) {
        (Some(local), Some(authoritative)) if local.amount > authoritative.amount => {
            Some(local.clone())
        }
        _ => authoritative.clone(),
    }
}

/// Merge one tank's contents with the store: `snapshot` is what it held after its
/// previous tick, none on the first tick after it loads.
pub fn tank_sync(
    local: &Tank,
    snapshot: Option<&Tank>,
    store: &mut TankStore,
    frequency: &Frequency,
) -> TankSynced {
    let Some(snapshot) = snapshot else {
        // A tank with no synced marker (a fresh block, or one saved by 0.2.3): a
        // channel the world has never known may be seeded from the tank's own
        // compound, which recovers a lost store file. A channel it has known —
        // possibly drained to nothing — may not: the tank's copy is stale data,
        // not the channel's balance.
        if !store.knows(frequency) && local.is_some() {
            let store_changed = store.set(frequency, local.clone());
            return TankSynced {
                tank: local.clone(),
                store_changed,
                how: Tick::Bootstrapped,
            };
        }
        let stored = store.get(frequency);
        let store_changed = store.set(frequency, stored.clone()) | store.know(frequency);
        return TankSynced {
            tank: stored,
            store_changed,
            how: Tick::Adopted,
        };
    };
    let stored = store.get(frequency);
    let authoritative = merged_tank(snapshot, local, &stored);
    // A tank that has not edited its copy takes the store's value; only a tank
    // that did edit it may show more than the store holds (a fill that did not
    // fit), so a stale sibling never keeps handing out fluid the store lost.
    let edited = local != snapshot;
    let tank = if edited {
        shown_tank(local, &authoritative)
    } else {
        authoritative.clone()
    };
    // `set` answers whether it took the value: a channel it refuses (a new one past
    // the cap) must not make the store look changed, or every tick would save a
    // store that did not move.
    let store_changed = stored != authoritative && store.set(frequency, authoritative);
    TankSynced {
        tank,
        store_changed,
        how: Tick::Merged,
    }
}

/// How much fluid one tank pushes to one neighbour in one tick with auto-eject on:
/// upstream's `ResourceHandlerUtil.move(…, 100, …)` per side per server tick.
pub const EJECT_PER_TICK: i32 = 100;

/// The amount one eject step attempts to move out of a channel holding `amount`
/// millibuckets: nothing while auto-eject is off, otherwise at most
/// [`EJECT_PER_TICK`] (the neighbour may still take less).
#[must_use]
pub fn tank_eject_amount(amount: i32, enabled: bool) -> i32 {
    if enabled {
        amount.clamp(0, EJECT_PER_TICK)
    } else {
        0
    }
}

/// The comparator strength a tank reports for `amount` millibuckets: upstream's
/// `amount / 1000`, clamped to the comparator's 0..=15 (a full 16,000 mB tank
/// would otherwise read 16, past anything a wire carries).
#[must_use]
pub fn tank_analog_output(amount: i32) -> i32 {
    (amount / 1000).clamp(0, 15)
}

/// The fluid box the tank's in-world renderer draws for `amount` millibuckets,
/// in blocks from the block's lower north-west corner (the shape
/// `BlockEntityDrawContext::fluid_box` takes): upstream `DimTankRenderer`'s
/// inner box, `0.2..=0.8` wide, rising from the shell's floor at `0.1` by 0.85
/// of the tank's share (`(1 - thickness / 2 - thickness) * amount / CAPACITY`
/// with `TANK_THICKNESS` 0.1). None when the tank is empty; the amount is
/// clamped to [`TANK_CAPACITY`], so a tank never draws past its rim.
#[must_use]
pub fn tank_fluid_box(amount: i32) -> Option<[f32; 6]> {
    let kept = amount.clamp(0, TANK_CAPACITY);
    if kept == 0 {
        return None;
    }
    // Upstream DimTankRenderer: TANK_THICKNESS 0.1, the box inset from 0.1 to
    // 0.9 - TANK_THICKNESS, rising from the floor by (1 - thickness / 2 - thickness).
    const THICKNESS: f32 = 0.1;
    let floor = THICKNESS;
    let near = THICKNESS * 2.0;
    let far = 0.9 - THICKNESS;
    let rise = 1.0 - THICKNESS / 2.0 - THICKNESS;
    let top = floor + rise * kept as f32 / TANK_CAPACITY as f32;
    Some([near, floor, near, far, top, far])
}

/// What writing one tank's edit to the store did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TankWrite {
    /// The store's saved value changed.
    pub changed: bool,
    /// The store refused the channel: it knows [`MAX_CHANNELS`] already, so nothing
    /// was written and the value must not be treated as stored.
    pub refused: bool,
}

/// Write a tank's locally changed contents to the store. The answer says whether the
/// store changed and whether it refused the channel, so a caller never mistakes a
/// refused write for a stored value.
pub fn tank_commit(
    local: &Tank,
    snapshot: Option<&Tank>,
    store: &mut TankStore,
    frequency: &Frequency,
) -> TankWrite {
    let Some(snapshot) = snapshot else {
        return TankWrite::default();
    };
    let stored = store.get(frequency);
    let authoritative = merged_tank(snapshot, local, &stored);
    if stored == authoritative {
        return TankWrite::default();
    }
    let changed = store.set(frequency, authoritative);
    TankWrite {
        changed,
        // `set` answers false only for a new channel past the cap: an equal value was
        // answered above, so a false here is a refusal, never "nothing to do".
        refused: !changed,
    }
}

/// Re-point a tank at another frequency: commit what it held to the old one,
/// then show the new one. Answers its contents and whether the store changed.
pub fn tank_switch(
    local: &Tank,
    snapshot: Option<&Tank>,
    store: &mut TankStore,
    from: &Frequency,
    to: &Frequency,
) -> (Tank, bool) {
    if from == to {
        return (store.get(to), false);
    }
    let changed = tank_commit(local, snapshot, store, from).changed;
    (store.get(to), changed)
}

/// One tank's capability transfer: `before` is what its own copy held when the
/// access began, `after` what the game's fluid handler left there. The transfer
/// commits to the channel's one authoritative balance before the caller reports
/// success, and `tank` is what the tank must show afterwards.
#[derive(Clone, Debug, PartialEq)]
pub struct TankTransfer {
    /// What the tank must show: the channel's value after the commit, or — when the
    /// store refused the channel — the tank's own value, so the fluid survives.
    pub tank: Tank,
    /// The channel's authoritative value, which is what the tank's `synced` marker
    /// records: an empty channel stays the marker even when the tank keeps extra fluid.
    pub channel: Tank,
    /// The transfer reached the channel, or the channel was already known.
    pub committed: bool,
    /// The store refused the channel, so nothing was written.
    pub refused: bool,
}

/// Commit a capability transfer to the channel before it is reported as done.
pub fn tank_transfer(
    before: &Tank,
    after: &Tank,
    store: &mut TankStore,
    frequency: &Frequency,
) -> TankTransfer {
    let known = store.know(frequency);
    let write = tank_commit(after, Some(before), store, frequency);
    let channel = store.get(frequency);
    TankTransfer {
        tank: if write.refused {
            after.clone()
        } else {
            channel.clone()
        },
        channel,
        committed: write.changed | known,
        refused: write.refused,
    }
}

/// The tank menu's data slots: the amount, the capacity, the fluid id's length
/// and the id in 16-bit words (two chars each), which the screen reads back.
/// The count mirrors `data/dimstorage/horizon/menu/dim_tank.json`'s `data_slots`.
pub const TANK_MENU_ID_WORDS: usize = 16;
/// How many chars of a fluid id the menu carries: two per word.
pub const TANK_MENU_ID_CHARS: usize = TANK_MENU_ID_WORDS * 2;
/// The tank menu's data slot count: amount, capacity, id length, then the words.
pub const TANK_MENU_DATA_SLOTS: usize = 3 + TANK_MENU_ID_WORDS;

/// What the tank's menu shows of it, as its data slots: `[amount, capacity, id
/// length, id words…]`. A data slot is 16-bit on the wire, so two id chars ride
/// in one word (the low char in the low byte); an empty tank carries no id.
pub fn tank_menu_data(tank: &Tank, capacity: i32) -> Vec<i32> {
    let mut data = vec![0; TANK_MENU_DATA_SLOTS];
    data[0] = tank.as_ref().map_or(0, |fluid| fluid.amount);
    data[1] = capacity;
    if let Some(fluid) = tank {
        let length = pack_text(&mut data[3..], 0, &fluid.id, TANK_MENU_ID_CHARS);
        data[2] = length as i32;
    }
    data
}

/// The text the tank's menu data slots say, which its screen draws:
/// `"1000 / 16000 mB of minecraft:water"`, or `"0 / 16000 mB, empty"`.
pub fn tank_menu_text(data: &[i32]) -> String {
    let amount = data.first().copied().unwrap_or(0);
    let capacity = data.get(1).copied().unwrap_or(0);
    let carried = data
        .get(2)
        .copied()
        .unwrap_or(0)
        .clamp(0, TANK_MENU_ID_CHARS as i32);
    let id = unpack_text(data, 3, carried);
    if amount <= 0 || id.is_empty() {
        format!("{amount} / {capacity} mB, empty")
    } else {
        format!("{amount} / {capacity} mB of {id}")
    }
}

/// The frequency text field of the tank's screen, as upstream's `FrequencyScreen`
/// places its `FrequencyText`: a 64 x 15 box at x 183 (its `width / 2 + 95` less
/// the centered panel's origin), y 98 (its `height / 2 - 12` less 110).
pub const FREQ_FIELD_RECT: [f32; 4] = [183.0, 98.0, 64.0, 15.0];

/// One button of the tank's screen, as upstream's `FrequencyScreen` places them:
/// the owner, change, lock and auto-eject widgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TankButton {
    /// Toggle the frequency's owner between the clicking player and public
    /// (upstream's `swapOwner`).
    Owner,
    /// Retune the tank to the channel typed in the text field (upstream's
    /// `ChangeButton`, which calls `changeFrequency`).
    Change,
    /// Toggle the tank's lock (upstream's `swapLocked`).
    Lock,
    /// Toggle the tank's auto-eject (upstream's `swapAutoEject`).
    AutoEject,
}

impl TankButton {
    /// Every button, in the order the screen draws them.
    pub const ALL: [TankButton; 4] = [
        TankButton::Owner,
        TankButton::Change,
        TankButton::Lock,
        TankButton::AutoEject,
    ];

    /// The menu button id the screen sends to the server for this button. The
    /// change button's real id carries the typed channel ([`change_button_id`]);
    /// this bare id is never sent.
    pub fn id(self) -> i32 {
        match self {
            TankButton::Owner => 0,
            TankButton::Change => 3,
            TankButton::Lock => 1,
            TankButton::AutoEject => 2,
        }
    }

    /// The button an id names, if any.
    pub fn from_id(id: i32) -> Option<TankButton> {
        TankButton::ALL.into_iter().find(|button| button.id() == id)
    }

    /// The button's panel-relative rectangle `[x, y, width, height]`: upstream's
    /// `width / 2 + 95` less the centered panel's origin is x 183, and its
    /// `height / 2 + offset` is y `offset + 110`, each widget 64 x 20.
    pub fn rect(self) -> [f32; 4] {
        let y = match self {
            TankButton::Owner => 57.0,
            TankButton::Change => 117.0,
            TankButton::Lock => 156.0,
            TankButton::AutoEject => 185.0,
        };
        [183.0, y, 64.0, 20.0]
    }

    /// The text drawn on the button from the tank's state.
    pub fn label(self, locked: bool, auto_eject: bool, owner: &str) -> String {
        match self {
            TankButton::Owner if owner.is_empty() => "Owner: public".to_owned(),
            TankButton::Owner => {
                let shown: String = owner.chars().take(8).collect();
                format!("Owner: {shown}")
            }
            TankButton::Change => "Change".to_owned(),
            TankButton::Lock => format!("Lock: {}", if locked { "on" } else { "off" }),
            TankButton::AutoEject => {
                format!("Eject: {}", if auto_eject { "on" } else { "off" })
            }
        }
    }
}

/// Whether `at` is inside `rect` `[x, y, width, height]` (edges inclusive).
pub fn in_rect(at: [f32; 2], rect: [f32; 4]) -> bool {
    let [x, y, width, height] = rect;
    at[0] >= x && at[0] <= x + width && at[1] >= y && at[1] <= y + height
}

/// The button at panel-relative `at`, if any: a left press inside its rectangle.
pub fn tank_button_at(at: [f32; 2], right: bool) -> Option<TankButton> {
    if right {
        return None;
    }
    TankButton::ALL
        .into_iter()
        .find(|button| in_rect(at, button.rect()))
}

/// The channel a typed field text names: upstream's `Math.abs(Integer.parseInt(
/// text))`, or `None` when it is not an integer (the screen then restores the
/// channel it showed, upstream's `catch`).
pub fn typed_channel(text: &str) -> Option<i32> {
    text.trim().parse::<i32>().ok().and_then(i32::checked_abs)
}

/// The menu button id base of the tank screen's change button: the typed channel
/// rides the id, because a menu button is all the pin's screen sends to the
/// server (`MenuButtonContext` has no payload of its own).
pub const CHANGE_ID_BASE: i32 = 1000;

/// The menu button id carrying `channel` from the change button, if it fits.
pub fn change_button_id(channel: i32) -> Option<i32> {
    CHANGE_ID_BASE.checked_add(channel)
}

/// The channel a change button id carries, if it is one.
pub fn change_button_channel(id: i32) -> Option<i32> {
    id.checked_sub(CHANGE_ID_BASE)
        .filter(|channel| *channel >= 0)
}

/// How many chars of the frequency's owner the tank menu carries: two per word.
pub const TANK_MENU_OWNER_WORDS: usize = 16;
/// How many chars of the frequency's owner the tank menu carries.
pub const TANK_MENU_OWNER_CHARS: usize = TANK_MENU_OWNER_WORDS * 2;
/// The tank menu's button state slots after the fluid ones: the channel (two
/// 16-bit words), a flags word (bit 0 locked, bit 1 auto-eject), the owner's
/// length and its words.
pub const TANK_MENU_STATE_SLOTS: usize = 4 + TANK_MENU_OWNER_WORDS;
/// The tank menu's whole data slot count, as `dim_tank.json` declares it.
pub const TANK_MENU_TOTAL_SLOTS: usize = TANK_MENU_DATA_SLOTS + TANK_MENU_STATE_SLOTS;

/// Write an `i32` into two 16-bit menu data words (a data slot is a short).
fn pack_int(data: &mut [i32], at: usize, value: i32) {
    if let Some(slot) = data.get_mut(at) {
        *slot = value & 0xFFFF;
    }
    if let Some(slot) = data.get_mut(at + 1) {
        *slot = (value >> 16) & 0xFFFF;
    }
}

/// Read back an `i32` packed by [`pack_int`].
fn unpack_int(data: &[i32], at: usize) -> i32 {
    let low = data.get(at).copied().unwrap_or(0) & 0xFFFF;
    let high = data.get(at + 1).copied().unwrap_or(0) & 0xFFFF;
    (((high as u32) << 16) | low as u32) as i32
}

/// The tank menu's button state, as the data slots after the fluid ones:
/// `[channel low, channel high, flags, owner length, owner words…]`.
pub fn tank_menu_state_data(
    locked: bool,
    auto_eject: bool,
    owner: Option<&str>,
    channel: i32,
) -> Vec<i32> {
    let mut data = vec![0; TANK_MENU_STATE_SLOTS];
    pack_int(&mut data, 0, channel);
    data[2] = i32::from(u8::from(locked) | (u8::from(auto_eject) << 1));
    let length = pack_text(
        &mut data[4..],
        0,
        owner.unwrap_or(""),
        TANK_MENU_OWNER_CHARS,
    );
    data[3] = length as i32;
    data
}

/// The tank's channel from the tank menu's whole data: the field's shown value.
pub fn tank_menu_channel(data: &[i32]) -> i32 {
    unpack_int(data, TANK_MENU_DATA_SLOTS)
}

/// The tank menu's button flags `(locked, auto_eject)` from the whole data.
pub fn tank_menu_flags(data: &[i32]) -> (bool, bool) {
    let flags = data.get(TANK_MENU_DATA_SLOTS + 2).copied().unwrap_or(0);
    (flags & 1 != 0, flags & 2 != 0)
}

/// The frequency owner's text from the tank menu's whole data.
pub fn tank_menu_owner(data: &[i32]) -> String {
    let length = data
        .get(TANK_MENU_DATA_SLOTS + 3)
        .copied()
        .unwrap_or(0)
        .clamp(0, TANK_MENU_OWNER_CHARS as i32);
    unpack_text(data, TANK_MENU_DATA_SLOTS + 4, length)
}

/// Write `text`'s first `limit` chars into `data` from `first`, two chars per
/// 16-bit word (the low char in the low byte); answers how many were written.
fn pack_text(data: &mut [i32], first: usize, text: &str, limit: usize) -> usize {
    let mut chars: Vec<i32> = Vec::new();
    for c in text.chars().take(limit) {
        chars.push(c as i32 & 0xFF);
    }
    for (word, pair) in chars.chunks(2).enumerate() {
        let high = pair.get(1).copied().unwrap_or(0);
        if let Some(slot) = data.get_mut(first + word) {
            *slot = pair[0] | (high << 8);
        }
    }
    chars.len()
}

/// Read back `length` chars packed by [`pack_text`] from `first`.
fn unpack_text(data: &[i32], first: usize, length: i32) -> String {
    let length = usize::try_from(length).unwrap_or(0);
    let mut bytes = Vec::with_capacity(length);
    for word in 0..length.div_ceil(2) {
        let packed = data.get(first + word).copied().unwrap_or(0);
        bytes.push((packed & 0xFF) as u8);
        bytes.push(((packed >> 8) & 0xFF) as u8);
    }
    bytes.truncate(length);
    String::from_utf8_lossy(&bytes).into_owned()
}

// ---------------------------------------------------------------------------
// The chest's screen (slice 31): its frequency widgets
// ---------------------------------------------------------------------------

/// One button of the chest's screen, as upstream's `FrequencyScreen` places
/// them on `ScreenDimChest`: the owner and lock toggles and the change press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChestButton {
    /// Toggle the frequency's owner between the clicking player and public
    /// (upstream's `OwnerButton`).
    Owner,
    /// Retune the chest to the channel typed in the text field (upstream's
    /// `ChangeButton`, which calls `changeFrequency`).
    Change,
    /// Toggle the chest's lock (upstream's `LockButton`).
    Lock,
}

impl ChestButton {
    /// Every button, in the order the screen draws them.
    pub const ALL: [ChestButton; 3] = [ChestButton::Owner, ChestButton::Change, ChestButton::Lock];

    /// The menu button id the screen sends to the server for this button. The
    /// change button's real id carries the typed channel ([`change_button_id`]);
    /// this bare id is never sent.
    pub fn id(self) -> i32 {
        match self {
            ChestButton::Owner => 0,
            ChestButton::Change => 3,
            ChestButton::Lock => 1,
        }
    }

    /// The button an id names, if any.
    pub fn from_id(id: i32) -> Option<ChestButton> {
        ChestButton::ALL
            .into_iter()
            .find(|button| button.id() == id)
    }

    /// The button's panel-relative rectangle `[x, y, width, height]`: upstream's
    /// `FrequencyScreen` places each 64 x 20 widget at `width / 2 + 95` (x 183
    /// less the centered panel's origin) and `height / 2 + offset` (y
    /// `offset + 110` on the shared 176 x 220 panel).
    pub fn rect(self) -> [f32; 4] {
        let y = match self {
            ChestButton::Owner => 57.0,
            ChestButton::Change => 117.0,
            ChestButton::Lock => 156.0,
        };
        [183.0, y, 64.0, 20.0]
    }

    /// The text drawn on the button from the chest's state.
    pub fn label(self, locked: bool, owner: &str) -> String {
        match self {
            ChestButton::Owner if owner.is_empty() => "Owner: public".to_owned(),
            ChestButton::Owner => {
                let shown: String = owner.chars().take(8).collect();
                format!("Owner: {shown}")
            }
            ChestButton::Change => "Change".to_owned(),
            ChestButton::Lock => format!("Lock: {}", if locked { "on" } else { "off" }),
        }
    }
}

/// The button at panel-relative `at`, if any: a left press inside its rectangle.
pub fn chest_button_at(at: [f32; 2], right: bool) -> Option<ChestButton> {
    if right {
        return None;
    }
    ChestButton::ALL
        .into_iter()
        .find(|button| in_rect(at, button.rect()))
}

/// The chest menu's state slots: the channel (two 16-bit words), a flags word
/// (bit 0 locked), the owner's length and its words.
pub const CHEST_MENU_STATE_SLOTS: usize = 4 + TANK_MENU_OWNER_WORDS;

/// The chest menu's state, as the data slots its screen draws from.
pub fn chest_menu_state_data(locked: bool, owner: Option<&str>, channel: i32) -> Vec<i32> {
    let mut data = vec![0; CHEST_MENU_STATE_SLOTS];
    pack_int(&mut data, 0, channel);
    data[2] = i32::from(u8::from(locked));
    let length = pack_text(
        &mut data[4..],
        0,
        owner.unwrap_or(""),
        TANK_MENU_OWNER_CHARS,
    );
    data[3] = length as i32;
    data
}

/// The chest's lock from the menu's whole data.
pub fn chest_menu_flags(data: &[i32]) -> bool {
    data.get(2).copied().unwrap_or(0) & 1 != 0
}

/// The frequency owner's text from the chest menu's whole data.
pub fn chest_menu_owner(data: &[i32]) -> String {
    let length = data
        .get(3)
        .copied()
        .unwrap_or(0)
        .clamp(0, TANK_MENU_OWNER_CHARS as i32);
    unpack_text(data, 4, length)
}

/// The chest's channel from the chest menu's whole data.
pub fn chest_menu_channel(data: &[i32]) -> i32 {
    unpack_int(data, 0)
}

// ---------------------------------------------------------------------------
// The screen's settings panel (slice 32): upstream's `PanelScreen` toggle
// ---------------------------------------------------------------------------

/// The width the settings strip slides out by: upstream's
/// `PanelScreen.SETTINGS_WIDTH`.
pub const SETTINGS_WIDTH: i32 = 80;

/// How far the strip slides per rendered frame: upstream's `ANIMATION_SPEED`.
const SETTINGS_ANIMATION_SPEED: i32 = 10;

/// The settings toggle's panel-relative rectangle: upstream's 20 x 20 button at
/// `(leftPos + imageWidth, topPos + 16)`. It lies outside the 176-wide panel,
/// and every frequency widget starts at y 57 or below ([`ChestButton::rect`],
/// [`FREQ_FIELD_RECT`]), so a press on the toggle can never be a widget's press.
pub const SETTINGS_BUTTON_RECT: [f32; 4] = [176.0, 16.0, 20.0, 20.0];

/// Where a settings panel is, upstream's `PanelScreen.SettingsState` with its
/// animation counter in the variant: the strip's offset, so "opened at 30 px"
/// cannot be represented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsSlide {
    /// Slid in; the widgets hidden.
    Closed,
    /// Sliding out, this many pixels so far.
    Opening(i32),
    /// Slid out; the widgets shown.
    Opened,
    /// Sliding in, this many pixels still out.
    Closing(i32),
}

/// A frequency screen's settings panel, as upstream's `PanelScreen` keeps it:
/// the toggle state, the strip's animation and the widgets' visibility. The
/// chest's real menu says `isOpen = false`, so its panel starts [`closed`] and
/// the toggle slides the frequency widgets out and back in.
///
/// [`closed`]: SettingsPanel::closed
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsPanel {
    slide: SettingsSlide,
}

impl SettingsPanel {
    /// A panel that starts open: upstream's `drawSettings = true` constructor.
    pub fn opened() -> Self {
        Self {
            slide: SettingsSlide::Opened,
        }
    }

    /// A panel that starts closed: upstream's `drawSettings = false`, which is
    /// what the chest's real menu passes (`DimChestMenu.isOpen`).
    pub fn closed() -> Self {
        Self {
            slide: SettingsSlide::Closed,
        }
    }

    /// A press on the 20 x 20 toggle: opens a closed panel and closes an open
    /// one; a press mid-slide is ignored (upstream's `mouseClicked`).
    pub fn click(&mut self) {
        self.slide = match self.slide {
            SettingsSlide::Closed => SettingsSlide::Opening(0),
            SettingsSlide::Opened => SettingsSlide::Closing(SETTINGS_WIDTH),
            sliding => sliding,
        };
    }

    /// One step of the slide (upstream's `render` advances it per frame; the
    /// chest screen calls this once per client tick, a deterministic pace).
    pub fn frame(&mut self) {
        self.slide = match self.slide {
            SettingsSlide::Opening(done) => {
                let next = done + SETTINGS_ANIMATION_SPEED;
                if next >= SETTINGS_WIDTH {
                    SettingsSlide::Opened
                } else {
                    SettingsSlide::Opening(next)
                }
            }
            SettingsSlide::Closing(done) => {
                let next = done - SETTINGS_ANIMATION_SPEED;
                if next <= 0 {
                    SettingsSlide::Closed
                } else {
                    SettingsSlide::Closing(next)
                }
            }
            settled => settled,
        };
    }

    /// Whether the frequency widgets are drawn and take presses.
    pub fn widgets_visible(&self) -> bool {
        self.slide == SettingsSlide::Opened
    }

    /// How far the settings strip has slid out: its panel-relative draw x is
    /// `96 + offset` (upstream's `leftPos + imageWidth - 80 + animationState`).
    pub fn offset(&self) -> i32 {
        match self.slide {
            SettingsSlide::Closed => 0,
            SettingsSlide::Opening(done) | SettingsSlide::Closing(done) => done,
            SettingsSlide::Opened => SETTINGS_WIDTH,
        }
    }

    /// Whether the toggle draws its left ("close") arrow: the panel is out or on
    /// its way in (upstream's opened and closing branch).
    pub fn shows_close_arrow(&self) -> bool {
        matches!(
            self.slide,
            SettingsSlide::Opened | SettingsSlide::Closing(_)
        )
    }
}

/// What a press on a frequency screen's panel area is, as upstream's
/// `PanelScreen.mouseClicked` sorts it: the settings toggle is checked first
/// and always takes its own press, and a press on a hidden widget reaches
/// nothing (vanilla routes no click to an invisible widget).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelPress {
    /// The press is the settings toggle's: slide the panel.
    Toggle,
    /// The widgets are out: the press may be a widget's.
    Widgets,
    /// The widgets are hidden: the press goes nowhere.
    Ignored,
}

/// Classify a panel-relative press `at` on a frequency screen whose settings
/// panel is `panel`.
pub fn panel_press(panel: &SettingsPanel, at: [f32; 2]) -> PanelPress {
    if in_rect(at, SETTINGS_BUTTON_RECT) {
        PanelPress::Toggle
    } else if panel.widgets_visible() {
        PanelPress::Widgets
    } else {
        PanelPress::Ignored
    }
}

// ---------------------------------------------------------------------------
// The chest's in-world renderer (slice 35): upstream's DimChestRenderer
// ---------------------------------------------------------------------------

/// The chest lid's furthest slide, upstream's `MAX_MOVABLE_POSITION`: half a
/// block, in block units (the renderer translates the movable part by it).
pub const LID_MAX: f32 = 0.5;

/// One tick of the lid's slide, upstream's `OPENING_SPEED` (0.05 of a block).
pub const LID_SPEED: f32 = 0.05;

/// One tick of the lid's slide toward its target: an open chest slides the
/// movable part out to [`LID_MAX`], a closed one slides it back to 0, clamped at
/// both ends (upstream `BlockEntityDimChest.commonTick`).
#[must_use]
pub fn lid_step(slide: f32, open: bool) -> f32 {
    let target = if open { LID_MAX } else { 0.0 };
    if slide < target {
        (slide + LID_SPEED).min(target)
    } else {
        (slide - LID_SPEED).max(target)
    }
}

/// The movable lid's turn about x for a slide `slide` (0..=[`LID_MAX`]), in
/// degrees: a port deviation. Upstream slides the flap under the fixed top
/// plates, which no frame can see (measured: the front and top frames are
/// pixel-identical between open and closed), so the port turns the same flap
/// about its back hinge instead -- 0 closed, -90 degrees fully open, lifting its
/// front edge.
#[must_use]
pub fn lid_degrees(slide: f32) -> f32 {
    -(slide.clamp(0.0, LID_MAX) / LID_MAX) * 90.0
}

/// The chest renderer's turn about y for a block `facing`, in degrees: upstream
/// turns by `360 - rotation * 90`, where `rotation` is the placement yaw's
/// quadrant; the block state's facing names the same quarter, so the chest's
/// front faces the way the block does (north 180, south 0, west 270, east 90; a
/// vertical facing has no horizontal turn).
#[must_use]
pub fn chest_y_rot(facing: &str) -> f32 {
    match facing {
        "north" => 180.0,
        "west" => 270.0,
        "east" => 90.0,
        _ => 0.0,
    }
}

/// Property `key` of a block state text (`id[a=b,c=d]`), none when the state
/// has no such property (the renderer reads `facing` and `open` from it).
#[must_use]
pub fn state_property<'a>(state: &'a str, key: &str) -> Option<&'a str> {
    let properties = state.split_once('[')?.1.strip_suffix(']')?;
    properties.split(',').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == key).then_some(value)
    })
}

/// The chest's status indicator, upstream's three indicator layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indicator {
    /// The frequency is public (upstream's green layer).
    Green,
    /// The frequency has an owner (upstream's blue layer).
    Blue,
    /// The chest is locked (upstream's red layer, checked first).
    Red,
}

/// Which indicator a chest draws: red while it is locked, else blue for an
/// owned frequency, else green (upstream `DimChestRenderer.renderBlock`).
#[must_use]
pub fn indicator(locked: bool, owner: Option<&str>) -> Indicator {
    if locked {
        Indicator::Red
    } else if owner.is_some_and(|owner| !owner.is_empty()) {
        Indicator::Blue
    } else {
        Indicator::Green
    }
}

/// The texture row of an indicator's lamp: upstream `createIndicatorLayer`
/// puts the green lamp on row 0, the blue one two texels down and the red one
/// four, so the row is the lamp's colour.
#[must_use]
pub fn indicator_row(indicator: Indicator) -> i32 {
    match indicator {
        Indicator::Green => 0,
        Indicator::Blue => 2,
        Indicator::Red => 4,
    }
}

/// `items` padded or cut to `SLOTS`.
fn pad<T: Clone>(items: &[Option<T>]) -> Vec<Option<T>> {
    let mut out = items.to_vec();
    out.resize(SLOTS, None);
    out.truncate(SLOTS);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for the game's item stack.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct It {
        id: &'static str,
        count: u32,
    }

    impl Slot for It {
        fn encode(&self) -> String {
            format!("{}:{}", self.id, self.count)
        }

        fn decode(text: &str) -> Option<Self> {
            let (id, count) = text.split_once(':')?;
            Some(It {
                id: Box::leak(id.to_owned().into_boxed_str()),
                count: count.parse().ok()?,
            })
        }
    }

    impl Stack for It {
        fn count(&self) -> u32 {
            self.count
        }

        fn with_count(&self, count: u32) -> Self {
            It { id: self.id, count }
        }

        fn same_kind(&self, other: &Self) -> bool {
            self.id == other.id
        }
    }

    fn it(id: &'static str, count: u32) -> It {
        It { id, count }
    }

    fn empty_slots() -> Vec<Option<It>> {
        vec![None; SLOTS]
    }

    fn stacks(entries: &[(usize, u32)]) -> Vec<Option<It>> {
        let mut slots = empty_slots();
        for &(index, count) in entries {
            slots[index] = Some(it("diamond", count));
        }
        slots
    }

    #[test]
    fn an_empty_channel_is_not_retained() {
        // Visiting a channel with an empty chest must not materialize a permanent 54-slot entry:
        // arbitrary signed channel ids plus a public retune command made that unbounded.
        let mut store = Store::new();
        store.set(&Frequency::public(9), empty_slots());
        assert!(!store.contains(&Frequency::public(9)));
        store.set(&Frequency::public(9), stacks(&[(0, 5)]));
        assert!(store.contains(&Frequency::public(9)));
        // Taking the last item leaves nothing to remember, so the entry goes too.
        assert_eq!(
            store.withdraw(&Frequency::public(9), 0, 5),
            Some(it("diamond", 5))
        );
        assert!(
            !store.contains(&Frequency::public(9)),
            "an emptied channel is dropped, not kept as 54 empty slots"
        );
    }

    #[test]
    fn the_store_refuses_more_channels_than_its_cap() {
        let mut store = Store::new();
        for channel in 0..MAX_CHANNELS {
            let channel = i32::try_from(channel).expect("the cap fits an i32");
            assert!(store.set(&Frequency::public(channel), stacks(&[(0, 1)])));
        }
        let one_too_many = i32::try_from(MAX_CHANNELS).expect("the cap fits an i32");
        assert!(
            !store.set(&Frequency::public(one_too_many), stacks(&[(0, 1)])),
            "a full store refuses a new channel instead of growing without bound"
        );
        assert_eq!(store.channels(), MAX_CHANNELS);
        // An existing channel still accepts items.
        assert!(store.set(&Frequency::public(0), stacks(&[(0, 2)])));
    }

    /// A store holding exactly [`MAX_CHANNELS`] one-item channels (public 0..MAX).
    fn store_at_the_cap() -> Store<It> {
        let mut store = Store::new();
        for channel in 0..MAX_CHANNELS {
            let channel = i32::try_from(channel).expect("the cap fits an i32");
            assert!(store.set(&Frequency::public(channel), stacks(&[(0, 1)])));
        }
        store
    }

    #[test]
    fn a_deposit_into_a_channel_the_store_cannot_admit_takes_nothing() {
        // The chest-side twin of the tank's 0.2.5 case: a deposit into a new frequency
        // at the cap must report the whole stack left over, not 0 taken, because `set`
        // refuses the channel and nothing lands in the store.
        let mut store = store_at_the_cap();
        let new_channel =
            Frequency::public(i32::try_from(MAX_CHANNELS).expect("the cap fits an i32"));
        let left = store.deposit(&new_channel, &it("diamond", 5), MAX_STACK);
        assert_eq!(left, 5, "a refused deposit takes nothing from the hand");
        assert!(!store.contains(&new_channel));
        assert_eq!(store.channels(), MAX_CHANNELS);
    }

    #[test]
    fn a_chest_on_a_channel_the_store_cannot_admit_keeps_its_items() {
        // A chest retuned to a new frequency at the cap bootstraps nothing into the
        // store, but its own copy must survive the next tick: the store's empty answer
        // is not an adoption. Once a slot frees, the same copy is taken.
        let mut store = store_at_the_cap();
        let new_channel =
            Frequency::public(i32::try_from(MAX_CHANNELS).expect("the cap fits an i32"));
        let mut chest = empty_slots();
        chest[0] = Some(it("diamond", 3));
        let first = sync(&chest, None, &mut store, &new_channel);
        assert_eq!(first.items, chest, "the chest keeps showing its own stack");
        assert!(
            !first.store_changed && first.refused,
            "a bootstrap the store refused is not a stored change: {first:?}"
        );
        assert!(!store.contains(&new_channel));
        let second = sync(&first.items, Some(&first.items), &mut store, &new_channel);
        assert_eq!(
            second.items, chest,
            "the next tick must not wipe a copy the store never took"
        );
        assert!(!second.store_changed && second.refused);
        // Free one channel: the kept copy now lands. A refused copy is re-presented
        // with no snapshot (the support layer drops the snapshot of a refused sync),
        // because a snapshot equal to the store's empty answer would read as a sibling
        // having emptied the channel.
        store.set(&Frequency::public(0), empty_slots());
        assert_eq!(store.channels(), MAX_CHANNELS - 1);
        let third = sync(&second.items, None, &mut store, &new_channel);
        assert!(!third.refused && third.store_changed);
        assert_eq!(third.items, chest);
        assert_eq!(store.slots(&new_channel), chest);
    }

    #[test]
    fn a_commit_to_a_channel_the_store_cannot_admit_reports_nothing_stored() {
        // `commit` (the point-of-access write) must not report a change the store
        // refused, and a known channel at the cap still commits.
        let mut store = store_at_the_cap();
        let new_channel =
            Frequency::public(i32::try_from(MAX_CHANNELS).expect("the cap fits an i32"));
        let snapshot = empty_slots();
        let mut chest = empty_slots();
        chest[0] = Some(it("diamond", 2));
        let write = commit(&chest, Some(&snapshot), &mut store, &new_channel);
        assert!(
            !write.changed && write.refused,
            "a refused commit is not reported as stored: {write:?}"
        );
        assert!(!store.contains(&new_channel));
        let known = Frequency::public(0);
        let known_snapshot = stacks(&[(0, 1)]);
        let mut known_chest = empty_slots();
        known_chest[0] = Some(it("diamond", 2));
        assert!(commit(&known_chest, Some(&known_snapshot), &mut store, &known).changed);
        assert_eq!(store.slots(&known)[0], Some(it("diamond", 2)));
    }

    #[test]
    fn two_chests_each_withdraw_from_one_shared_stack() {
        // Both chests mirror a stack of 64 and each loses 32 before its next sync. Both
        // withdrawals are real (the players hold them), so the store must go 64 -> 32 -> 0
        // instead of storing one chest's absolute value twice.
        let mut store = Store::new();
        store.set(&Frequency::DEFAULT, stacks(&[(0, 64)]));
        let snapshot = stacks(&[(0, 64)]);
        let first = sync(
            &stacks(&[(0, 32)]),
            Some(&snapshot),
            &mut store,
            &Frequency::DEFAULT,
        );
        assert_eq!(first.items[0], Some(it("diamond", 32)));
        assert_eq!(store.slots(&Frequency::DEFAULT)[0], Some(it("diamond", 32)));
        let second = sync(
            &stacks(&[(0, 32)]),
            Some(&snapshot),
            &mut store,
            &Frequency::DEFAULT,
        );
        assert_eq!(
            store.slots(&Frequency::DEFAULT)[0],
            None,
            "the second withdrawal subtracts what the first left"
        );
        assert_eq!(second.items[0], None);
    }

    #[test]
    fn two_chests_each_insert_into_one_shared_stack() {
        let mut store = Store::new();
        store.set(&Frequency::DEFAULT, stacks(&[(0, 10)]));
        let snapshot = stacks(&[(0, 10)]);
        let _first = sync(
            &stacks(&[(0, 30)]),
            Some(&snapshot),
            &mut store,
            &Frequency::DEFAULT,
        );
        let second = sync(
            &stacks(&[(0, 30)]),
            Some(&snapshot),
            &mut store,
            &Frequency::DEFAULT,
        );
        assert_eq!(
            store.slots(&Frequency::DEFAULT)[0],
            Some(it("diamond", 50)),
            "both insertions add: 10 + 20 + 20"
        );
        assert_eq!(second.items[0], Some(it("diamond", 50)));
    }

    #[test]
    fn a_sibling_that_has_not_changed_adopts_the_committed_withdrawal() {
        // The chest's inventory is a copy of the channel; a sibling keeps its copy between ticks.
        // The fix commits an access to the store at once and pushes the store's slots into every
        // loaded sibling, so this is what a sibling's next merge must see: the committed value,
        // never the stale stack it still held.
        let mut store = Store::new();
        store.set(&Frequency::DEFAULT, stacks(&[(0, 64)]));
        let before = stacks(&[(0, 64)]);
        // A player empties the first chest: its access commits the delta at once.
        assert!(
            commit(
                &empty_slots(),
                Some(&before),
                &mut store,
                &Frequency::DEFAULT
            )
            .changed
        );
        assert_eq!(store.slots(&Frequency::DEFAULT)[0], None);
        // The sibling's copy still reads 64; its merge shows the store, so it can hand out nothing.
        let sibling = sync(&before, Some(&before), &mut store, &Frequency::DEFAULT);
        assert_eq!(sibling.items[0], None);
        assert_eq!(
            store.slots(&Frequency::DEFAULT)[0],
            None,
            "the store is unchanged by a sibling that has nothing of its own to commit"
        );
    }

    #[test]
    fn only_an_operator_or_a_nearby_player_uses_a_channel_command() {
        let pos = [10, 64, 10];
        assert!(may_read(true, Some([500.0, 64.0, 500.0]), pos));
        assert!(may_read(false, Some([13.0, 64.5, 10.5]), pos));
        assert!(!may_read(false, Some([10.5, 64.5, 17.0]), pos));
        assert!(!may_read(false, None, pos));
        assert!(may_read(false, Some([10.5 + READ_REACH, 64.5, 10.5]), pos));
        // A withdrawal also needs someone who can hold the items.
        assert!(!take_allowed(false, 0, 1), "a spectator receives nothing");
        assert!(take_allowed(true, 0, 1));
    }

    #[test]
    fn default_frequency_is_public_channel_one() {
        assert_eq!(Frequency::DEFAULT, Frequency::public(1));
        assert_eq!(Frequency::DEFAULT.text(), "public,1");
        assert_eq!(Frequency::DEFAULT.label(), "public / 1");
    }

    #[test]
    fn frequency_text_round_trips() {
        let public = Frequency::public(7);
        assert_eq!(Frequency::parse(&public.text()), Some(public));

        let owned = Frequency::new(Some("3e1f".to_owned()), 12);
        assert_eq!(Frequency::parse(&owned.text()), Some(owned));
        assert_eq!(Frequency::parse("owner-without-channel"), None);
        assert_eq!(Frequency::parse("public,nope"), None);
    }

    #[test]
    fn retuning_a_frequency_keeps_its_owner() {
        let owned = Frequency::new(Some("3e1f".to_owned()), 1);
        assert_eq!(
            owned.retuned(2),
            Frequency::new(Some("3e1f".to_owned()), 2),
            "a channel change must not make an owned frequency public"
        );
        assert_eq!(Frequency::public(1).retuned(2), Frequency::public(2));
    }

    #[test]
    fn owning_a_frequency_keeps_its_channel() {
        assert_eq!(
            Frequency::public(7).owned(Some("3e1f".to_owned())),
            Frequency::new(Some("3e1f".to_owned()), 7)
        );
        assert_eq!(
            Frequency::new(Some("3e1f".to_owned()), 8).owned(None),
            Frequency::public(8),
            "clearing the owner keeps the channel"
        );
    }

    #[test]
    fn only_an_operator_or_the_owner_manages_a_frequency() {
        let public = Frequency::public(1);
        let mine = Frequency::new(Some("mine".to_owned()), 1);
        let theirs = Frequency::new(Some("theirs".to_owned()), 1);
        assert!(
            may_manage(false, Some("mine"), &public),
            "anyone may set up a public frequency"
        );
        assert!(may_manage(false, Some("mine"), &mine));
        assert!(
            !may_manage(false, Some("mine"), &theirs),
            "a player may not retune or take another player's frequency"
        );
        assert!(!may_manage(false, None, &theirs));
        assert!(
            may_manage(true, None, &theirs),
            "an operator may reassign any frequency"
        );
    }

    #[test]
    fn only_the_owner_or_a_creative_player_breaks_a_frequency() {
        let public = Frequency::public(1);
        let mine = Frequency::new(Some("mine".to_owned()), 1);
        let theirs = Frequency::new(Some("theirs".to_owned()), 1);
        assert!(may_break(false, Some("mine"), &public));
        assert!(may_break(false, Some("mine"), &mine));
        assert!(
            !may_break(false, Some("mine"), &theirs),
            "another player's frequency refuses the break (the block stays)"
        );
        assert!(!may_break(false, None, &theirs));
        assert!(
            may_break(true, Some("mine"), &theirs),
            "creative breaks any frequency, as upstream's isCreative exception"
        );
    }

    #[test]
    fn another_players_frequency_refuses_the_menu() {
        let public = Frequency::public(1);
        let mine = Frequency::new(Some("mine".to_owned()), 1);
        let theirs = Frequency::new(Some("theirs".to_owned()), 1);
        assert!(
            may_open_menu(Some("mine"), &public),
            "a public frequency opens for anyone"
        );
        assert!(
            may_open_menu(Some("mine"), &mine),
            "the owner opens their own frequency"
        );
        assert!(
            !may_open_menu(Some("mine"), &theirs),
            "another player's frequency refuses the menu (upstream's canAccess)"
        );
        assert!(
            !may_open_menu(None, &theirs),
            "no player identity opens nothing of another's"
        );
    }

    #[test]
    fn a_locked_chest_refuses_its_menu_but_a_locked_tank_keeps_it() {
        let public = Frequency::public(1);
        let mine = Frequency::new(Some("mine".to_owned()), 1);
        let theirs = Frequency::new(Some("theirs".to_owned()), 1);
        assert_eq!(
            menu_refusal(Some("mine"), &public, false, MenuBlock::Chest),
            None,
            "an unlocked chest opens for anyone"
        );
        assert_eq!(
            menu_refusal(Some("mine"), &public, true, MenuBlock::Chest),
            Some(MenuRefusal::Locked),
            "a locked chest refuses its menu, even to its owner"
        );
        assert_eq!(
            menu_refusal(Some("mine"), &public, true, MenuBlock::Tank),
            None,
            "a locked tank keeps its screen: its lock button lives on it"
        );
        assert_eq!(
            menu_refusal(Some("mine"), &theirs, true, MenuBlock::Chest),
            Some(MenuRefusal::Foreign),
            "another player's frequency is refused before the lock"
        );
        assert_eq!(
            menu_refusal(Some("mine"), &mine, true, MenuBlock::Chest),
            Some(MenuRefusal::Locked),
            "the owner's own locked chest is locked too"
        );
        assert_eq!(
            menu_refusal(None, &theirs, false, MenuBlock::Chest),
            Some(MenuRefusal::Foreign),
            "no player identity opens nothing of another's"
        );
    }

    #[test]
    fn a_locked_tank_moves_nothing_until_it_is_unlocked() {
        assert!(may_transfer(false), "an unlocked tank takes the bucket");
        assert!(
            !may_transfer(true),
            "a locked tank refuses every transfer, whoever clicks"
        );
    }

    #[test]
    fn an_empty_bucket_on_a_waterlogged_tank_takes_its_water_before_the_channel() {
        // Upstream's DimTank is a SimpleWaterloggedBlock: the water its state holds is
        // the block's own, so an empty bucket takes it first; any other held item, and
        // any tank that is not waterlogged, goes to the channel through the handler.
        assert_eq!(
            tank_bucket_source(true, Some("minecraft:bucket")),
            BucketSource::Waterlogged,
            "an empty bucket on a waterlogged tank takes the state's water"
        );
        assert_eq!(
            tank_bucket_source(true, Some("minecraft:water_bucket")),
            BucketSource::Channel,
            "a full bucket is the channel's business"
        );
        assert_eq!(
            tank_bucket_source(false, Some("minecraft:bucket")),
            BucketSource::Channel,
            "a dry tank has no state water, so the channel gets the empty bucket"
        );
        assert_eq!(
            tank_bucket_source(true, None),
            BucketSource::Channel,
            "an empty hand takes no state water"
        );
    }

    #[test]
    fn deposit_tops_up_then_uses_empty_slots() {
        let mut slots = empty_slots();
        let left = deposit(&mut slots, &it("diamond", 70), MAX_STACK);
        assert_eq!(left, 0);
        assert_eq!(slots[0], Some(it("diamond", 64)));
        assert_eq!(slots[1], Some(it("diamond", 6)));
        assert!(slots[2..].iter().all(Option::is_none));
    }

    #[test]
    fn deposit_returns_what_does_not_fit() {
        let mut slots = empty_slots();
        for slot in &mut slots {
            *slot = Some(it("stone", 64));
        }
        assert_eq!(deposit(&mut slots, &it("stone", 5), MAX_STACK), 5);
        assert_eq!(used(&slots), SLOTS);
    }

    #[test]
    fn capacity_is_54_slots() {
        assert_eq!(SLOTS, 54);
        let mut slots = empty_slots();
        let left = deposit(
            &mut slots,
            &it("cobblestone", SLOTS as u32 * MAX_STACK + 1),
            MAX_STACK,
        );
        assert_eq!(left, 1);
        assert_eq!(used(&slots), SLOTS);
        assert!(
            slots
                .iter()
                .all(|slot| slot.as_ref().is_some_and(|s| s.count == 64))
        );
    }

    #[test]
    fn withdraw_splits_a_stack() {
        let mut slots = empty_slots();
        slots[3] = Some(it("diamond", 10));
        assert_eq!(withdraw(&mut slots, 3, 4), Some(it("diamond", 4)));
        assert_eq!(slots[3], Some(it("diamond", 6)));
    }

    #[test]
    fn withdraw_empties_a_slot() {
        let mut slots = empty_slots();
        slots[3] = Some(it("diamond", 2));
        assert_eq!(withdraw(&mut slots, 3, 9), Some(it("diamond", 2)));
        assert_eq!(slots[3], None);
    }

    #[test]
    fn withdraw_refuses_empty_and_bad_slots() {
        let mut slots = empty_slots();
        assert_eq!(withdraw(&mut slots, 0, 1), None);
        assert_eq!(withdraw(&mut slots, SLOTS, 1), None);
        slots[0] = Some(it("diamond", 2));
        assert_eq!(withdraw(&mut slots, 0, 0), None);
        assert_eq!(slots[0], Some(it("diamond", 2)));
    }

    #[test]
    fn store_is_keyed_by_frequency() {
        let mut store = Store::new();
        store.deposit(&Frequency::public(1), &it("diamond", 3), MAX_STACK);
        assert_eq!(store.count(&Frequency::public(1)), 1);
        assert_eq!(store.slots(&Frequency::public(2)), empty_slots());
        assert_eq!(store.withdraw(&Frequency::public(2), 0, 1), None);
    }

    #[test]
    fn first_sync_adopts_the_store() {
        let frequency = Frequency::public(1);
        let mut store = Store::new();
        let mut stored = empty_slots();
        stored[0] = Some(it("diamond", 5));
        store.set(&frequency, stored.clone());

        let synced = sync(&empty_slots(), None, &mut store, &frequency);
        assert_eq!(synced.how, Tick::Adopted);
        assert_eq!(synced.items, stored);
        assert!(!synced.store_changed);
    }

    #[test]
    fn unknown_frequency_bootstraps_from_the_chest() {
        let frequency = Frequency::public(1);
        let mut store = Store::new();
        let mut chest = empty_slots();
        chest[2] = Some(it("emerald", 3));

        let synced = sync(&chest, None, &mut store, &frequency);
        assert_eq!(synced.how, Tick::Bootstrapped);
        assert_eq!(synced.items, chest);
        assert!(synced.store_changed);
        assert_eq!(store.slots(&frequency), chest);
    }

    #[test]
    fn local_change_is_written_and_remote_change_adopted() {
        let frequency = Frequency::public(1);
        let mut store = Store::new();
        let old = empty_slots();
        store.set(&frequency, old.clone());

        let mut chest = old.clone();
        chest[0] = Some(it("diamond", 2));
        let synced = sync(&chest, Some(&old), &mut store, &frequency);
        assert_eq!(synced.items, chest);
        assert!(synced.store_changed);
        assert_eq!(store.slots(&frequency)[0], Some(it("diamond", 2)));

        let mut remote = chest.clone();
        remote[1] = Some(it("gold", 4));
        store.set(&frequency, remote.clone());
        let synced = sync(&chest, Some(&chest), &mut store, &frequency);
        assert_eq!(synced.items[1], Some(it("gold", 4)));
        assert_eq!(synced.items[0], Some(it("diamond", 2)));
    }

    #[test]
    fn a_slot_changed_on_both_sides_keeps_the_chest() {
        let frequency = Frequency::public(1);
        let old = empty_slots();
        let mut chest = old.clone();
        chest[0] = Some(it("diamond", 2));
        let mut stored = old.clone();
        stored[0] = Some(it("diamond", 7));
        let mut store = Store::new();
        store.set(&frequency, stored);

        let synced = sync(&chest, Some(&old), &mut store, &frequency);
        assert_eq!(synced.items[0], Some(it("diamond", 2)));
        assert_eq!(store.slots(&frequency)[0], Some(it("diamond", 2)));
    }

    #[test]
    fn commit_writes_local_changes_only() {
        let frequency = Frequency::public(1);
        let old = empty_slots();
        let mut store = Store::new();
        store.set(&frequency, old.clone());
        let mut chest = old.clone();
        chest[4] = Some(it("coal", 9));

        assert!(commit(&chest, Some(&old), &mut store, &frequency).changed);
        assert_eq!(store.slots(&frequency)[4], Some(it("coal", 9)));
        assert!(!commit(&chest, None, &mut store, &frequency).changed);
    }

    #[test]
    fn switch_commits_the_old_frequency() {
        let old = Frequency::public(1);
        let new = Frequency::public(2);
        let snapshot = empty_slots();
        let mut chest = empty_slots();
        chest[0] = Some(it("diamond", 3));
        let mut store = Store::new();
        store.set(&old, snapshot.clone());
        let mut other = empty_slots();
        other[1] = Some(it("emerald", 2));
        store.set(&new, other.clone());

        let (items, changed) = switch(&chest, Some(&snapshot), &mut store, &old, &new);
        assert!(changed);
        assert_eq!(store.slots(&old)[0], Some(it("diamond", 3)));
        assert_eq!(items, other);
    }

    #[test]
    fn store_text_round_trips_and_reports_bad_lines() {
        let mut store = Store::new();
        let mut slots = empty_slots();
        slots[0] = Some(it("diamond", 5));
        slots[53] = Some(it("emerald", 1));
        store.set(&Frequency::public(1), slots.clone());
        let text = store.encode();
        let (decoded, warnings) = Store::<It>::decode(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(decoded.slots(&Frequency::public(1)), slots);

        let (decoded, warnings) = Store::<It>::decode(
            "# dimstorage 1\nf public,1\ni 0 diamond:2\ni 99 diamond:1\nnonsense\n",
        );
        assert_eq!(
            decoded.slots(&Frequency::public(1))[0],
            Some(it("diamond", 2))
        );
        assert_eq!(warnings.len(), 2);
    }

    // -- the tank (slice 2) ------------------------------------------------

    fn water(amount: i32) -> Tank {
        Some(TankFluid::new("minecraft:water", amount))
    }

    fn lava(amount: i32) -> Tank {
        Some(TankFluid::new("minecraft:lava", amount))
    }

    #[test]
    fn a_tank_channel_holds_at_most_sixteen_buckets() {
        // Upstream's DimTankStorage.CAPACITY is 16000 mB. A fill past it takes only
        // what is free, and a different fluid never mixes into a full tank.
        let mut store = TankStore::new();
        assert_eq!(
            store.fill(&Frequency::public(1), "minecraft:water", 17_000),
            TANK_CAPACITY
        );
        assert_eq!(store.get(&Frequency::public(1)), water(TANK_CAPACITY));
        assert_eq!(
            store.fill(&Frequency::public(1), "minecraft:lava", 1_000),
            0
        );
        assert_eq!(store.get(&Frequency::public(1)), water(TANK_CAPACITY));
    }

    #[test]
    fn two_tanks_each_fill_a_bucket_into_one_shared_tank() {
        // Two loaded tanks of one channel each empty a water bucket before their
        // next tick. Both fills are real, so the store must go 0 -> 1000 -> 2000
        // instead of storing one tank's absolute amount twice.
        let mut store = TankStore::new();
        let empty: Tank = None;
        let snapshot = empty.clone();
        let first = tank_sync(
            &water(1000),
            Some(&snapshot),
            &mut store,
            &Frequency::DEFAULT,
        );
        assert_eq!(first.tank, water(1000));
        assert!(first.store_changed);
        let second = tank_sync(
            &water(1000),
            Some(&snapshot),
            &mut store,
            &Frequency::DEFAULT,
        );
        assert_eq!(
            store.get(&Frequency::DEFAULT),
            water(2000),
            "both bucket fills add: 1000 + 1000"
        );
        assert_eq!(second.tank, water(2000));
    }

    #[test]
    fn an_untouched_sibling_adopts_the_channels_fluid_with_its_id() {
        // A tank that has never held anything shows the channel's fluid, taken
        // from the store: its id comes with it, never an empty string (the e2e
        // read "1000 / 16000 mB of " when the mirroring tank built the value
        // from its own empty copy).
        let mut store = TankStore::new();
        store.fill(&Frequency::DEFAULT, "minecraft:water", 1000);
        let empty: Tank = None;
        let snapshot = empty.clone();
        let synced = tank_sync(&empty, Some(&snapshot), &mut store, &Frequency::DEFAULT);
        assert_eq!(synced.tank, water(1000));
        assert!(!synced.store_changed);
    }

    #[test]
    fn a_tank_that_has_not_changed_adopts_a_sibling_drain() {
        // A sibling empties a bucket from the channel between this tank's ticks; its
        // mirrored copy still reads the old amount but must show the store's.
        let mut store = TankStore::new();
        store.fill(&Frequency::DEFAULT, "minecraft:water", 2000);
        let snapshot = water(2000);
        assert_eq!(
            store.drain(&Frequency::DEFAULT, "minecraft:water", 1000),
            water(1000)
        );
        let synced = tank_sync(
            &water(2000),
            Some(&snapshot),
            &mut store,
            &Frequency::DEFAULT,
        );
        assert_eq!(synced.tank, water(1000));
        assert!(!synced.store_changed);
    }

    #[test]
    fn a_tank_holding_another_fluid_replaces_rather_than_adds() {
        // A tank whose fluid changed is a replacement: lava in a water channel is
        // never summed with the water it replaced.
        let mut store = TankStore::new();
        store.fill(&Frequency::DEFAULT, "minecraft:water", 2000);
        let snapshot = water(2000);
        let synced = tank_sync(
            &lava(1000),
            Some(&snapshot),
            &mut store,
            &Frequency::DEFAULT,
        );
        assert_eq!(synced.tank, lava(1000));
        assert_eq!(store.get(&Frequency::DEFAULT), lava(1000));
    }

    #[test]
    fn draining_more_than_a_tank_holds_takes_what_it_has() {
        let mut store = TankStore::new();
        store.fill(&Frequency::public(3), "minecraft:water", 500);
        assert_eq!(
            store.drain(&Frequency::public(3), "minecraft:water", 1000),
            water(500)
        );
        assert_eq!(store.get(&Frequency::public(3)), None);
        assert!(
            !store.contains(&Frequency::public(3)),
            "an emptied tank channel is dropped, not kept as 0 mB"
        );
        assert_eq!(
            store.drain(&Frequency::public(3), "minecraft:water", 1),
            None
        );
    }

    #[test]
    fn an_empty_tank_channel_is_not_retained() {
        let mut store = TankStore::new();
        store.set(&Frequency::public(9), None);
        assert!(!store.contains(&Frequency::public(9)));
        store.set(&Frequency::public(9), water(1));
        assert!(store.contains(&Frequency::public(9)));
        store.set(
            &Frequency::public(9),
            Some(TankFluid::new("minecraft:water", 0)),
        );
        assert!(
            !store.contains(&Frequency::public(9)),
            "a zero amount is an empty tank, not an entry"
        );
    }

    #[test]
    fn the_tank_store_refuses_more_channels_than_its_cap() {
        let mut store = TankStore::new();
        for channel in 0..MAX_CHANNELS {
            let channel = i32::try_from(channel).expect("the cap fits an i32");
            assert!(store.set(&Frequency::public(channel), water(1)));
        }
        let one_too_many = i32::try_from(MAX_CHANNELS).expect("the cap fits an i32");
        assert!(!store.set(&Frequency::public(one_too_many), water(1)));
        assert_eq!(store.channels(), MAX_CHANNELS);
    }

    #[test]
    fn the_tank_store_text_round_trips_and_reports_bad_lines() {
        let mut store = TankStore::new();
        store.fill(&Frequency::public(1), "minecraft:water", 3000);
        store.fill(&Frequency::public(2), "minecraft:lava", 1000);
        let text = store.encode();
        assert!(text.contains("t public,1 minecraft:water 3000"), "{text}");
        let (decoded, warnings) = TankStore::decode(&text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(decoded.get(&Frequency::public(1)), water(3000));
        assert_eq!(decoded.get(&Frequency::public(2)), lava(1000));

        let (decoded, warnings) =
            TankStore::decode("# dimstorage-tanks 1\nt public,1 minecraft:water 500\nt bogus\n");
        assert_eq!(decoded.get(&Frequency::public(1)), water(500));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }

    #[test]
    fn switching_a_tank_commits_the_old_channel() {
        let old = Frequency::public(1);
        let new = Frequency::public(2);
        let mut store = TankStore::new();
        store.fill(&new, "minecraft:lava", 500);
        let snapshot: Tank = None;
        let (tank, changed) = tank_switch(&lava(2000), Some(&snapshot), &mut store, &old, &new);
        assert!(changed);
        assert_eq!(store.get(&old), lava(2000));
        assert_eq!(tank, lava(500));
    }

    // -- the reviewer's four tank-transfer cases (0.2.4) --------------------

    #[test]
    fn a_transfer_through_one_tank_is_in_the_channel_before_its_sibling_reads_it() {
        // Two tanks of one channel both mirror 16,000. The first drains a bucket
        // through its own copy; its sibling is read before either tank's next
        // tick. The bucket that came out is real, so the channel must already
        // hold 15,000; a channel that still says 16,000 serves the same fluid
        // twice.
        let mut store = TankStore::new();
        store.fill(&Frequency::DEFAULT, "minecraft:water", TANK_CAPACITY);
        let transfer = tank_transfer(
            &water(TANK_CAPACITY),
            &water(TANK_CAPACITY - 1000),
            &mut store,
            &Frequency::DEFAULT,
        );
        assert!(transfer.committed, "the access commits before it answers");
        assert_eq!(transfer.tank, water(TANK_CAPACITY - 1000));
        assert_eq!(
            store.get(&Frequency::DEFAULT),
            water(TANK_CAPACITY - 1000),
            "the drained bucket is out of the channel, not only out of one tank"
        );
        let sibling = tank_sync(
            &water(TANK_CAPACITY),
            Some(&water(TANK_CAPACITY)),
            &mut store,
            &Frequency::DEFAULT,
        );
        assert_eq!(
            sibling.tank,
            water(TANK_CAPACITY - 1000),
            "the sibling shows the channel, never its own stale copy"
        );
    }

    #[test]
    fn a_transfer_into_a_tank_removed_before_its_next_tick_is_not_lost() {
        // A tank empties a bucket into the channel and the block is broken (or
        // its chunk saved and unloaded) before its next tick. The transfer is
        // finished, so the channel must keep the 1,000 even though no tick runs.
        let mut store = TankStore::new();
        let transfer = tank_transfer(&None, &water(1000), &mut store, &Frequency::DEFAULT);
        assert!(
            transfer.committed,
            "a finished transfer is committed at once"
        );
        assert_eq!(transfer.tank, water(1000));
        assert_eq!(store.get(&Frequency::DEFAULT), water(1000));
    }

    #[test]
    fn a_restart_does_not_restore_a_drained_channel_from_a_stale_tank() {
        // The channel held 1,000 and was drained to nothing, so its fluid entry is
        // dropped; only the fact that the channel is known survives in the file.
        let mut store = TankStore::new();
        store.fill(&Frequency::DEFAULT, "minecraft:water", 1000);
        assert_eq!(
            store.drain(&Frequency::DEFAULT, "minecraft:water", 1000),
            water(1000)
        );
        let (mut restarted, warnings) = TankStore::decode(&store.encode());
        assert!(warnings.is_empty(), "{warnings:?}");
        // A tank saved before the drain still carries water 1,000 in its own
        // compound; on the first tick after the restart it must not re-seed the
        // channel it no longer owns.
        let synced = tank_sync(&water(1000), None, &mut restarted, &Frequency::DEFAULT);
        assert_eq!(
            synced.tank, None,
            "a drained channel is not re-seeded by a stale tank"
        );
        assert_eq!(restarted.get(&Frequency::DEFAULT), None);
    }

    #[test]
    fn a_fill_that_does_not_fit_is_refused_before_any_of_it_lands() {
        // 15,500 mB held; a 1,000 mB bucket does not fit. The channel must refuse
        // the whole transfer rather than take the 500 free, so the container is
        // left full and both sides keep exactly what they had.
        let mut store = TankStore::new();
        store.fill(&Frequency::DEFAULT, "minecraft:water", 15_500);
        let accepted = store.transfer_in(&Frequency::DEFAULT, "minecraft:water", 1000);
        assert!(!accepted, "a fill that does not fit is refused whole");
        assert_eq!(store.get(&Frequency::DEFAULT), water(15_500));
    }

    // -- the reviewer's channel-count case (0.2.5) --------------------------

    /// A tank store that knows exactly [`MAX_CHANNELS`] channels, each holding water.
    fn a_full_tank_store() -> TankStore {
        let mut store = TankStore::new();
        for channel in 0..MAX_CHANNELS {
            let channel = i32::try_from(channel).expect("the cap fits an i32");
            assert!(store.set(&Frequency::public(channel), water(1)));
        }
        assert_eq!(store.channels(), MAX_CHANNELS);
        store
    }

    /// The first frequency past [`MAX_CHANNELS`]: one the store's `set` refuses.
    fn one_too_many() -> Frequency {
        Frequency::public(i32::try_from(MAX_CHANNELS).expect("the cap fits an i32"))
    }

    #[test]
    fn a_channel_the_store_cannot_admit_has_no_room() {
        // The reviewer's case: at the channel cap `room` reported the whole capacity
        // for a frequency `set` then refused, so the bucket pre-check accepted a fill
        // the store could never take. A channel the store cannot admit has no room.
        let mut store = a_full_tank_store();
        let refused = one_too_many();
        assert!(
            !store.admits(&refused),
            "a new channel past the cap cannot be admitted"
        );
        assert_eq!(
            store.room(&refused, "minecraft:water"),
            0,
            "a channel the store cannot admit has no room, not full capacity"
        );
        assert!(
            !store.transfer_in(&refused, "minecraft:water", 1000),
            "a fill into a channel the store cannot admit is refused whole"
        );
        assert_eq!(store.get(&refused), None);
        assert_eq!(store.channels(), MAX_CHANNELS);
        // The refusal is about admission, not about room: a known channel keeps its room.
        assert_eq!(
            store.room(&Frequency::public(0), "minecraft:water"),
            TANK_CAPACITY - 1
        );
    }

    #[test]
    fn a_refused_store_write_keeps_the_tanks_own_fluid() {
        // The handler already emptied the bucket into the tank's copy before the commit
        // sees that the channel cannot be created. The commit must report that nothing
        // was stored and must never hand the tank the store's empty balance: the tank
        // keeps the fluid it holds, so a refused write cannot destroy it.
        let mut store = a_full_tank_store();
        let refused = one_too_many();
        let transfer = tank_transfer(&None, &water(1000), &mut store, &refused);
        assert!(
            !transfer.committed,
            "a store write the channel refused is not reported as committed"
        );
        assert!(
            transfer.refused,
            "the store refused the channel, so the caller knows nothing was written"
        );
        assert_eq!(
            transfer.tank,
            water(1000),
            "the tank keeps the fluid the store did not take"
        );
        assert_eq!(
            transfer.channel, None,
            "the marker is the channel's value: the refused channel still holds nothing"
        );
        assert_eq!(store.get(&refused), None);
        assert_eq!(store.channels(), MAX_CHANNELS);
    }

    #[test]
    fn a_tank_reports_one_comparator_strength_per_bucket() {
        // Upstream's tank comparator reads amount / 1000; the wire carries 0..=15, so a
        // full tank clamps at 15 and anything below one bucket reads nothing.
        assert_eq!(
            tank_analog_output(-1000),
            0,
            "a negative amount reads nothing"
        );
        assert_eq!(tank_analog_output(0), 0);
        assert_eq!(tank_analog_output(999), 0, "below one bucket reads nothing");
        assert_eq!(tank_analog_output(1000), 1, "one bucket reads one");
        assert_eq!(tank_analog_output(3000), 3, "three buckets read three");
        assert_eq!(tank_analog_output(15_500), 15);
        assert_eq!(
            tank_analog_output(TANK_CAPACITY),
            15,
            "a full tank clamps at the wire's maximum, not 16"
        );
    }

    #[test]
    fn the_tank_fluid_box_rises_with_the_level_and_is_none_when_empty() {
        // Upstream DimTankRenderer: TANK_THICKNESS 0.1, the drawn box 0.2..0.8 wide,
        // rising from 0.1 by (1 - 0.1/2 - 0.1) * amount / CAPACITY.
        assert_eq!(tank_fluid_box(0), None, "an empty tank draws nothing");
        assert_eq!(tank_fluid_box(-1000), None, "a negative amount is empty");
        let full = tank_fluid_box(TANK_CAPACITY).expect("a full tank draws");
        assert!((full[0] - 0.2).abs() < 1e-6);
        assert!((full[1] - 0.1).abs() < 1e-6);
        assert!((full[2] - 0.2).abs() < 1e-6);
        assert!((full[3] - 0.8).abs() < 1e-6);
        assert!((full[5] - 0.8).abs() < 1e-6);
        assert!(
            (full[4] - 0.95).abs() < 1e-6,
            "a full tank rises to 0.95: {}",
            full[4]
        );
        let half = tank_fluid_box(TANK_CAPACITY / 2).expect("a half tank draws");
        assert!(
            (half[4] - 0.525).abs() < 1e-6,
            "half a tank draws half the rise: {}",
            half[4]
        );
        assert_eq!(
            tank_fluid_box(TANK_CAPACITY * 3),
            Some(full),
            "a tank past the cap draws as full"
        );
        let mut last = 0.0;
        for amount in [1, 1000, 8000, 15_999, TANK_CAPACITY] {
            let drawn = tank_fluid_box(amount).expect("a non-empty tank draws");
            assert!(
                drawn[4] > 0.1 && drawn[4] <= 0.95,
                "the box at {amount} mB stays between the floor and the rim: {}",
                drawn[4]
            );
            assert!(drawn[4] >= last, "the drawn level rises with the amount");
            last = drawn[4];
        }
    }

    #[test]
    fn the_tank_menu_data_carries_the_amount_capacity_and_fluid_id() {
        let data = tank_menu_data(&water(1000), TANK_CAPACITY);
        assert_eq!(
            data.len(),
            TANK_MENU_DATA_SLOTS,
            "the menu's data slot count is the declaration's"
        );
        assert_eq!(
            data[..3],
            [1000, TANK_CAPACITY, 15],
            "amount, capacity, then the fluid id's length"
        );
        assert_eq!(
            tank_menu_text(&data),
            "1000 / 16000 mB of minecraft:water",
            "the screen's text reads the data back"
        );
        assert_eq!(
            tank_menu_text(&tank_menu_data(&None, TANK_CAPACITY)),
            "0 / 16000 mB, empty",
            "an empty tank says so"
        );
        assert_eq!(
            tank_menu_text(&tank_menu_data(&lava(3000), TANK_CAPACITY)),
            "3000 / 16000 mB of minecraft:lava",
            "another fluid keeps its own id"
        );
    }

    #[test]
    fn a_fluid_id_past_the_menu_carries_only_its_first_chars() {
        // 32 chars ride in the 16 words; the text shows exactly what was carried.
        let id = "some_mod:a_really_long_fluid_name_that_does_not_fit";
        let long = Some(TankFluid::new(id, 500));
        let data = tank_menu_data(&long, TANK_CAPACITY);
        assert_eq!(data[2], TANK_MENU_ID_CHARS as i32, "the carried length");
        assert_eq!(
            tank_menu_text(&data),
            format!("500 / 16000 mB of {}", &id[..TANK_MENU_ID_CHARS]),
            "the text shows exactly the carried chars"
        );
    }

    #[test]
    fn the_tank_menu_state_carries_the_buttons() {
        let state = tank_menu_state_data(true, false, Some("abc123"), 42);
        assert_eq!(state.len(), TANK_MENU_STATE_SLOTS);
        let whole = [tank_menu_data(&water(1000), TANK_CAPACITY), state].concat();
        assert_eq!(whole.len(), TANK_MENU_TOTAL_SLOTS);
        assert_eq!(
            tank_menu_flags(&whole),
            (true, false),
            "the flags word says locked, not ejecting"
        );
        assert_eq!(tank_menu_owner(&whole), "abc123");
        assert_eq!(tank_menu_channel(&whole), 42, "the channel rides two words");
        let other = [
            tank_menu_data(&None, TANK_CAPACITY),
            tank_menu_state_data(false, true, None, 100_000),
        ]
        .concat();
        assert_eq!(tank_menu_flags(&other), (false, true));
        assert_eq!(
            tank_menu_owner(&other),
            "",
            "a public frequency carries no owner"
        );
        assert_eq!(
            tank_menu_channel(&other),
            100_000,
            "a channel past a signed short's range survives"
        );
        let long = "abcdef0123456789abcdef0123456789ffff";
        let cut = tank_menu_state_data(false, false, Some(long), 1);
        let whole = [tank_menu_data(&None, TANK_CAPACITY), cut].concat();
        assert_eq!(tank_menu_owner(&whole), &long[..TANK_MENU_OWNER_CHARS]);
    }

    #[test]
    fn a_typed_channel_is_parsed_and_an_invalid_one_is_refused() {
        assert_eq!(typed_channel("7"), Some(7), "the typed channel");
        assert_eq!(typed_channel(" 12 "), Some(12), "the field trims");
        assert_eq!(
            typed_channel("-4"),
            Some(4),
            "upstream takes the absolute value"
        );
        assert_eq!(typed_channel(""), None, "empty is not a channel");
        assert_eq!(typed_channel("abc"), None, "not a number is refused");
        assert_eq!(typed_channel("7x"), None, "a trailing char is refused");
    }

    #[test]
    fn the_change_button_id_carries_the_typed_channel() {
        assert_eq!(change_button_id(7), Some(CHANGE_ID_BASE + 7));
        assert_eq!(change_button_channel(CHANGE_ID_BASE + 7), Some(7));
        assert_eq!(
            change_button_channel(TankButton::Owner.id()),
            None,
            "the state buttons are not change ids"
        );
        assert_eq!(change_button_channel(999), None, "below the base");
        assert_eq!(change_button_channel(CHANGE_ID_BASE), Some(0));
        assert_eq!(change_button_id(i32::MAX), None, "does not fit the id");
    }

    #[test]
    fn the_tank_buttons_are_hit_by_their_rectangles() {
        for button in TankButton::ALL {
            let [x, y, w, h] = button.rect();
            let centre = [x + w / 2.0, y + h / 2.0];
            assert_eq!(tank_button_at(centre, false), Some(button));
            assert_eq!(TankButton::from_id(button.id()), Some(button));
            assert_eq!(
                tank_button_at(centre, true),
                None,
                "a right press is no button"
            );
        }
        assert_eq!(
            tank_button_at([100.0, 100.0], false),
            None,
            "the fluid gauge is no button"
        );
        assert_eq!(TankButton::from_id(99), None);
        assert_eq!(TankButton::Owner.rect()[1], 57.0, "height/2 - 53 + 110");
        assert_eq!(TankButton::Lock.rect()[1], 156.0, "height/2 + 46 + 110");
        assert_eq!(
            TankButton::AutoEject.rect()[1],
            185.0,
            "height/2 + 75 + 110"
        );
        assert_eq!(TankButton::Lock.rect()[0], 183.0, "width/2 + 95 - 88");
    }

    #[test]
    fn the_tank_button_labels_show_the_state() {
        assert_eq!(TankButton::Lock.label(true, false, ""), "Lock: on");
        assert_eq!(TankButton::Lock.label(false, false, ""), "Lock: off");
        assert_eq!(TankButton::AutoEject.label(false, true, ""), "Eject: on");
        assert_eq!(TankButton::AutoEject.label(false, false, ""), "Eject: off");
        assert_eq!(TankButton::Owner.label(false, false, ""), "Owner: public");
        assert_eq!(
            TankButton::Owner.label(false, false, "abcdef123456"),
            "Owner: abcdef12"
        );
    }

    #[test]
    fn an_eject_step_moves_at_most_one_hundred_per_tick_and_nothing_when_off() {
        assert_eq!(tank_eject_amount(5000, false), 0, "eject off moves nothing");
        assert_eq!(
            tank_eject_amount(0, true),
            0,
            "an empty channel moves nothing"
        );
        assert_eq!(
            tank_eject_amount(-50, true),
            0,
            "a negative amount moves nothing"
        );
        assert_eq!(
            tank_eject_amount(50, true),
            50,
            "below the cap moves what is held"
        );
        assert_eq!(
            tank_eject_amount(3000, true),
            EJECT_PER_TICK,
            "upstream moves 100 mB per neighbour per tick"
        );
    }

    #[test]
    fn the_tablet_component_round_trips_its_frequency_and_flag() {
        let bound = TabletState {
            frequency: Frequency::public(7),
            autocollect: true,
        };
        assert_eq!(TabletState::parse(&bound.text()), Some(bound.clone()));
        assert_eq!(
            TabletState::parse("public,7;0"),
            Some(TabletState {
                frequency: Frequency::public(7),
                autocollect: false,
            })
        );
        let owned = TabletState {
            frequency: Frequency::new(Some("0123456789abcdef0123456789abcdef".to_owned()), 42),
            autocollect: false,
        };
        assert_eq!(TabletState::parse(&owned.text()), Some(owned));
        assert_eq!(
            TabletState::parse("public,7"),
            None,
            "the flag is part of the value"
        );
        assert_eq!(TabletState::parse("public,7;2"), None, "a flag is 0 or 1");
        assert_eq!(TabletState::parse("not a frequency;1"), None);
    }

    #[test]
    fn the_tablet_collects_only_its_configured_items() {
        let default = TabletConfig::default();
        assert!(default.collects("minecraft:cobblestone"));
        assert!(default.collects("minecraft:end_stone"));
        assert!(default.collects("minecraft:dirt"));
        assert!(!default.collects("minecraft:diamond"));
        assert!(!default.collects("dimstorage:dimensional_chest"));
    }

    #[test]
    fn the_tablet_collects_from_its_configured_allow_list() {
        // Upstream's Config.DimTablet.allow_list: the config file decides what the
        // tablet takes, and the compiled list is only the file's default text.
        let configured =
            TabletConfig::parse("[DimTablet]\nallow_list = [\n    \"minecraft:redstone\",\n]\n");
        assert!(configured.collects("minecraft:redstone"));
        assert!(
            !configured.collects("minecraft:cobblestone"),
            "the configured list replaces the default, it does not extend it"
        );
        let default = TabletConfig::default();
        assert!(default.collects("minecraft:cobblestone"));
        assert!(!default.collects("minecraft:redstone"));
        // A missing key keeps the default; an explicit empty list collects nothing.
        assert_eq!(TabletConfig::parse("").allow_list, default.allow_list);
        let none = TabletConfig::parse("[DimTablet]\nallow_list = []\n");
        assert!(!none.collects("minecraft:dirt"));
        // The written default parses back to itself.
        assert_eq!(TabletConfig::parse(&default.format()), default);
    }

    #[test]
    fn the_allow_list_is_edited_by_add_and_remove() {
        // Upstream's Config.DimTablet.addItem/removeItem behind /dimstorage add and remove:
        // the empty hand (air) and an item already in the wanted state are refused.
        let mut config = TabletConfig::default();
        assert!(!config.collects("minecraft:redstone"));
        assert!(config.add("minecraft:redstone"));
        assert!(config.collects("minecraft:redstone"));
        assert_eq!(
            config.allow_list.last().map(String::as_str),
            Some("minecraft:redstone"),
            "an added item goes to the end of the list, as upstream's add"
        );
        let listed = config.clone();
        assert!(!config.add("minecraft:redstone"), "no duplicate entry");
        assert_eq!(config, listed, "a refused add leaves the list unchanged");
        assert!(!config.remove("minecraft:diamond"), "not listed: refused");
        assert!(config.remove("minecraft:redstone"));
        assert!(!config.collects("minecraft:redstone"));
        assert!(!config.remove("minecraft:redstone"));
        // An empty id is upstream's air item.
        assert!(!config.add(""));
        assert!(!config.remove(""));
        // The edited list is what the command writes to the file and reads back.
        assert!(config.add("minecraft:redstone"));
        assert_eq!(TabletConfig::parse(&config.format()), config);
    }

    #[test]
    fn the_allow_list_is_emptied_by_remove_all() {
        // Upstream's DimCommands removeAll: ALLOW_LIST.set(new ArrayList<>()).
        let mut config = TabletConfig::default();
        assert!(config.collects("minecraft:cobblestone"));
        config.clear();
        assert!(config.allow_list.is_empty(), "removeAll leaves no entry");
        assert!(!config.collects("minecraft:cobblestone"));
        // The emptied list is what the command writes, and it reads back as empty.
        assert_eq!(
            TabletConfig::parse(&config.format()).allow_list,
            Vec::<String>::new()
        );
        // A held add after it works again (the in-game leg's second half).
        assert!(config.add("minecraft:cobblestone"));
        assert!(config.collects("minecraft:cobblestone"));
    }

    #[test]
    fn the_dimtablet_alias_is_the_dimstorage_command_family() {
        // Upstream registers root `dimtablet` and redirects `dimstorage` to it
        // (DimCommands.init); the pin has no redirect, so the port registers both roots
        // and the dispatch keys on the canonical one.
        assert_eq!(COMMAND_ROOTS, ["dimstorage", "dimtablet"]);
        for root in COMMAND_ROOTS {
            assert_eq!(canonical_root(root), "dimstorage", "{root}");
        }
        assert_eq!(canonical_root("other"), "other");
    }

    #[test]
    fn a_tablet_click_picks_up_places_and_quick_moves() {
        // Shift always quick-moves, whatever the button or the slots hold.
        assert_eq!(
            plan_click(true, false, false, true, false),
            Click::QuickMove
        );
        assert_eq!(plan_click(true, true, true, false, true), Click::QuickMove);
        // An empty cursor over a filled slot: left takes the stack, right takes half.
        assert_eq!(plan_click(false, false, false, true, false), Click::Pickup);
        assert_eq!(plan_click(false, true, false, true, false), Click::Split);
        // An empty cursor over an empty slot: nothing to take.
        assert_eq!(plan_click(false, false, false, false, false), Click::None);
        // Carrying onto an empty slot: left puts all, right puts one.
        assert_eq!(plan_click(false, false, true, false, false), Click::Place);
        assert_eq!(plan_click(false, true, true, false, false), Click::PlaceOne);
        // Carrying onto its own kind: left merges all, right merges one.
        assert_eq!(plan_click(false, false, true, true, true), Click::Place);
        assert_eq!(plan_click(false, true, true, true, true), Click::PlaceOne);
        // Carrying onto another kind: left swaps, right leaves it.
        assert_eq!(plan_click(false, false, true, true, false), Click::Swap);
        assert_eq!(plan_click(false, true, true, true, false), Click::None);
    }

    #[test]
    fn a_swap_moves_the_cursor_only_when_the_slot_can_hold_it() {
        // The clicked slot is emptied by the swap, so its own capacity decides,
        // not the room beside the stack it replaces (a diamond slot still holds
        // a full stack of the carried kind).
        assert_eq!(swap_moved(4, 64), 4);
        assert_eq!(swap_moved(64, 64), 64);
        assert_eq!(
            swap_moved(4, 3),
            0,
            "a swap that does not fit moves nothing"
        );
        assert_eq!(swap_moved(0, 64), 0);
    }

    #[test]
    fn the_chest_menu_state_carries_the_lock_and_owner() {
        let state = chest_menu_state_data(true, Some("abc123"), 42);
        assert_eq!(state.len(), CHEST_MENU_STATE_SLOTS);
        assert!(chest_menu_flags(&state), "the flags word says locked");
        assert_eq!(chest_menu_owner(&state), "abc123");
        assert_eq!(
            chest_menu_channel(&state),
            42,
            "the channel rides two words"
        );
        let open = chest_menu_state_data(false, None, 100_000);
        assert!(!chest_menu_flags(&open), "an unlocked chest reads open");
        assert_eq!(
            chest_menu_owner(&open),
            "",
            "a public frequency has no owner"
        );
        assert_eq!(
            chest_menu_channel(&open),
            100_000,
            "a channel past a signed short's range survives"
        );
    }

    #[test]
    fn the_chest_buttons_are_hit_by_their_rectangles() {
        for button in ChestButton::ALL {
            let [x, y, w, h] = button.rect();
            let centre = [x + w / 2.0, y + h / 2.0];
            assert_eq!(chest_button_at(centre, false), Some(button));
            assert_eq!(ChestButton::from_id(button.id()), Some(button));
            assert_eq!(
                chest_button_at(centre, true),
                None,
                "a right press is no button"
            );
        }
        assert_eq!(
            ChestButton::Lock.rect(),
            [183.0, 156.0, 64.0, 20.0],
            "the tank's own lock rect: width/2 + 95 - 88, height/2 + 46 - 110"
        );
        assert_eq!(ChestButton::from_id(99), None);
    }

    #[test]
    fn the_chest_button_labels_show_the_state() {
        assert_eq!(ChestButton::Lock.label(true, ""), "Lock: on");
        assert_eq!(ChestButton::Lock.label(false, ""), "Lock: off");
        assert_eq!(ChestButton::Owner.label(false, ""), "Owner: public");
        assert_eq!(
            ChestButton::Owner.label(false, "abcdef123456"),
            "Owner: abcdef12"
        );
        assert_eq!(ChestButton::Change.label(false, ""), "Change");
    }

    #[test]
    fn the_settings_panel_slides_the_widgets_out_and_back() {
        // The re-gate: the toggle's rectangle is outside every frequency
        // widget's, so a press on it is never ambiguous.
        assert!(in_rect([186.0, 26.0], SETTINGS_BUTTON_RECT));
        assert!(!in_rect([186.0, 40.0], SETTINGS_BUTTON_RECT));
        let [tx, ty, tw, th] = SETTINGS_BUTTON_RECT;
        let widgets = ChestButton::ALL.iter().map(|button| button.rect());
        for [x, y, width, height] in widgets.chain([FREQ_FIELD_RECT]) {
            assert!(
                tx >= x + width || x >= tx + tw || ty >= y + height || y >= ty + th,
                "[{x}, {y}, {width}, {height}] overlaps the settings toggle"
            );
        }
        let mut panel = SettingsPanel::closed();
        assert_eq!(panel.offset(), 0);
        assert!(!panel.widgets_visible(), "a closed panel shows no widgets");
        assert!(!panel.shows_close_arrow());
        panel.click();
        assert_eq!(panel.offset(), 0, "the strip moves on the next frame");
        for step in 1..=7 {
            panel.frame();
            assert_eq!(panel.offset(), step * 10, "upstream's ANIMATION_SPEED");
            assert!(
                !panel.widgets_visible(),
                "the widgets wait while the strip is at {step}"
            );
        }
        panel.frame();
        assert_eq!(panel.offset(), SETTINGS_WIDTH);
        assert!(
            panel.widgets_visible(),
            "the strip is out: the widgets show"
        );
        assert!(panel.shows_close_arrow());
        panel.click();
        panel.frame();
        assert!(
            !panel.widgets_visible(),
            "closing hides the widgets at once"
        );
        assert_eq!(panel.offset(), 70);
        for _ in 0..7 {
            panel.frame();
        }
        assert_eq!(panel.offset(), 0);
        assert!(!panel.shows_close_arrow());
        // A press while it slides is ignored.
        panel.click();
        panel.frame();
        panel.click();
        panel.frame();
        assert_eq!(panel.offset(), 20, "a mid-slide press changes nothing");
    }

    #[test]
    fn the_toggle_wins_and_a_hidden_panel_swallows_every_other_press() {
        // Upstream's mouseClicked checks the toggle before any widget, and a
        // widget hidden by drawSettings(false) takes no press at all. The
        // rectangles: the toggle at [186, 26] (its centre), the tank's lock
        // button at [215, 166].
        let mut panel = SettingsPanel::closed();
        assert_eq!(panel_press(&panel, [186.0, 26.0]), PanelPress::Toggle);
        assert_eq!(panel_press(&panel, [215.0, 166.0]), PanelPress::Ignored);
        panel.click();
        for _ in 0..8 {
            panel.frame();
        }
        assert_eq!(panel_press(&panel, [215.0, 166.0]), PanelPress::Widgets);
        assert_eq!(
            panel_press(&panel, [186.0, 26.0]),
            PanelPress::Toggle,
            "the toggle wins over the widgets it revealed"
        );
        panel.click();
        assert_eq!(
            panel_press(&panel, [215.0, 166.0]),
            PanelPress::Ignored,
            "a press during the closing slide reaches nothing"
        );
    }

    // -- the chest's in-world renderer (slice 35) -------------------------

    #[test]
    fn the_lid_slides_open_and_closed_by_five_hundredths() {
        // Upstream's OPENING_SPEED 0.05 per tick toward MAX_MOVABLE_POSITION 0.5,
        // clamped at both ends.
        let mut slide = 0.0;
        for step in 1..=10 {
            slide = lid_step(slide, true);
            assert!(
                (slide - 0.05 * step as f32).abs() < 1e-6,
                "tick {step}: {slide}"
            );
        }
        assert_eq!(lid_step(LID_MAX, true), LID_MAX, "never past the maximum");
        let mut slide = LID_MAX;
        for step in 1..=10 {
            slide = lid_step(slide, false);
            assert!(
                (slide - 0.05 * (10 - step) as f32).abs() < 1e-6,
                "closing tick {step}: {slide}"
            );
        }
        assert_eq!(lid_step(0.0, false), 0.0, "a closed lid stays at zero");
        // The visible turn: upstream's slide is unobservable, so the port turns
        // the flap by the same state (0 closed, -90 degrees open).
        assert_eq!(lid_degrees(0.0), 0.0);
        assert_eq!(lid_degrees(LID_MAX), -90.0);
        assert!(
            (lid_degrees(LID_MAX / 2.0) + 45.0).abs() < 1e-6,
            "half open is half a turn"
        );
        assert_eq!(lid_degrees(-1.0), 0.0, "clamped below");
        assert_eq!(lid_degrees(9.0), -90.0, "clamped above");
    }

    #[test]
    fn the_chests_turn_follows_its_facing() {
        // Upstream turns by 360 - rotation * 90; the four horizontal facings are the
        // four quadrants, front toward the facing direction.
        assert_eq!(chest_y_rot("south"), 0.0);
        assert_eq!(chest_y_rot("north"), 180.0);
        assert_eq!(chest_y_rot("west"), 270.0);
        assert_eq!(chest_y_rot("east"), 90.0);
        assert_eq!(
            chest_y_rot("up"),
            0.0,
            "a vertical facing has no horizontal turn"
        );
        let state = "dimstorage:dimensional_chest[facing=north,open=true]";
        assert_eq!(state_property(state, "facing"), Some("north"));
        assert_eq!(state_property(state, "open"), Some("true"));
        assert_eq!(state_property(state, "waterlogged"), None);
        assert_eq!(state_property("dimstorage:dimensional_chest", "open"), None);
    }

    #[test]
    fn the_indicator_prefers_the_lock_then_the_owner() {
        assert_eq!(indicator(false, None), Indicator::Green);
        assert_eq!(indicator(false, Some("abc")), Indicator::Blue);
        assert_eq!(indicator(true, None), Indicator::Red);
        assert_eq!(
            indicator(true, Some("abc")),
            Indicator::Red,
            "a lock wins over the owner"
        );
        assert_eq!(
            indicator(false, Some("")),
            Indicator::Green,
            "an empty owner is none"
        );
    }

    #[test]
    fn the_indicator_lamp_is_the_texture_row_of_its_colour() {
        assert_eq!(indicator_row(Indicator::Green), 0, "the green lamp's row");
        assert_eq!(indicator_row(Indicator::Blue), 2, "the blue lamp's row");
        assert_eq!(indicator_row(Indicator::Red), 4, "the red lamp's row");
    }
}
