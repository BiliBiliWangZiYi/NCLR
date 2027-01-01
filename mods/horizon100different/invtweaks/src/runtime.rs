//! Pure inventory-sort rule for Inventory HUD Tweaks.
//!
//! Upstream (`Sorting.playerSortServer` in JDKDigital/InvTweaksRefoxed) condenses
//! the player's non-empty main-inventory stacks, orders them and places them into
//! the main-inventory slots, while the default rule `D /LOCKED` leaves the hotbar
//! slots 0..=8 alone. This module carries the ordering and slot-assignment rule
//! with no `mod_api` types, so it is unit-testable without a game.
//!
//! The glue in `lib.rs` turns the game's slots into [`Occupied`] values, asks for
//! [`plan_sort`], writes the moves, and uses [`same_totals`] as the guard that
//! upstream's `Utils.totals` check performs before accepting the reorder.

use std::collections::{BTreeMap, BTreeSet};

/// The first slot of the main inventory (the hotbar is 0..=8 and is locked).
pub const MAIN_FIRST: u32 = 9;
/// The last main-inventory slot, inclusive.
pub const MAIN_LAST: u32 = 35;

/// One occupied inventory slot as the game-side glue sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occupied {
    pub slot: u32,
    pub item: String,
    pub count: u32,
}

impl Occupied {
    pub fn new(slot: u32, item: &str, count: u32) -> Self {
        Self {
            slot,
            item: item.to_owned(),
            count,
        }
    }
}

/// The full `(destination, source)` assignment for a sort, INCLUDING stacks that
/// stay in their own slot. The glue writes every destination from this and then
/// clears the sources that are no longer destinations; dropping identity pairs
/// here loses the stack whose slot does not change (measured by the totals guard).
/// Stacks in the locked hotbar are never returned. Movable stacks are ordered by
/// item id (upstream's `MOD` sort order), ties keeping their original slot order,
/// and packed into the lowest main-inventory slots with no gaps.
pub fn sorted_assignment(occupied: &[Occupied]) -> Vec<(u32, u32)> {
    sorted_assignment_locked(occupied, &BTreeSet::new())
}

/// The subset of [`sorted_assignment`] that actually changes a slot, used for
/// the command's parsed readout.
pub fn plan_sort(occupied: &[Occupied]) -> Vec<(u32, u32)> {
    sorted_assignment(occupied)
        .into_iter()
        .filter(|(destination, source)| destination != source)
        .collect()
}

/// Total item counts by id, upstream's `Utils.totals` guard made pure.
pub fn totals(occupied: &[Occupied]) -> BTreeMap<String, u32> {
    let mut out: BTreeMap<String, u32> = BTreeMap::new();
    for o in occupied {
        match out.get_mut(&o.item) {
            Some(n) => *n = n.saturating_add(o.count),
            None => {
                out.insert(o.item.clone(), o.count);
            }
        }
    }
    out
}

/// Whether two inventories hold the same item counts, ignoring slot positions.
pub fn same_totals(before: &[Occupied], after: &[Occupied]) -> bool {
    totals(before) == totals(after)
}

/// Slots holding a stack of `target` in the player's inventory (hotbar 0..=8
/// and main 9..=35), lowest first. Upstream's `ThrowAll` throws every stack of
/// that item in the same inventory, hotbar included.
pub fn throw_targets(occupied: &[Occupied], target: &str) -> Vec<u32> {
    throw_targets_locked(occupied, target, &BTreeSet::new())
}

/// [`throw_targets`] with slots excluded by the rules file. Upstream's `ThrowAll`
/// walks `QuickStack.playerSlots`, which has already removed `/LOCKED` and
/// `/FROZEN` slots through `Sorting.lockedPlayerSlots`.
pub fn throw_targets_locked(
    occupied: &[Occupied],
    target: &str,
    excluded: &BTreeSet<u32>,
) -> Vec<u32> {
    let mut slots: Vec<u32> = occupied
        .iter()
        .filter(|o| o.slot <= MAIN_LAST && o.item == target && !excluded.contains(&o.slot))
        .map(|o| o.slot)
        .collect();
    slots.sort_unstable();
    slots
}

/// How many `target` items the player still holds after a throw.
pub fn remaining_count(occupied: &[Occupied], target: &str) -> u32 {
    occupied
        .iter()
        .filter(|o| o.item == target)
        .map(|o| o.count)
        .sum()
}

/// A throw is clean only when the sole difference between the before and after
/// snapshots is that every `target` stack is gone. A partial clear or a lost
/// non-target stack must be refused and restored.
pub fn throw_conserves_others(before: &[Occupied], after: &[Occupied], target: &str) -> bool {
    let mut before_totals = totals(before);
    let mut after_totals = totals(after);
    before_totals.remove(target);
    after_totals.remove(target);
    before_totals == after_totals
}

/// One storage slot of the player's open container, as the game-side glue sees
/// it. `max` is the slot's capacity for the item it holds, from
/// `MenuRef::slot_holds`; `None` means an empty slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerSlot {
    pub slot: usize,
    pub item: Option<String>,
    pub count: u32,
    pub max: u32,
}

impl ContainerSlot {
    pub fn new(slot: usize, item: Option<&str>, count: u32, max: u32) -> Self {
        Self {
            slot,
            item: item.map(str::to_owned),
            count,
            max,
        }
    }

    /// Free room for more of this slot's item.
    pub fn room(&self) -> u32 {
        self.max.saturating_sub(self.count)
    }
}

/// One quick-stack move: take `amount` of `item` from the player's `source`
/// slot and add it to the container's `target` slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickMove {
    pub item: String,
    pub source: u32,
    pub target: usize,
    pub amount: u32,
}

/// Upstream's `QuickStack`: move stacks from the player into the open container
/// only where the container already holds the same item, up to that slot's room.
/// The hotbar stays locked, as in the sort slice, and a non-matching item never
/// moves. Filled first into the lowest matching container slot.
pub fn plan_quick_stack(player: &[Occupied], container: &[ContainerSlot]) -> Vec<QuickMove> {
    plan_quick_stack_locked(player, container, &BTreeSet::new())
}

/// [`plan_quick_stack`] with rule-excluded slots removed from the sources.
/// Upstream's `QuickStack.playerSlots` filters by `Sorting.lockedPlayerSlots`,
/// which merges `/FROZEN` into `/LOCKED`; a frozen slot never gives up a stack.
pub fn plan_quick_stack_locked(
    player: &[Occupied],
    container: &[ContainerSlot],
    excluded: &BTreeSet<u32>,
) -> Vec<QuickMove> {
    let mut out = Vec::new();
    // Container slots first, lowest slot number: a matching player stack fills
    // the first container slot with room before spilling into the next one.
    for target in container {
        let Some(item) = target.item.as_deref() else {
            continue;
        };
        let mut room = target.room();
        if room == 0 {
            continue;
        }
        let sources: Vec<&Occupied> = player
            .iter()
            .filter(|o| {
                (MAIN_FIRST..=MAIN_LAST).contains(&o.slot)
                    && o.item == item
                    && !excluded.contains(&o.slot)
            })
            .collect();
        for source in sources {
            if room == 0 {
                break;
            }
            let amount = room.min(source.count);
            if amount == 0 {
                continue;
            }
            out.push(QuickMove {
                item: item.to_owned(),
                source: source.slot,
                target: target.slot,
                amount,
            });
            room -= amount;
        }
    }
    out
}

/// Item totals of a container's occupied slots.
pub fn container_totals(container: &[ContainerSlot]) -> BTreeMap<String, u32> {
    let mut out = BTreeMap::new();
    for slot in container {
        if let Some(item) = &slot.item {
            *out.entry(item.clone()).or_insert(0) += slot.count;
        }
    }
    out
}

/// A quick-stack is clean only when the player and the container together hold
/// exactly the same items before and after: nothing created, lost or spilled.
pub fn quick_stack_conserves(
    player_before: &[Occupied],
    container_before: &[ContainerSlot],
    player_after: &[Occupied],
    container_after: &[ContainerSlot],
) -> bool {
    let merged = |player: &[Occupied], container: &[ContainerSlot]| {
        let mut all = totals(player);
        for (item, count) in container_totals(container) {
            *all.entry(item).or_insert(0) += count;
        }
        all
    };
    merged(player_before, container_before) == merged(player_after, container_after)
}

/// Full `(destination, source)` assignment for sorting a container's own slots,
/// INCLUDING stacks that stay in their slot. The glue writes every destination
/// and clears the vacated sources in one transaction, so dropping an identity
/// pair would lose the stack whose slot does not change. Occupied slots are
/// ordered by item id (upstream's `MOD` order), ties keeping their original slot
/// order, and packed into the lowest container slot numbers with no gaps. Empty
/// slots are left at the end.
pub fn sorted_container_assignment(container: &[ContainerSlot]) -> Vec<(usize, usize)> {
    let mut destinations: Vec<usize> = container.iter().map(|slot| slot.slot).collect();
    destinations.sort_unstable();
    let mut occupied: Vec<&ContainerSlot> = container
        .iter()
        .filter(|slot| slot.item.is_some())
        .collect();
    occupied.sort_by(|a, b| a.item.cmp(&b.item).then(a.slot.cmp(&b.slot)));
    occupied
        .into_iter()
        .zip(destinations)
        .map(|(source, destination)| (destination, source.slot))
        .collect()
}

/// The subset of [`sorted_container_assignment`] that actually changes a slot,
/// used for the command's parsed readout.
pub fn plan_sort_container(container: &[ContainerSlot]) -> Vec<(usize, usize)> {
    sorted_container_assignment(container)
        .into_iter()
        .filter(|(destination, source)| destination != source)
        .collect()
}

/// [`sorted_container_assignment`] narrowed to an inclusive container slot range
/// (`None` = the whole container), upstream's `ContOverride.sortRange`. A slot
/// outside the range is never a source and never a destination, so its stack
/// stays where it is.
pub fn sorted_container_assignment_in_range(
    container: &[ContainerSlot],
    range: Option<(usize, usize)>,
) -> Vec<(usize, usize)> {
    let Some((low, high)) = range else {
        return sorted_container_assignment(container);
    };
    let inside = |slot: usize| (low..=high).contains(&slot);
    let mut destinations: Vec<usize> = container
        .iter()
        .map(|slot| slot.slot)
        .filter(|slot| inside(*slot))
        .collect();
    destinations.sort_unstable();
    let mut occupied: Vec<&ContainerSlot> = container
        .iter()
        .filter(|slot| slot.item.is_some() && inside(slot.slot))
        .collect();
    occupied.sort_by(|a, b| a.item.cmp(&b.item).then(a.slot.cmp(&b.slot)));
    occupied
        .into_iter()
        .zip(destinations)
        .map(|(source, destination)| (destination, source.slot))
        .collect()
}

/// Whether a container sort kept exactly the same item counts. A refused or
/// duplicated write during the reorder must be caught before success is claimed.
pub fn container_sort_conserves(before: &[ContainerSlot], after: &[ContainerSlot]) -> bool {
    container_totals(before) == container_totals(after)
}

/// The per-item slot capacity, as read from `ItemsHost::max_stack_size`, keyed by
/// item id. The glue supplies it; this pure module never touches the game.
pub type Capacities = BTreeMap<String, u32>;

/// One destination slot after condensing equal stacks and sorting the result.
/// The stack copied from `template` keeps its components; its count becomes
/// `count`, gathered from every source slot in `sources`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergedSlot {
    /// Destination main-inventory slot (9..=35).
    pub destination: u32,
    /// Original slot whose stack supplies the merged stack's components.
    pub template: u32,
    /// Every original slot contributing items to this destination.
    pub sources: Vec<u32>,
    /// Resulting item count in the destination slot.
    pub count: u32,
    /// Item id written to the destination.
    pub item: String,
}

/// Condense same-item partial stacks up to each item's reported capacity, order
/// the resulting stacks by item id, and pack them into the lowest main slots.
/// The locked hotbar (0..=8) is never a source or a destination.
pub fn condensed_assignment(occupied: &[Occupied], caps: &Capacities) -> Vec<MergedSlot> {
    condensed_assignment_locked(occupied, caps, &BTreeSet::new())
}

/// The subset of [`condensed_assignment`] that actually changes a slot or a
/// count, used for the command's parsed readout.
pub fn plan_condense(occupied: &[Occupied], caps: &Capacities) -> Vec<MergedSlot> {
    plan_condense_locked(occupied, caps, &BTreeSet::new())
}

/// [`plan_condense`] over the locked-aware assignment, so the parsed move count
/// never mentions a slot the rules file has locked.
pub fn plan_condense_locked(
    occupied: &[Occupied],
    caps: &Capacities,
    locked: &BTreeSet<u32>,
) -> Vec<MergedSlot> {
    plan_condense_ordered(occupied, caps, locked, None)
}

/// [`plan_condense_locked`] with the destination slots taken from `order`
/// (upstream's `/OTHER` fallback list) instead of ascending main-slot order.
pub fn plan_condense_ordered(
    occupied: &[Occupied],
    caps: &Capacities,
    locked: &BTreeSet<u32>,
    order: Option<&[u32]>,
) -> Vec<MergedSlot> {
    condensed_assignment_ordered(occupied, caps, locked, order)
        .into_iter()
        .filter(|m| {
            m.sources.len() > 1
                || m.destination != m.template
                || occupied
                    .iter()
                    .find(|o| o.slot == m.template)
                    .map(|o| o.count)
                    != Some(m.count)
        })
        .collect()
}

/// Whether a condense assignment conserves every item's total count. A plan
/// that loses a contributing stack must be refused before any slot is written.
pub fn condense_conserves(occupied: &[Occupied], assignment: &[MergedSlot]) -> bool {
    condense_conserves_locked(occupied, assignment, &BTreeSet::new())
}

// ---------------------------------------------------------------------------
// Per-world slot rules (config-rules slice). Upstream's `Ruleset` tags slots by
// category (`D /LOCKED`, `A1-C9 /OTHER`); at this pin only `/LOCKED` changes the
// server-side sort's slot eligibility, and it means "leave this slot alone".
// ---------------------------------------------------------------------------

/// The slot rules read from the mod's per-world rules file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// Main-inventory slots the sort must never read from or write to (`/LOCKED`).
    pub locked: BTreeSet<u32>,
    /// Slots upstream also folds into the locked set (`/FROZEN`), so they are
    /// excluded from quick-stack sources and throw-all targets as well.
    pub frozen: BTreeSet<u32>,
    /// Inclusive container slot range a sort may touch, upstream's
    /// `ContOverride.sortRange`. `None` means the whole container.
    pub container_range: Option<(usize, usize)>,
    /// The `/OTHER` fallback spec as written (upstream's `compiledFallbackRules`).
    /// Upstream normalises it to the whole player grid and uses only its order.
    pub other: Option<String>,
}

impl Rules {
    /// The slots `Sorting.lockedPlayerSlots` treats as untouchable: upstream
    /// merges `/FROZEN` into `/LOCKED` before sorting or quick-stacking.
    pub fn immutable(&self) -> BTreeSet<u32> {
        self.locked
            .iter()
            .chain(self.frozen.iter())
            .copied()
            .collect()
    }

    /// The ordered destination list the `/OTHER` fallback names (upstream's
    /// `fallbackInventoryRules`), restricted to the main inventory because the
    /// port never sorts the hotbar.
    pub fn other_order(&self) -> Option<Vec<u32>> {
        let slots = parse_grid_spec(self.other.as_deref()?, GridRole::Fallback)?;
        Some(
            slots
                .into_iter()
                .filter(|slot| (MAIN_FIRST..=MAIN_LAST).contains(slot))
                .collect(),
        )
    }
}

/// Which upstream rule role a grid spec is parsed for. `/OTHER` is the
/// fallback: upstream normalises every fallback spec to the whole player grid
/// and uses only its order (see [`parse_grid_spec`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridRole {
    /// A named category (`/LOCKED`, `/FROZEN`, item categories).
    Category,
    /// Upstream's `/OTHER` fallback.
    Fallback,
}

/// The player-inventory slot a grid cell names, upstream's
/// `Utils.gridToPlayerSlot`: rows A-C are main slots 9..35, row D the hotbar.
fn grid_slot(row: usize, col: usize) -> u32 {
    debug_assert!(row < 4 && col < 9, "grid cell {row},{col} is outside A1-D9");
    ((row + 1) as u32 % 4) * 9 + col as u32
}

/// Upstream's `Utils.gridRowToInt`: one letter A-D.
fn grid_row_index(token: &str) -> Option<usize> {
    match token.as_bytes() {
        [row @ b'A'..=b'D'] => Some((row - b'A') as usize),
        _ => None,
    }
}

/// Upstream's `Utils.gridColToInt`: one digit 1-9.
fn grid_col_index(token: &str) -> Option<usize> {
    match token.as_bytes() {
        [col @ b'1'..=b'9'] => Some((col - b'1') as usize),
        _ => None,
    }
}

/// Upstream's `Utils.directedRangeInclusive`: `start..=end` or its reverse.
fn directed_range_inclusive(start: usize, end: usize) -> Vec<usize> {
    if start <= end {
        (start..=end).collect()
    } else {
        (end..=start).rev().collect()
    }
}

/// Parse one upstream grid spec (`A1-D9`, `C`, `5`, `A5`, `D9-A1`, with the
/// `r`/`v`/`rv` order suffixes) into player slot numbers, mirroring
/// `Utils.gridSpecToSlots`. Rows A-D are the 4x9 player grid (D is the hotbar).
/// In [`GridRole::Fallback`] every valid spec normalises to the whole grid and
/// only its order survives, exactly as upstream's `/OTHER` does.
pub fn parse_grid_spec(spec: &str, role: GridRole) -> Option<Vec<u32>> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    // Upstream rewrites "rv" to "vr": the reverse of the vertical order.
    if let Some(base) = spec.strip_suffix("rv") {
        return parse_grid_spec(&format!("{base}vr"), role);
    }
    if let Some(base) = spec.strip_suffix('r') {
        let mut slots = parse_grid_spec(base, role)?;
        slots.reverse();
        return Some(slots);
    }
    let (vertical, spec) = match spec.strip_suffix('v') {
        Some(base) => (true, base),
        None => (false, spec),
    };
    let parts: Vec<&str> = spec.split('-').collect();
    match parts.as_slice() {
        [token] if token.len() == 1 => {
            if let Some(row) = grid_row_index(token) {
                if role == GridRole::Fallback {
                    return parse_grid_spec("A1-D9", GridRole::Category);
                }
                return Some((0..9).map(|col| grid_slot(row, col)).collect());
            }
            let col = grid_col_index(token)?;
            if role == GridRole::Fallback {
                return parse_grid_spec("D1-A9v", GridRole::Category);
            }
            Some(
                directed_range_inclusive(3, 0)
                    .into_iter()
                    .map(|row| grid_slot(row, col))
                    .collect(),
            )
        }
        [token] if token.len() == 2 => {
            if role == GridRole::Fallback {
                return parse_grid_spec("A1-D9", GridRole::Category);
            }
            let row = grid_row_index(&token[0..1])?;
            let col = grid_col_index(&token[1..2])?;
            Some(vec![grid_slot(row, col)])
        }
        [first, second] if first.len() == 2 && second.len() == 2 => {
            let mut row_start = grid_row_index(&first[0..1])?;
            let mut col_start = grid_col_index(&first[1..2])?;
            let mut row_end = grid_row_index(&second[0..1])?;
            let mut col_end = grid_col_index(&second[1..2])?;
            if role == GridRole::Fallback {
                // Upstream: the fallback spec's bounds are irrelevant, only the
                // direction it is written in survives.
                if row_start > row_end {
                    (row_start, row_end) = (3, 0);
                } else {
                    (row_start, row_end) = (0, 3);
                }
                if col_start > col_end {
                    (col_start, col_end) = (8, 0);
                } else {
                    (col_start, col_end) = (0, 8);
                }
            }
            let rows = directed_range_inclusive(row_start, row_end);
            let cols = directed_range_inclusive(col_start, col_end);
            let mut out = Vec::with_capacity(rows.len() * cols.len());
            if vertical {
                for &col in &cols {
                    for &row in &rows {
                        out.push(grid_slot(row, col));
                    }
                }
            } else {
                for &row in &rows {
                    for &col in &cols {
                        out.push(grid_slot(row, col));
                    }
                }
            }
            Some(out)
        }
        _ => None,
    }
}

/// Parse a rules file. Lines are `<slots> <tag>` where `<slots>` is a comma list
/// of slot numbers or inclusive `a-b` ranges. Upstream's `Sorting.lockedPlayerSlots`
/// merges `/LOCKED` and `/FROZEN`, so both tags are kept (in separate sets, so the
/// read-back can name them). Ranges are bounded to the inventory (0..=35) so a
/// hostile file cannot expand into a huge set. Blank lines, `#` comments and
/// every other tag (`/OTHER`, category names) are ignored.
pub fn parse_rules(text: &str) -> Rules {
    let mut locked = BTreeSet::new();
    let mut frozen = BTreeSet::new();
    let mut container_range: Option<(usize, usize)> = None;
    let mut other: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let Some(slots) = fields.next() else {
            continue;
        };
        let Some(tag) = fields.next() else {
            continue;
        };
        // Upstream's `/OTHER` fallback: the spec is normalised to the whole
        // player grid and only its order survives. A malformed spec is skipped
        // (upstream logs and keeps the previous fallback).
        if tag.eq_ignore_ascii_case("/other") {
            if parse_grid_spec(slots, GridRole::Fallback).is_some() {
                other = Some(slots.to_owned());
            }
            continue;
        }
        // Upstream's `ContOverride.sortRange` equivalent: one container slot
        // range a container sort may touch. The last line wins, as a config file
        // does; a malformed range leaves the previous value alone.
        if tag.eq_ignore_ascii_case("/container") {
            let first = slots.split(',').next().unwrap_or(slots).trim();
            let parsed = match first.split_once('-') {
                Some((low, high)) => low
                    .parse::<usize>()
                    .ok()
                    .zip(high.parse::<usize>().ok())
                    .filter(|(low, high)| low <= high),
                None => first.parse::<usize>().ok().map(|slot| (slot, slot)),
            };
            if let Some(range) = parsed {
                container_range = Some(range);
            }
            continue;
        }
        let target = if tag.eq_ignore_ascii_case("/locked") {
            &mut locked
        } else if tag.eq_ignore_ascii_case("/frozen") {
            &mut frozen
        } else {
            continue;
        };
        for token in slots.split(',') {
            let token = token.trim();
            if token.is_empty() {
                continue;
            }
            // Upstream writes categories as grid specs (`D1-D9`); a token
            // carrying a letter is one. A bare number keeps this port's slot
            // meaning (upstream would read it as a column).
            if token.bytes().any(|b| b.is_ascii_alphabetic()) {
                if let Some(cells) = parse_grid_spec(token, GridRole::Category) {
                    target.extend(cells);
                }
                continue;
            }
            if let Some((low, high)) = token.split_once('-') {
                if let (Ok(low), Ok(high)) = (low.parse::<u32>(), high.parse::<u32>())
                    && low <= high
                {
                    for slot in low..=high.min(MAIN_LAST) {
                        target.insert(slot);
                    }
                }
            } else if let Ok(slot) = token.parse::<u32>()
                && slot <= MAIN_LAST
            {
                target.insert(slot);
            }
        }
    }
    Rules {
        locked,
        frozen,
        container_range,
        other,
    }
}

/// Serialize rules back to file text so a write can be read back by [`parse_rules`].
pub fn format_rules(rules: &Rules) -> String {
    let mut text = String::from("# invtweaks slot rules\n");
    for (slots, tag) in [(&rules.locked, "/LOCKED"), (&rules.frozen, "/FROZEN")] {
        if slots.is_empty() {
            continue;
        }
        text.push_str(
            &slots
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(","),
        );
        text.push(' ');
        text.push_str(tag);
        text.push('\n');
    }
    if let Some((low, high)) = rules.container_range {
        text.push_str(&format!("{low}-{high} /CONTAINER\n"));
    }
    if let Some(spec) = &rules.other {
        text.push_str(spec);
        text.push_str(" /OTHER\n");
    }
    text
}

/// [`sorted_assignment`] with locked slots excluded from both sources and
/// destinations: a locked stack is never read from and no stack is packed into
/// its slot. All other main slots keep the item-id order of the unlocked sort.
pub fn sorted_assignment_locked(occupied: &[Occupied], locked: &BTreeSet<u32>) -> Vec<(u32, u32)> {
    sorted_assignment_ordered(occupied, locked, None)
}

/// The destination slots a main-inventory sort may write, in order: the
/// `/OTHER` fallback order when one is configured, else the ascending main
/// slots. Slots outside the main inventory (the always-locked hotbar) and
/// locked slots are excluded; a repeated slot in `order` keeps its first place
/// only, as upstream's fill-an-empty-slot loop does.
fn movable_destinations(locked: &BTreeSet<u32>, order: Option<&[u32]>) -> Vec<u32> {
    let ascending = || {
        (MAIN_FIRST..=MAIN_LAST)
            .filter(|slot| !locked.contains(slot))
            .collect::<Vec<u32>>()
    };
    match order {
        Some(order) => {
            let mut seen = BTreeSet::new();
            let mut out: Vec<u32> = order
                .iter()
                .copied()
                .filter(|slot| {
                    (MAIN_FIRST..=MAIN_LAST).contains(slot)
                        && !locked.contains(slot)
                        && seen.insert(*slot)
                })
                .collect();
            // Upstream's fallback list is a permutation of the whole grid; a
            // partial caller list is completed with the remaining main slots
            // so every movable stack keeps a destination.
            for slot in ascending() {
                if !seen.contains(&slot) {
                    out.push(slot);
                }
            }
            out
        }
        None => ascending(),
    }
}

/// [`sorted_assignment_locked`] with the destination slots taken from
/// `order` (upstream's `/OTHER` fallback list) instead of ascending main-slot
/// order. Slots outside the main inventory or in `locked` are never
/// destinations, whatever the order names.
pub fn sorted_assignment_ordered(
    occupied: &[Occupied],
    locked: &BTreeSet<u32>,
    order: Option<&[u32]>,
) -> Vec<(u32, u32)> {
    let mut movable: Vec<&Occupied> = occupied
        .iter()
        .filter(|o| (MAIN_FIRST..=MAIN_LAST).contains(&o.slot) && !locked.contains(&o.slot))
        .collect();
    movable.sort_by(|a, b| a.item.cmp(&b.item).then(a.slot.cmp(&b.slot)));
    let destinations = movable_destinations(locked, order);
    movable
        .into_iter()
        .zip(destinations)
        .map(|(stack, destination)| (destination, stack.slot))
        .collect()
}

/// [`condensed_assignment`] with locked slots excluded from the merge, from the
/// destinations, and from the packing order. A locked slot keeps its stack and
/// its count exactly as it was.
pub fn condensed_assignment_locked(
    occupied: &[Occupied],
    caps: &Capacities,
    locked: &BTreeSet<u32>,
) -> Vec<MergedSlot> {
    condensed_assignment_ordered(occupied, caps, locked, None)
}

/// [`condensed_assignment_locked`] with the destination slots taken from
/// `order` (upstream's `/OTHER` fallback list) instead of ascending main-slot
/// order; slots outside the main inventory or in `locked` are never
/// destinations.
pub fn condensed_assignment_ordered(
    occupied: &[Occupied],
    caps: &Capacities,
    locked: &BTreeSet<u32>,
    order: Option<&[u32]>,
) -> Vec<MergedSlot> {
    let mut movable: Vec<&Occupied> = occupied
        .iter()
        .filter(|o| (MAIN_FIRST..=MAIN_LAST).contains(&o.slot) && !locked.contains(&o.slot))
        .collect();
    movable.sort_by(|a, b| a.item.cmp(&b.item).then(a.slot.cmp(&b.slot)));

    // Equal items stay adjacent after the sort, so one linear pass groups them
    // while keeping each group's original slot order.
    let mut groups: Vec<(String, Vec<(u32, u32)>)> = Vec::new();
    for stack in movable {
        match groups.last_mut() {
            Some((item, members)) if item == &stack.item => members.push((stack.slot, stack.count)),
            _ => groups.push((stack.item.clone(), vec![(stack.slot, stack.count)])),
        }
    }

    let destinations = movable_destinations(locked, order);
    let mut out = Vec::new();
    let mut next = 0usize;
    for (item, mut pieces) in groups {
        let Some(max) = caps.get(&item).copied().filter(|&m| m > 0) else {
            // An unknown item has no stamped capacity: never merge or cap it,
            // just reorder its stacks with their original counts intact.
            for (source, count) in pieces {
                out.push(MergedSlot {
                    destination: destinations[next],
                    template: source,
                    sources: vec![source],
                    count,
                    item: item.clone(),
                });
                next += 1;
            }
            continue;
        };
        let mut index = 0usize;
        while index < pieces.len() {
            let template = pieces[index].0;
            let mut count = 0u32;
            let mut sources = Vec::new();
            // Fill this destination from the lowest sources first, never past
            // the item's reported capacity.
            while index < pieces.len() && count.saturating_add(pieces[index].1) <= max {
                count += pieces[index].1;
                sources.push(pieces[index].0);
                index += 1;
            }
            // A source that would overflow the slot contributes only its room;
            // its remainder becomes the next destination's stack.
            if index < pieces.len() && count < max {
                let take = max - count;
                pieces[index].1 -= take;
                sources.push(pieces[index].0);
                count = max;
            }
            out.push(MergedSlot {
                destination: destinations[next],
                template,
                sources,
                count,
                item: item.clone(),
            });
            next += 1;
        }
    }
    out
}

/// [`condense_conserves`] that ignores locked slots the way it ignores the
/// hotbar: only movable main slots take part in the totals guard.
pub fn condense_conserves_locked(
    occupied: &[Occupied],
    assignment: &[MergedSlot],
    locked: &BTreeSet<u32>,
) -> bool {
    let mut before: BTreeMap<String, u32> = BTreeMap::new();
    for stack in occupied
        .iter()
        .filter(|o| (MAIN_FIRST..=MAIN_LAST).contains(&o.slot) && !locked.contains(&o.slot))
    {
        let total = before.entry(stack.item.clone()).or_insert(0);
        *total = total.saturating_add(stack.count);
    }
    let mut after: BTreeMap<String, u32> = BTreeMap::new();
    for slot in assignment {
        let total = after.entry(slot.item.clone()).or_insert(0);
        *total = total.saturating_add(slot.count);
    }
    before == after
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inv(pairs: &[(u32, &str, u32)]) -> Vec<Occupied> {
        pairs
            .iter()
            .map(|&(s, i, c)| Occupied::new(s, i, c))
            .collect()
    }

    #[test]
    fn sort_orders_main_slots_by_item_id() {
        let before = inv(&[
            (9, "minecraft:stone", 3),
            (10, "minecraft:apple", 2),
            (11, "minecraft:diamond", 1),
        ]);
        assert_eq!(
            plan_sort(&before),
            vec![(9, 10), (10, 11), (11, 9)],
            "sorted order must be apple, diamond, stone"
        );
    }

    #[test]
    fn hotbar_is_never_moved() {
        let before = inv(&[
            (0, "minecraft:stick", 1),
            (9, "minecraft:stone", 1),
            (10, "minecraft:apple", 1),
        ]);
        let plan = plan_sort(&before);
        assert!(
            plan.iter().all(|&(_, src)| src != 0),
            "hotbar slot 0 was moved"
        );
        assert!(
            plan.iter().all(|&(dest, _)| dest >= MAIN_FIRST),
            "a move targeted the hotbar"
        );
    }

    #[test]
    fn equal_ids_keep_original_relative_order() {
        let before = inv(&[
            (9, "minecraft:stone", 1),
            (10, "minecraft:apple", 1),
            (11, "minecraft:stone", 1),
        ]);
        assert_eq!(
            plan_sort(&before),
            vec![(9, 10), (10, 9)],
            "equal ids stay in their original slot order"
        );
    }

    #[test]
    fn full_assignment_keeps_a_stack_that_stays_in_its_slot() {
        // The in-game red run lost `apple` because the old plan dropped the
        // identity pair while the glue cleared every source slot first.
        let before = inv(&[
            (9, "minecraft:apple", 1),
            (10, "minecraft:stone", 1),
            (11, "minecraft:diamond", 1),
        ]);
        assert_eq!(sorted_assignment(&before), vec![(9, 9), (10, 11), (11, 10)]);
        assert_eq!(plan_sort(&before), vec![(10, 11), (11, 10)]);
    }

    #[test]
    fn already_sorted_needs_no_moves() {
        let before = inv(&[
            (9, "minecraft:apple", 1),
            (10, "minecraft:diamond", 1),
            (11, "minecraft:stone", 1),
        ]);
        assert!(plan_sort(&before).is_empty());
    }

    #[test]
    fn gaps_are_closed() {
        let before = inv(&[(12, "minecraft:apple", 1), (20, "minecraft:stone", 1)]);
        assert_eq!(plan_sort(&before), vec![(9, 12), (10, 20)]);
    }

    #[test]
    fn totals_ignore_order_but_detect_item_loss() {
        let a = inv(&[(9, "minecraft:stone", 3), (10, "minecraft:apple", 2)]);
        let b = inv(&[(9, "minecraft:apple", 2), (10, "minecraft:stone", 3)]);
        assert!(same_totals(&a, &b), "reordering must not change totals");
        let lost = inv(&[(9, "minecraft:stone", 3), (10, "minecraft:apple", 1)]);
        assert!(!same_totals(&a, &lost), "a dropped item must be detected");
    }

    #[test]
    fn throw_targets_finds_every_stack_of_that_item() {
        let inv_before = inv(&[
            (9, "minecraft:stone", 3),
            (10, "minecraft:stone", 2),
            (11, "minecraft:stone", 1),
            (12, "minecraft:apple", 1),
        ]);
        assert_eq!(
            throw_targets(&inv_before, "minecraft:stone"),
            vec![9, 10, 11]
        );
    }

    #[test]
    fn throw_targets_includes_the_hotbar() {
        let inv_before = inv(&[
            (0, "minecraft:stick", 1),
            (3, "minecraft:stone", 1),
            (10, "minecraft:stone", 1),
        ]);
        assert_eq!(throw_targets(&inv_before, "minecraft:stone"), vec![3, 10]);
    }

    #[test]
    fn throw_targets_ignores_every_other_item() {
        let inv_before = inv(&[(9, "minecraft:apple", 1), (10, "minecraft:diamond", 1)]);
        assert!(throw_targets(&inv_before, "minecraft:stone").is_empty());
    }

    #[test]
    fn remaining_count_reads_only_the_target_item() {
        let inv_before = inv(&[
            (9, "minecraft:stone", 3),
            (10, "minecraft:stone", 2),
            (12, "minecraft:apple", 1),
        ]);
        assert_eq!(remaining_count(&inv_before, "minecraft:stone"), 5);
        assert_eq!(remaining_count(&inv_before, "minecraft:apple"), 1);
    }

    #[test]
    fn throw_guard_accepts_a_clean_throw() {
        let before = inv(&[(9, "minecraft:stone", 3), (12, "minecraft:apple", 1)]);
        let after = inv(&[(12, "minecraft:apple", 1)]);
        assert!(throw_conserves_others(&before, &after, "minecraft:stone"));
        assert_eq!(remaining_count(&after, "minecraft:stone"), 0);
    }

    #[test]
    fn throw_guard_rejects_a_partial_clear() {
        let before = inv(&[(9, "minecraft:stone", 3), (12, "minecraft:apple", 1)]);
        let partial = inv(&[
            (9, "minecraft:stone", 3),
            (10, "minecraft:stone", 3),
            (12, "minecraft:apple", 1),
        ]);
        assert!(
            !throw_conserves_others(&before, &partial, "minecraft:stone")
                || remaining_count(&partial, "minecraft:stone") != 0,
            "a stone stack that survived the throw must be caught"
        );
    }

    #[test]
    fn throw_guard_rejects_losing_an_unrelated_stack() {
        let before = inv(&[(9, "minecraft:stone", 3), (12, "minecraft:apple", 1)]);
        let lost_apple = inv(&[(9, "minecraft:stone", 3)]);
        assert!(
            !throw_conserves_others(&before, &lost_apple, "minecraft:stone"),
            "losing the apple must be caught by the others-totals guard"
        );
    }

    fn container(pairs: &[(usize, Option<&str>, u32, u32)]) -> Vec<ContainerSlot> {
        pairs
            .iter()
            .map(|&(s, i, c, m)| ContainerSlot::new(s, i, c, m))
            .collect()
    }

    #[test]
    fn quick_stack_moves_only_the_matching_player_stack() {
        let player = inv(&[(9, "minecraft:stone", 8), (10, "minecraft:apple", 2)]);
        let box_slots = container(&[(0, Some("minecraft:stone"), 4, 64)]);
        assert_eq!(
            plan_quick_stack(&player, &box_slots),
            vec![QuickMove {
                item: "minecraft:stone".into(),
                source: 9,
                target: 0,
                amount: 8
            }],
            "only the stone stack matches the container"
        );
    }

    #[test]
    fn quick_stack_leaves_a_non_matching_item_alone() {
        let player = inv(&[(9, "minecraft:apple", 2)]);
        let box_slots = container(&[(0, Some("minecraft:stone"), 4, 64)]);
        assert!(plan_quick_stack(&player, &box_slots).is_empty());
    }

    #[test]
    fn quick_stack_respects_the_container_slots_room() {
        let player = inv(&[(9, "minecraft:stone", 8)]);
        let box_slots = container(&[(0, Some("minecraft:stone"), 60, 64)]);
        assert_eq!(
            plan_quick_stack(&player, &box_slots)[0].amount,
            4,
            "only 4 fit"
        );
    }

    #[test]
    fn quick_stack_never_moves_a_hotbar_stack() {
        let player = inv(&[(3, "minecraft:stone", 8), (9, "minecraft:stone", 8)]);
        let box_slots = container(&[(0, Some("minecraft:stone"), 4, 64)]);
        assert_eq!(
            plan_quick_stack(&player, &box_slots),
            vec![QuickMove {
                item: "minecraft:stone".into(),
                source: 9,
                target: 0,
                amount: 8
            }]
        );
    }

    #[test]
    fn quick_stack_fills_the_lowest_matching_container_slot_first() {
        let player = inv(&[(9, "minecraft:stone", 8)]);
        let box_slots = container(&[
            (0, Some("minecraft:stone"), 64, 64),
            (1, Some("minecraft:stone"), 4, 64),
        ]);
        assert_eq!(plan_quick_stack(&player, &box_slots)[0].target, 1);
    }

    #[test]
    fn quick_stack_spills_over_several_player_stacks() {
        let player = inv(&[(9, "minecraft:stone", 8), (10, "minecraft:stone", 6)]);
        let box_slots = container(&[(0, Some("minecraft:stone"), 4, 16)]);
        assert_eq!(
            plan_quick_stack(&player, &box_slots),
            vec![
                QuickMove {
                    item: "minecraft:stone".into(),
                    source: 9,
                    target: 0,
                    amount: 8
                },
                QuickMove {
                    item: "minecraft:stone".into(),
                    source: 10,
                    target: 0,
                    amount: 4
                },
            ]
        );
    }

    #[test]
    fn quick_stack_is_a_noop_without_a_matching_container_slot() {
        let player = inv(&[(9, "minecraft:stone", 8)]);
        assert!(plan_quick_stack(&player, &[]).is_empty());
        assert!(plan_quick_stack(&player, &container(&[(0, None, 0, 64)])).is_empty());
    }

    #[test]
    fn quick_stack_guard_detects_a_lost_item() {
        let player = inv(&[(9, "minecraft:stone", 8), (10, "minecraft:apple", 2)]);
        let box_slots = container(&[(0, Some("minecraft:stone"), 4, 64)]);
        let after_player = inv(&[(10, "minecraft:apple", 2)]);
        let after_box = container(&[(0, Some("minecraft:stone"), 12, 64)]);
        assert!(quick_stack_conserves(
            &player,
            &box_slots,
            &after_player,
            &after_box
        ));
        let dropped = container(&[(0, Some("minecraft:stone"), 11, 64)]);
        assert!(!quick_stack_conserves(
            &player,
            &box_slots,
            &after_player,
            &dropped
        ));
    }

    // External / under-cursor sort (`PacketSortInv`): the same item-id rule as
    // the player sort, applied to the open container's own slots only.
    #[test]
    fn container_sort_orders_own_slots_by_item_id() {
        let box_slots = container(&[
            (300, Some("minecraft:stone"), 1, 64),
            (301, Some("minecraft:apple"), 1, 64),
            (302, Some("minecraft:diamond"), 1, 64),
            (303, Some("minecraft:coal"), 1, 64),
            (304, Some("minecraft:iron_ingot"), 1, 64),
        ]);
        assert_eq!(
            sorted_container_assignment(&box_slots),
            vec![(300, 301), (301, 303), (302, 302), (303, 304), (304, 300)],
            "sorted ids must be apple,coal,diamond,iron_ingot,stone"
        );
        assert_eq!(plan_sort_container(&box_slots).len(), 4);
    }

    #[test]
    fn container_sort_packs_into_the_lowest_slots() {
        let box_slots = container(&[
            (301, None, 0, 64),
            (302, Some("minecraft:stone"), 1, 64),
            (303, None, 0, 64),
            (304, Some("minecraft:apple"), 1, 64),
        ]);
        assert_eq!(
            sorted_container_assignment(&box_slots),
            vec![(301, 304), (302, 302)],
            "occupied slots pack into the lowest container slot numbers"
        );
    }

    #[test]
    fn container_sort_already_sorted_needs_no_moves() {
        let box_slots = container(&[
            (300, Some("minecraft:apple"), 1, 64),
            (301, Some("minecraft:stone"), 1, 64),
        ]);
        assert_eq!(
            sorted_container_assignment(&box_slots),
            vec![(300, 300), (301, 301)]
        );
        assert!(plan_sort_container(&box_slots).is_empty());
    }

    #[test]
    fn container_sort_guard_detects_a_lost_stack() {
        let before = container(&[
            (300, Some("minecraft:stone"), 4, 64),
            (301, Some("minecraft:apple"), 2, 64),
        ]);
        let after = container(&[
            (300, Some("minecraft:apple"), 2, 64),
            (301, Some("minecraft:stone"), 3, 64),
        ]);
        assert!(
            !container_sort_conserves(&before, &after),
            "one stone was lost"
        );
        let kept = container(&[
            (300, Some("minecraft:apple"), 2, 64),
            (301, Some("minecraft:stone"), 4, 64),
        ]);
        assert!(
            container_sort_conserves(&before, &kept),
            "a reorder keeps the totals"
        );
    }

    fn caps(pairs: &[(&str, u32)]) -> Capacities {
        pairs.iter().map(|&(i, m)| (i.to_owned(), m)).collect()
    }

    #[test]
    fn condense_merges_partial_stacks_up_to_capacity() {
        let before = inv(&[(9, "minecraft:stone", 18), (10, "minecraft:stone", 30)]);
        let plan = condensed_assignment(&before, &caps(&[("minecraft:stone", 64)]));
        assert_eq!(
            plan,
            vec![MergedSlot {
                destination: 9,
                template: 9,
                sources: vec![9, 10],
                count: 48,
                item: "minecraft:stone".into(),
            }],
            "18 + 30 stone merge into one 48 stack in slot 9; slot 10 is vacated"
        );
        assert_eq!(
            plan_condense(&before, &caps(&[("minecraft:stone", 64)])).len(),
            1
        );
    }

    #[test]
    fn condense_respects_the_reported_capacity() {
        let before = inv(&[(9, "minecraft:stone", 40), (10, "minecraft:stone", 40)]);
        assert_eq!(
            condensed_assignment(&before, &caps(&[("minecraft:stone", 64)])),
            vec![
                MergedSlot {
                    destination: 9,
                    template: 9,
                    sources: vec![9, 10],
                    count: 64,
                    item: "minecraft:stone".into(),
                },
                MergedSlot {
                    destination: 10,
                    template: 10,
                    sources: vec![10],
                    count: 16,
                    item: "minecraft:stone".into(),
                },
            ],
            "the second stack spills its 16 leftover items into the next slot"
        );
    }

    #[test]
    fn condense_uses_the_host_capacity_not_a_hardcoded_64() {
        let before = inv(&[(9, "minecraft:stone", 10), (10, "minecraft:stone", 10)]);
        let plan = condensed_assignment(&before, &caps(&[("minecraft:stone", 16)]));
        assert_eq!(
            plan[0].count, 16,
            "the capacity must come from max_stack_size"
        );
        assert_eq!(plan[1].count, 4, "the remainder must not be lost");
    }

    #[test]
    fn condense_orders_by_item_id_and_locks_the_hotbar() {
        let before = inv(&[
            (0, "minecraft:stick", 1),
            (9, "minecraft:stone", 10),
            (10, "minecraft:apple", 3),
            (11, "minecraft:stone", 20),
        ]);
        let c = caps(&[("minecraft:apple", 64), ("minecraft:stone", 64)]);
        let plan = condensed_assignment(&before, &c);
        assert!(
            plan.iter().all(|m| m.destination >= MAIN_FIRST),
            "no hotbar destination"
        );
        assert_eq!(plan[0].item, "minecraft:apple", "apple sorts before stone");
        assert_eq!(plan[0].destination, 9);
        assert_eq!(plan[0].count, 3);
        assert_eq!(plan[1].item, "minecraft:stone");
        assert_eq!(plan[1].destination, 10);
        assert_eq!(plan[1].count, 30);
        assert_eq!(plan[1].sources, vec![9, 11], "the two stone stacks merge");
    }

    #[test]
    fn condense_already_full_stack_is_no_change() {
        let before = inv(&[(9, "minecraft:stone", 64)]);
        let c = caps(&[("minecraft:stone", 64)]);
        assert_eq!(condensed_assignment(&before, &c)[0].count, 64);
        assert!(
            plan_condense(&before, &c).is_empty(),
            "a lone full stack is already condensed"
        );
    }

    #[test]
    fn condense_guard_ignores_the_locked_hotbar() {
        let before = inv(&[
            (0, "minecraft:stick", 1),
            (9, "minecraft:stone", 18),
            (10, "minecraft:stone", 30),
        ]);
        let c = caps(&[("minecraft:stone", 64)]);
        let plan = condensed_assignment(&before, &c);
        assert!(
            condense_conserves(&before, &plan),
            "the locked hotbar is outside the sort, so it must not fail the guard"
        );
    }

    #[test]
    fn condense_guard_detects_a_lost_contribution() {
        let before = inv(&[(9, "minecraft:stone", 18), (10, "minecraft:stone", 30)]);
        let c = caps(&[("minecraft:stone", 64)]);
        let plan = condensed_assignment(&before, &c);
        assert!(condense_conserves(&before, &plan));
        let short = vec![MergedSlot {
            count: 47,
            ..plan[0].clone()
        }];
        assert!(
            !condense_conserves(&before, &short),
            "one lost stone must be caught"
        );
    }

    // config-rules slice: a rules file locks main slots so the sort leaves them untouched.
    // `/FROZEN` now has its own tests below; every other tag stays ignored.
    #[test]
    fn rules_parse_ignores_unknown_tags() {
        let rules = parse_rules(
            "# invtweaks slot rules\n9 /LOCKED\n11,13 /LOCKED\n12 /SOMETHING\n14 /BOGUS\n",
        );
        assert_eq!(
            rules.locked,
            [9u32, 11, 13].into_iter().collect::<BTreeSet<_>>(),
            "only /LOCKED lines mark slots the sort must leave alone"
        );
        assert!(rules.frozen.is_empty());
        assert!(rules.other.is_none());
    }

    #[test]
    fn rules_format_round_trips() {
        let rules = Rules {
            locked: [9u32, 11].into_iter().collect(),
            frozen: BTreeSet::new(),
            ..Rules::default()
        };
        let text = format_rules(&rules);
        assert_eq!(
            parse_rules(&text),
            rules,
            "a written rules file reads back the same locks"
        );
    }

    #[test]
    fn locked_slot_is_never_a_sort_source_or_destination() {
        let before = inv(&[(9, "minecraft:stone", 1), (10, "minecraft:apple", 1)]);
        let locked: BTreeSet<u32> = [9].into_iter().collect();
        let assignment = sorted_assignment_locked(&before, &locked);
        assert!(
            assignment.iter().all(|&(_, source)| source != 9),
            "the locked slot 9 must never be a source: {assignment:?}"
        );
        assert!(
            assignment.iter().all(|&(destination, _)| destination != 9),
            "the locked slot 9 must never be a destination: {assignment:?}"
        );
    }

    #[test]
    fn locked_slot_keeps_its_item_while_the_rest_sorts() {
        let before = inv(&[
            (9, "minecraft:stone", 1),
            (10, "minecraft:diamond", 1),
            (11, "minecraft:apple", 1),
        ]);
        let locked: BTreeSet<u32> = [9].into_iter().collect();
        assert_eq!(
            sorted_assignment_locked(&before, &locked),
            vec![(10, 11), (11, 10)],
            "apple and diamond swap into the unlocked slots; the locked stone in slot 9 stays put"
        );
    }

    #[test]
    fn locked_slot_is_never_a_condense_source_or_destination() {
        let before = inv(&[
            (9, "minecraft:stone", 1),
            (10, "minecraft:diamond", 2),
            (11, "minecraft:apple", 3),
        ]);
        let caps = caps(&[
            ("minecraft:apple", 64),
            ("minecraft:diamond", 64),
            ("minecraft:stone", 64),
        ]);
        let locked: BTreeSet<u32> = [9].into_iter().collect();
        let plan = condensed_assignment_locked(&before, &caps, &locked);
        assert!(
            plan.iter()
                .all(|m| m.destination != 9 && !m.sources.contains(&9)),
            "the locked slot 9 must not take part in a merge: {plan:?}"
        );
    }

    #[test]
    fn condense_guard_ignores_locked_but_catches_a_lost_movable() {
        let before = inv(&[
            (9, "minecraft:stick", 1),
            (10, "minecraft:stone", 18),
            (11, "minecraft:stone", 30),
        ]);
        let caps = caps(&[("minecraft:stone", 64)]);
        let locked: BTreeSet<u32> = [9].into_iter().collect();
        let plan = condensed_assignment_locked(&before, &caps, &locked);
        assert_eq!(plan.len(), 1, "only the two movable stones merge");
        assert_eq!(plan[0].count, 48);
        assert!(
            condense_conserves_locked(&before, &plan, &locked),
            "the locked stick in slot 9 is outside the sort and must not fail the guard"
        );
        let short = vec![MergedSlot {
            count: 47,
            ..plan[0].clone()
        }];
        assert!(
            !condense_conserves_locked(&before, &short, &locked),
            "a lost movable stone must still be caught"
        );
    }

    // --- frozen-and-other-rules slice (0.1.6) — written before the implementation ---

    #[test]
    fn frozen_rules_parse_into_their_own_set() {
        let rules = parse_rules("# rules\n9 /LOCKED\n10 /FROZEN\n11-13 /FROZEN\n14 /SOMETHING\n");
        assert_eq!(rules.locked, [9u32].into_iter().collect());
        assert_eq!(
            rules.frozen,
            [10u32, 11, 12, 13].into_iter().collect(),
            "upstream's Ruleset keeps /FROZEN slots in the locked-player-slots set"
        );
    }

    #[test]
    fn frozen_rules_format_round_trips() {
        let rules = Rules {
            locked: [9u32].into_iter().collect(),
            frozen: [10u32, 12].into_iter().collect(),
            ..Rules::default()
        };
        let text = format_rules(&rules);
        assert_eq!(
            parse_rules(&text),
            rules,
            "the written file must read back exactly"
        );
    }

    #[test]
    fn frozen_slot_is_never_a_quick_stack_source() {
        let player = inv(&[(9, "minecraft:stone", 8), (10, "minecraft:apple", 2)]);
        let container = vec![ContainerSlot::new(300, Some("minecraft:stone"), 4, 64)];
        let frozen: BTreeSet<u32> = [9].into_iter().collect();
        assert_eq!(
            plan_quick_stack(&player, &container).len(),
            1,
            "control: unfrozen stone moves"
        );
        assert!(
            plan_quick_stack_locked(&player, &container, &frozen).is_empty(),
            "a /FROZEN main slot must never be a quick-stack source"
        );
    }

    #[test]
    fn frozen_slot_is_never_a_throw_target() {
        let player = inv(&[
            (9, "minecraft:stone", 8),
            (10, "minecraft:stone", 3),
            (11, "minecraft:apple", 1),
        ]);
        let frozen: BTreeSet<u32> = [9].into_iter().collect();
        assert_eq!(throw_targets(&player, "minecraft:stone"), vec![9, 10]);
        assert_eq!(
            throw_targets_locked(&player, "minecraft:stone", &frozen),
            vec![10],
            "a /FROZEN stack must survive a throw-all"
        );
    }

    #[test]
    fn frozen_slot_is_excluded_from_sort_and_condense() {
        let rules = Rules {
            locked: BTreeSet::new(),
            frozen: [9u32].into_iter().collect(),
            ..Rules::default()
        };
        let immutable = rules.immutable();
        let before = inv(&[
            (9, "minecraft:stone", 8),
            (10, "minecraft:apple", 1),
            (11, "minecraft:stone", 2),
        ]);
        let assignment = sorted_assignment_locked(&before, &immutable);
        assert!(
            !assignment.iter().any(|(d, s)| *d == 9 || *s == 9),
            "/FROZEN slot 9 must be neither a sort source nor a destination: {assignment:?}"
        );
        let mut caps = Capacities::new();
        caps.insert("minecraft:stone".to_owned(), 64);
        let plan = plan_condense_locked(&before, &caps, &immutable);
        assert!(
            !plan
                .iter()
                .any(|m| m.destination == 9 || m.sources.contains(&9)),
            "/FROZEN slot 9 must not take part in a merge: {plan:?}"
        );
    }

    #[test]
    fn frozen_totals_and_condense_guards_stay_intact() {
        let player = inv(&[(9, "minecraft:stone", 8), (10, "minecraft:apple", 2)]);
        let container = vec![ContainerSlot::new(300, Some("minecraft:stone"), 4, 64)];
        assert!(quick_stack_conserves(
            &player, &container, &player, &container
        ));
        let lost = vec![ContainerSlot::new(300, Some("minecraft:stone"), 3, 64)];
        assert!(
            !quick_stack_conserves(&player, &container, &player, &lost),
            "the quick-stack guard must still catch a lost item"
        );
        let rules = Rules {
            locked: BTreeSet::new(),
            frozen: [9u32].into_iter().collect(),
            ..Rules::default()
        };
        let immutable = rules.immutable();
        let mut caps = Capacities::new();
        caps.insert("minecraft:apple".to_owned(), 64);
        let before = inv(&[
            (9, "minecraft:stone", 8),
            (10, "minecraft:apple", 1),
            (11, "minecraft:apple", 1),
        ]);
        let plan = plan_condense_locked(&before, &caps, &immutable);
        assert!(
            condense_conserves_locked(&before, &plan, &immutable),
            "the movable-only condense guard must still accept a clean merge"
        );
        let short = vec![MergedSlot {
            count: 0,
            ..plan[0].clone()
        }];
        assert!(
            !condense_conserves_locked(&before, &short, &immutable),
            "the condense guard must still catch a lost movable stack"
        );
    }

    // Per-container sort-range override (upstream `ContOverride.sortRange`): a
    // container slot outside the override range is never a sort source and never
    // a destination, so the slots beyond the range keep their original stacks.
    #[test]
    fn override_parse_reads_a_container_range() {
        let rules = parse_rules("300-302 /CONTAINER\n");
        assert_eq!(
            rules.container_range,
            Some((300, 302)),
            "the /CONTAINER line must record its range"
        );
    }

    #[test]
    fn override_format_round_trips() {
        let rules = Rules {
            container_range: Some((300, 302)),
            ..Rules::default()
        };
        let text = format_rules(&rules);
        assert!(text.contains("300-302 /CONTAINER"), "formatted: {text}");
        assert_eq!(parse_rules(&text).container_range, Some((300, 302)));
    }

    #[test]
    fn override_narrows_the_container_sort_to_the_range() {
        let box_slots = container(&[
            (300, Some("minecraft:stone"), 1, 64),
            (301, Some("minecraft:apple"), 1, 64),
            (302, Some("minecraft:diamond"), 1, 64),
            (303, Some("minecraft:coal"), 1, 64),
            (304, Some("minecraft:iron_ingot"), 1, 64),
        ]);
        let assignment = sorted_container_assignment_in_range(&box_slots, Some((300, 302)));
        assert_eq!(
            assignment,
            vec![(300, 301), (301, 302), (302, 300)],
            "only 300-302 may move: apple,diamond,stone"
        );
    }

    #[test]
    fn override_never_makes_a_slot_outside_the_range_a_destination() {
        let box_slots = container(&[
            (300, Some("minecraft:stone"), 1, 64),
            (303, Some("minecraft:apple"), 1, 64),
        ]);
        let assignment = sorted_container_assignment_in_range(&box_slots, Some((300, 302)));
        assert_eq!(
            assignment,
            vec![(300, 300)],
            "slot 303 is outside the range and must keep its apple"
        );
    }

    #[test]
    fn override_keeps_the_totals_guard_working() {
        let before = container(&[
            (300, Some("minecraft:stone"), 4, 64),
            (303, Some("minecraft:apple"), 2, 64),
        ]);
        let lost = container(&[(300, Some("minecraft:stone"), 4, 64)]);
        assert!(
            !container_sort_conserves(&before, &lost),
            "a stack lost outside the range is still a lost stack"
        );
    }

    // /OTHER fallback order and A1-C9 grid syntax (topup slice 0.1.8). Upstream
    // Utils.gridSpecToSlots + Ruleset.compile + Sorting.playerSortServer; the
    // bytecode derivation is in ports/_shared/evidence/invtweaks/other-gate.log.
    #[test]
    fn grid_spec_parses_rows_columns_and_cells() {
        assert_eq!(
            parse_grid_spec("A", GridRole::Category),
            Some((9..=17).collect()),
            "row A is the first main-inventory row"
        );
        assert_eq!(
            parse_grid_spec("5", GridRole::Category),
            Some(vec![4, 31, 22, 13]),
            "a bare column number is the column D..A (hotbar first), upstream's directedRangeInclusive(3, 0)"
        );
        assert_eq!(
            parse_grid_spec("D5", GridRole::Category),
            Some(vec![4]),
            "D5 is hotbar column 5"
        );
        assert_eq!(
            parse_grid_spec("A5", GridRole::Category),
            Some(vec![13]),
            "A5 is main row 1, column 5"
        );
    }

    #[test]
    fn grid_spec_parses_ranges_and_order_suffixes() {
        assert_eq!(
            parse_grid_spec("A1-B2", GridRole::Category),
            Some(vec![9, 10, 18, 19]),
            "a range is read row by row"
        );
        assert_eq!(
            parse_grid_spec("A1-B2v", GridRole::Category),
            Some(vec![9, 18, 10, 19]),
            "the v suffix iterates columns first"
        );
        assert_eq!(
            parse_grid_spec("A1-B2r", GridRole::Category),
            Some(vec![19, 18, 10, 9]),
            "the r suffix reverses the list"
        );
        assert_eq!(
            parse_grid_spec("A1-B2rv", GridRole::Category),
            Some(vec![19, 10, 18, 9]),
            "rv is the reverse of the vertical order (upstream rewrites it to vr)"
        );
    }

    #[test]
    fn grid_spec_fallback_always_names_the_whole_grid() {
        for spec in ["A", "5", "A5", "A1-C9", "D9-A1", "B3", "A1-B2r"] {
            let slots = parse_grid_spec(spec, GridRole::Fallback)
                .unwrap_or_else(|| panic!("{spec} must parse as a fallback spec"));
            let mut sorted = slots.clone();
            sorted.sort_unstable();
            assert_eq!(
                sorted,
                (0..36).collect::<Vec<u32>>(),
                "{spec} /OTHER must name the whole player grid exactly once"
            );
        }
        assert_eq!(
            parse_grid_spec("D9-A1", GridRole::Fallback).unwrap()[..4],
            [8, 7, 6, 5],
            "the fallback spec still decides the direction"
        );
        assert_eq!(
            parse_grid_spec("D9-A1v", GridRole::Fallback).unwrap()[..4],
            [8, 35, 26, 17],
            "vertical fallback iterates columns first"
        );
    }

    #[test]
    fn grid_spec_refuses_what_upstream_refuses() {
        assert!(
            parse_grid_spec("A1", GridRole::Category).is_some(),
            "the control: a valid spec parses"
        );
        for spec in ["", "E1", "A0", "A1-", "A1-B2-C3", "X", "A1-B"] {
            assert_eq!(
                parse_grid_spec(spec, GridRole::Category),
                None,
                "{spec:?} is not a valid grid spec"
            );
        }
    }

    #[test]
    fn other_rules_parse_and_format_round_trip() {
        let rules = parse_rules("A1-C9 /OTHER\n");
        assert_eq!(
            rules.other.as_deref(),
            Some("A1-C9"),
            "the /OTHER line is kept as written"
        );
        let text = format_rules(&rules);
        assert!(text.contains("A1-C9 /OTHER"), "formatted: {text}");
        assert_eq!(parse_rules(&text), rules, "a written /OTHER must read back");
        let bad = parse_rules("A1-B2-C3 /OTHER\n");
        assert!(
            bad.other.is_none(),
            "a malformed spec is skipped, never stored"
        );
        // Upstream quirk, kept faithfully: any two-character single token is
        // accepted for the fallback and means the whole grid (the length check
        // returns before the cell is validated).
        let quirk = parse_rules("ZZ /OTHER\n");
        assert_eq!(quirk.other.as_deref(), Some("ZZ"));
        assert_eq!(quirk.other_order(), Some((9..=35).collect()));
    }

    #[test]
    fn other_order_is_the_grid_order_without_the_hotbar() {
        assert_eq!(
            parse_rules("A1-D9 /OTHER\n").other_order(),
            Some((9..=35).collect())
        );
        let reversed = parse_rules("D9-A1 /OTHER\n").other_order().unwrap();
        assert_eq!(reversed.first(), Some(&35));
        assert_eq!(reversed.last(), Some(&9));
        assert_eq!(parse_rules("").other_order(), None);
    }

    #[test]
    fn locked_rules_accept_upstream_grid_syntax() {
        let rules = parse_rules("A1-B2 /LOCKED\nD /FROZEN\n");
        assert_eq!(rules.locked, [9u32, 10, 18, 19].into_iter().collect());
        assert_eq!(
            rules.frozen,
            (0..=8).collect::<BTreeSet<u32>>(),
            "row D is the hotbar"
        );
        let numeric = parse_rules("9 /LOCKED\n");
        assert_eq!(numeric.locked, [9u32].into_iter().collect());
    }

    #[test]
    fn other_order_controls_the_sort_destinations() {
        let before = inv(&[(9, "minecraft:stone", 1), (10, "minecraft:apple", 1)]);
        let order: Vec<u32> = (9..=35).rev().collect();
        assert_eq!(
            sorted_assignment_ordered(&before, &BTreeSet::new(), Some(&order)),
            vec![(35, 10), (34, 9)],
            "the lowest-id stack takes the first destination the order names"
        );
    }

    #[test]
    fn other_order_controls_the_condense_destinations() {
        let before = inv(&[(9, "minecraft:stone", 18), (10, "minecraft:stone", 30)]);
        let caps = caps(&[("minecraft:stone", 64)]);
        let order: Vec<u32> = (9..=35).rev().collect();
        let plan = plan_condense_ordered(&before, &caps, &BTreeSet::new(), Some(&order));
        assert_eq!(plan.len(), 1, "the two stones merge into one stack");
        assert_eq!(
            plan[0].destination, 35,
            "the merged stack goes to the first destination the order names"
        );
    }

    #[test]
    fn other_order_never_moves_the_hotbar_or_locked_slots() {
        let before = inv(&[(9, "minecraft:stone", 1), (10, "minecraft:apple", 1)]);
        let order: Vec<u32> = (0..=35).rev().collect();
        let locked: BTreeSet<u32> = [9].into_iter().collect();
        assert_eq!(
            sorted_assignment_ordered(&before, &locked, Some(&order)),
            vec![(35, 10)],
            "the hotbar and the locked slot are never destinations"
        );
    }

    #[test]
    fn no_other_keeps_the_ascending_default_order() {
        let before = inv(&[
            (10, "minecraft:apple", 2),
            (12, "minecraft:stone", 8),
            (14, "minecraft:stone", 30),
        ]);
        assert_eq!(
            sorted_assignment_ordered(&before, &BTreeSet::new(), None),
            sorted_assignment(&before),
            "without /OTHER the destination order is the ascending main inventory"
        );
        let caps = caps(&[("minecraft:stone", 64)]);
        assert_eq!(
            condensed_assignment_ordered(&before, &caps, &BTreeSet::new(), None),
            condensed_assignment(&before, &caps),
            "without /OTHER the condense destinations are the ascending main inventory"
        );
    }
}
