//! Inventory HUD Tweaks for Horizon — the one `impl Hooks` at the crate root.
//!
//! A port of Inventory Tweaks - ReFoxed (JDKDigital/InvTweaksRefoxed, Apache-2.0).
//! Upstream's headline mechanic is server-side inventory sorting: the client sends
//! a sort packet and the server reorders the player's main inventory while the
//! hotbar stays locked. This package exposes the same mechanic as a chat command,
//! because the pin exposes no stamped client-to-server keybind action, and keeps
//! the pure ordering rule in [`runtime`] so it is unit-testable without a game.
//!
//! The slot numbers are the game's `Inventory` numbers that `ctl inventory` also
//! reports: 0..=8 the hotbar (locked here, upstream's default `D /LOCKED`), and
//! 9..=35 the main inventory that is sorted into item-id order (upstream's `MOD`
//! sort order; the default `CREATIVE` needs a client-only creative-tab order that
//! the server-side hook has no access to). Partial stacks of the same item are
//! first condensed up to the item's stamped `ItemsHost::max_stack_size`.

pub mod runtime;

use std::collections::{BTreeMap, BTreeSet};

use mod_api::{
    self, Command, ConfigPath, Flow, Hooks, HostTransaction, ItemPlace, ItemResource, ItemStack,
    MenuRef, MenuSlotBacking, PlayerCommandEvent, PlayerRef, RegisterCommandsEvent, ServerHost,
    Text,
};

use crate::runtime::{
    Capacities, ContainerSlot, GridRole, MAIN_FIRST, MAIN_LAST, Occupied, Rules,
    condense_conserves_locked, condensed_assignment_ordered, container_sort_conserves,
    format_rules, parse_grid_spec, parse_rules, plan_condense_ordered, plan_quick_stack_locked,
    quick_stack_conserves, remaining_count, same_totals, sorted_container_assignment_in_range,
    throw_conserves_others, throw_targets_locked,
};

/// The per-world rules file, relative to `horizon-mod-data/invtweaks/`. Upstream
/// keeps its ruleset in `config/invtweaks.cfg`; at this pin the mod-owned,
/// save-scoped bulk-data file is the closest stamped surface, and it travels
/// with the save exactly as upstream's config travels with the installation.
const RULES_FILE: &str = "rules.txt";

/// Read the slot rules from the world data file. A missing, refused or
/// malformed file means "no locks", which is the default hotbar-only behaviour
/// of the earlier slices — a failed read must never stop the sort.
fn load_rules(host: &dyn ServerHost) -> Rules {
    let Ok(path) = ConfigPath::new(RULES_FILE) else {
        return Rules::default();
    };
    match host.world_data_files().read(&path) {
        Ok(bytes) => parse_rules(&String::from_utf8_lossy(&bytes)),
        Err(_) => Rules::default(),
    }
}

/// Atomically replace the world rules file. `ConfigFiles::write` makes missing
/// folders and never exposes a half-written file to a reader.
fn save_rules(host: &dyn ServerHost, rules: &Rules) -> bool {
    let Ok(path) = ConfigPath::new(RULES_FILE) else {
        return false;
    };
    host.world_data_files()
        .write(&path, format_rules(rules).as_bytes())
        .is_ok()
}

#[derive(Default)]
struct Mod;

/// The current contents of a player's `Inventory` slots in the pure rule's shape.
fn snapshot(host: &dyn ServerHost, player: &PlayerRef) -> Option<Vec<Occupied>> {
    let slots = player.inventory_slots(host)?;
    Some(
        slots
            .iter()
            .map(|(slot, stack)| {
                Occupied::new(*slot, stack.item().id(host).as_str(), stack.count())
            })
            .collect(),
    )
}

/// Per-item slot capacities for the condensed sort, read from the stamped
/// `ItemsHost::max_stack_size` (side both, reachable from the command hook).
/// An unknown item is left out, so the pure rule never caps or merges it.
fn capacities(host: &dyn ServerHost, player: &PlayerRef) -> Capacities {
    let mut caps = Capacities::new();
    if let Some(slots) = player.inventory_slots(host) {
        for (_, stack) in &slots {
            let item = stack.item();
            if let Some(max) = host.max_stack_size(item) {
                caps.insert(item.id(host).as_str().to_owned(), max);
            }
        }
    }
    caps
}

/// Put every saved stack back after a write refusal or a failed totals guard.
fn restore(host: &mut dyn ServerHost, player: &PlayerRef, saved: &BTreeMap<u32, ItemStack>) {
    for (&slot, stack) in saved {
        let _ = player.set_inventory_slot(host, slot, Some(stack.clone()));
    }
}

/// The open container's own storage slots, lowest menu index first. A menu also
/// lists the player's inventory and hotbar; those backings are skipped so a
/// stack is never treated as a container slot it is moved into from itself.
fn container_snapshot(host: &dyn ServerHost, menu: MenuRef) -> Vec<ContainerSlot> {
    let mut slots = Vec::new();
    for index in 0..menu.slot_count(host).unwrap_or(0) {
        let Some(backing) = menu.slot_backing(host, index) else {
            continue;
        };
        if matches!(
            backing,
            MenuSlotBacking::Player(_)
                | MenuSlotBacking::CraftGrid(_)
                | MenuSlotBacking::CraftResult
        ) {
            continue;
        }
        let Some(stack) = menu.slot(host, index) else {
            continue;
        };
        let Some(stack) = stack else {
            slots.push(ContainerSlot::new(index, None, 0, 64));
            continue;
        };
        let item = stack.item().id(host).as_str().to_owned();
        let count = stack.count();
        let max = menu
            .slot_holds(host, index, &stack)
            .unwrap_or(64)
            .max(count);
        slots.push(ContainerSlot::new(index, Some(&item), count, max));
    }
    slots
}

impl Mod {
    /// `/invtweaks sort`: the server half of upstream's sort packet, including
    /// the condensing of equal partial stacks up to the item's reported cap.
    fn sort(&self, host: &mut dyn ServerHost, event: &mut PlayerCommandEvent<'_>) -> Flow {
        let Some(player) = host.player(event.player) else {
            event
                .replies
                .push(Text::literal("invtweaks: no acting player"));
            return Flow::Cancel;
        };
        let Some(before) = snapshot(host, &player) else {
            event
                .replies
                .push(Text::literal("invtweaks: inventory unavailable"));
            return Flow::Cancel;
        };
        // The per-world rules file marks main slots `/LOCKED` and `/FROZEN`.
        // Upstream's `Sorting.lockedPlayerSlots` merges both, so neither is read
        // nor written by the sort; the hotbar stays locked regardless.
        let rules = load_rules(host);
        let immutable = rules.immutable();
        // Upstream's `/OTHER` fallback decides the order the remaining stacks
        // fill (never the set: every fallback spec normalises to the whole grid).
        let order = rules.other_order();

        // Condensing equal stacks is part of upstream's sort. The per-item cap
        // is the stamped `ItemsHost::max_stack_size`; the pure plan merges up to
        // it, orders by item id and packs into the ordered unlocked main slots.
        let caps = capacities(host, &player);
        let assignment = condensed_assignment_ordered(&before, &caps, &immutable, order.as_deref());
        let moves = plan_condense_ordered(&before, &caps, &immutable, order.as_deref());
        if moves.is_empty() {
            let note = if immutable.is_empty() {
                String::new()
            } else {
                format!(" ({} slot(s) locked)", immutable.len())
            };
            event.replies.push(Text::literal(format!(
                "invtweaks: sorted 0 stacks (already in order){note}"
            )));
            return Flow::Cancel;
        }
        // Refuse a plan that would create or lose items before writing anything.
        if !condense_conserves_locked(&before, &assignment, &immutable) {
            event.replies.push(Text::literal(
                "invtweaks: condense guard refused; nothing moved",
            ));
            return Flow::Cancel;
        }

        // Save every movable stack before touching any slot: a destination can
        // still hold a source stack of another merge, so writes come from the
        // saved snapshots, never from a slot already modified. Locked slots are
        // excluded from BOTH the writes and the clear-the-sources pass below.
        let mut saved: BTreeMap<u32, ItemStack> = BTreeMap::new();
        let slots = player.inventory_slots(host).unwrap_or_default();
        for (slot, stack) in &slots {
            if (MAIN_FIRST..=MAIN_LAST).contains(slot) && !immutable.contains(slot) {
                saved.insert(*slot, stack.clone());
            }
        }

        // Write EVERY destination. The template stack keeps its components; the
        // merged count is set explicitly (the SDK refuses a zero count, but
        // every merged count here is at least one).
        for merged in &assignment {
            let Some(stack) = saved.get(&merged.template).cloned() else {
                restore(host, &player, &saved);
                event.replies.push(Text::literal(
                    "invtweaks: a slot refused a stack; inventory restored",
                ));
                return Flow::Cancel;
            };
            let mut stack = stack;
            if stack.set_count(merged.count).is_err()
                || player
                    .set_inventory_slot(host, merged.destination, Some(stack))
                    .is_err()
            {
                restore(host, &player, &saved);
                event.replies.push(Text::literal(
                    "invtweaks: a slot refused a stack; inventory restored",
                ));
                return Flow::Cancel;
            }
        }
        // Sources that are no longer destinations are the vacated gaps (for
        // example the second half of a merged pair).
        let destinations: BTreeSet<u32> = assignment.iter().map(|m| m.destination).collect();
        for &source in saved.keys() {
            if !destinations.contains(&source)
                && player.set_inventory_slot(host, source, None).is_err()
            {
                restore(host, &player, &saved);
                event.replies.push(Text::literal(
                    "invtweaks: a slot refused clearing; inventory restored",
                ));
                return Flow::Cancel;
            }
        }

        // Upstream `Utils.totals` guard: never accept a reorder that changed how
        // many of any item the player holds. A refused write can lose a stack.
        let Some(after) = snapshot(host, &player) else {
            restore(host, &player, &saved);
            event.replies.push(Text::literal(
                "invtweaks: inventory vanished during the sort; restored",
            ));
            return Flow::Cancel;
        };
        if !same_totals(&before, &after) {
            restore(host, &player, &saved);
            event.replies.push(Text::literal(
                "invtweaks: item counts changed; inventory restored",
            ));
            return Flow::Cancel;
        }

        let note = if immutable.is_empty() {
            String::new()
        } else {
            format!(" ({} slot(s) locked)", immutable.len())
        };
        let other_note = if order.is_some() {
            " (/OTHER order)"
        } else {
            ""
        };
        event.replies.push(Text::literal(format!(
            "invtweaks: sorted {} stacks into slots 9-35{note}{other_note}",
            moves.len()
        )));
        Flow::Cancel
    }

    /// `/invtweaks throw <item:id>`: the server half of upstream's `ThrowAll`
    /// (Ctrl+Shift+drop a stack throws every stack of that item in the same
    /// inventory). The pin stamps `PlayerRef::drop_stack`, which throws a
    /// caller-owned stack from the player's eyes and takes nothing from a slot,
    /// so the stacks are taken out with `set_inventory_slot` first. A refused
    /// toss returns the untouched stack and is put back into its own slot.
    fn throw(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerCommandEvent<'_>,
        target: &str,
    ) -> Flow {
        let Some(player) = host.player(event.player) else {
            event
                .replies
                .push(Text::literal("invtweaks: no acting player"));
            return Flow::Cancel;
        };
        let Some(before) = snapshot(host, &player) else {
            event
                .replies
                .push(Text::literal("invtweaks: inventory unavailable"));
            return Flow::Cancel;
        };
        // Upstream's ThrowAll walks `QuickStack.playerSlots`, which has already
        // removed `/LOCKED` and `/FROZEN` slots through `lockedPlayerSlots`.
        let immutable = load_rules(host).immutable();
        let targets = throw_targets_locked(&before, target, &immutable);
        if targets.is_empty() {
            event.replies.push(Text::literal(format!(
                "invtweaks: no {target} stacks to throw"
            )));
            return Flow::Cancel;
        }

        // Take every target stack out first. `drop_stack` never reaches into the
        // inventory itself; it throws the stack the caller hands it.
        let slots = player.inventory_slots(host).unwrap_or_default();
        let mut saved: BTreeMap<u32, ItemStack> = BTreeMap::new();
        for (slot, stack) in &slots {
            if targets.contains(slot) {
                saved.insert(*slot, stack.clone());
            }
        }
        for &slot in &targets {
            if player.set_inventory_slot(host, slot, None).is_err() {
                restore(host, &player, &saved);
                event.replies.push(Text::literal(
                    "invtweaks: a slot refused clearing; inventory restored",
                ));
                return Flow::Cancel;
            }
        }

        let mut thrown = 0usize;
        let mut refused = 0usize;
        for (&slot, stack) in &saved {
            match player.drop_stack(host, stack.clone(), true) {
                Ok(None) => thrown += 1,
                _ => {
                    // A refused toss returns the untouched stack; put back only
                    // this one, never one that is already in the world.
                    let _ = player.set_inventory_slot(host, slot, Some(stack.clone()));
                    refused += 1;
                }
            }
        }
        if refused > 0 {
            event.replies.push(Text::literal(format!(
                "invtweaks: threw {thrown} stacks of {target}; {refused} refused and put back"
            )));
            return Flow::Cancel;
        }

        let Some(after) = snapshot(host, &player) else {
            event.replies.push(Text::literal(
                "invtweaks: inventory vanished after the throw",
            ));
            return Flow::Cancel;
        };
        if remaining_count(&after, target) != 0 || !throw_conserves_others(&before, &after, target)
        {
            // The thrown stacks are already in the world; re-adding them would
            // duplicate items, so report the mismatch without touching slots.
            event.replies.push(Text::literal(
                "invtweaks: throw guard refused; stacks already in the world",
            ));
            return Flow::Cancel;
        }

        event.replies.push(Text::literal(format!(
            "invtweaks: threw {thrown} stacks of {target}"
        )));
        Flow::Cancel
    }

    /// `/invtweaks quickstack`: the server half of upstream's `QuickStack`
    /// (the button on an open container). The stamped surface gives the acting
    /// player's open container through `PlayerRef::container_menu`, its slots
    /// through `MenuRef::slot`/`slot_backing`/`slot_holds`, and a transactional
    /// write through `ItemPlace::MenuSlot::{insert}`. Only the container's own
    /// storage slots count: the menu's player-inventory slots are skipped, so a
    /// stack is never moved from a slot into itself.
    fn quick_stack(&self, host: &mut dyn ServerHost, event: &mut PlayerCommandEvent<'_>) -> Flow {
        let Some(player) = host.player(event.player) else {
            event
                .replies
                .push(Text::literal("invtweaks: no acting player"));
            return Flow::Cancel;
        };
        let Some(before_player) = snapshot(host, &player) else {
            event
                .replies
                .push(Text::literal("invtweaks: inventory unavailable"));
            return Flow::Cancel;
        };
        let Some(menu) = player.container_menu(host) else {
            event
                .replies
                .push(Text::literal("invtweaks: no supported open container"));
            return Flow::Cancel;
        };

        let before_box = container_snapshot(host, menu);

        // `QuickStack.playerSlots` filters by `Sorting.lockedPlayerSlots`, which
        // merges `/FROZEN` into `/LOCKED`, so a frozen slot is never a source.
        let rules = load_rules(host);
        let moves = plan_quick_stack_locked(&before_player, &before_box, &rules.immutable());
        if moves.is_empty() {
            let note = if rules.frozen.is_empty() {
                String::new()
            } else {
                format!(" ({} slot(s) frozen)", rules.frozen.len())
            };
            event.replies.push(Text::literal(format!(
                "invtweaks: quick-stacked 0 stacks (nothing matched){note}"
            )));
            return Flow::Cancel;
        }

        // One transaction covers both sides: a refused container write aborts
        // the player-side takes with it, so no item is ever left in the air.
        let applied: Result<usize, &'static str> = host.transaction(|host, tx| {
            let slots = player.inventory_slots(host).ok_or("no inventory")?;
            for m in &moves {
                let stack = slots
                    .iter()
                    .find(|(slot, _)| *slot == m.source)
                    .map(|(_, stack)| stack)
                    .ok_or("no source stack")?;
                let left = stack.count().saturating_sub(m.amount);
                // A fully moved stack clears its slot: the SDK refuses a stack
                // with count 0, so `set_count` is only for a partial take.
                let next = if left == 0 {
                    None
                } else {
                    let mut reduced = stack.clone();
                    reduced.set_count(left).map_err(|_| "bad count")?;
                    Some(reduced)
                };
                if player.set_inventory_slot(host, m.source, next).is_err() {
                    return Err("player slot refused");
                }
                let place = ItemPlace::MenuSlot {
                    menu,
                    slot: m.target,
                };
                let moved = place.insert(host, tx, &ItemResource::of(stack), m.amount);
                if moved != m.amount {
                    return Err("container insert refused");
                }
            }
            Ok(moves.len())
        });
        let count = match applied {
            Ok(count) => count,
            Err(why) => {
                event.replies.push(Text::literal(format!(
                    "invtweaks: quick-stack refused ({why}); nothing moved"
                )));
                return Flow::Cancel;
            }
        };

        // Journal guard: re-read both sides and refuse to claim a move that
        // created, lost or spilled an item. Writes are already committed, so
        // this is a report, not a silent acceptance.
        let Some(after_player) = snapshot(host, &player) else {
            event.replies.push(Text::literal(
                "invtweaks: inventory vanished after the quick-stack",
            ));
            return Flow::Cancel;
        };
        let after_box = container_snapshot(host, menu);
        if !quick_stack_conserves(&before_player, &before_box, &after_player, &after_box) {
            event.replies.push(Text::literal(
                "invtweaks: quick-stack guard refused; item counts changed",
            ));
            return Flow::Cancel;
        }

        event.replies.push(Text::literal(format!(
            "invtweaks: quick-stacked {count} stacks into the container"
        )));
        Flow::Cancel
    }

    /// `/invtweaks sortcontainer`: the server half of upstream's `PacketSortInv`
    /// external / under-cursor sort. The acting player's open container's own
    /// slots are reordered into item-id order; the player's inventory and hotbar
    /// are never touched. The container's player-backed slots (the menu's own
    /// inventory rows) are skipped by [`container_snapshot`], so only the
    /// external container's storage is sorted.
    fn sort_container(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerCommandEvent<'_>,
    ) -> Flow {
        let Some(player) = host.player(event.player) else {
            event
                .replies
                .push(Text::literal("invtweaks: no acting player"));
            return Flow::Cancel;
        };
        let Some(menu) = player.container_menu(host) else {
            event
                .replies
                .push(Text::literal("invtweaks: no supported open container"));
            return Flow::Cancel;
        };

        // Upstream's `ContOverride.sortRange`: a per-world override narrows which
        // container slots the sort may read from and write to. Slots outside the
        // range keep their stacks, and the totals guard below still runs over the
        // whole container.
        let range = load_rules(host).container_range;
        let before_box = container_snapshot(host, menu);
        let assignment = sorted_container_assignment_in_range(&before_box, range);
        let moves: Vec<(usize, usize)> = assignment
            .iter()
            .copied()
            .filter(|(destination, source)| destination != source)
            .collect();
        let scope = match range {
            Some((low, high)) => format!(" (override {low}-{high})"),
            None => String::new(),
        };
        if moves.is_empty() {
            event.replies.push(Text::literal(format!(
                "invtweaks: sorted 0 container stacks (already in order){scope}"
            )));
            return Flow::Cancel;
        }

        // Save every occupied stack the assignment actually recycles: the
        // assignment is a permutation cycle, so a destination may still hold the
        // stack meant for another slot. Only these slots are cleared, so a stack
        // outside a `/CONTAINER` override range is never touched (clearing every
        // occupied slot while re-inserting only in-range destinations lost the
        // out-of-range stacks — the totals guard caught it in game).
        let touched: BTreeSet<usize> = assignment
            .iter()
            .flat_map(|(destination, source)| [*destination, *source])
            .collect();
        let mut saved: BTreeMap<usize, ItemStack> = BTreeMap::new();
        for slot in &before_box {
            if slot.item.is_some() && touched.contains(&slot.slot) {
                match menu.slot(host, slot.slot) {
                    Some(Some(stack)) => {
                        saved.insert(slot.slot, stack);
                    }
                    _ => {
                        event.replies.push(Text::literal(
                            "invtweaks: a container slot vanished before the sort",
                        ));
                        return Flow::Cancel;
                    }
                }
            }
        }

        // Both legs live in one transaction: a refused clear or insert rolls
        // every write back, so a partial permutation can never lose a stack.
        let applied: Result<usize, &'static str> = host.transaction(|host, tx| {
            for slot in saved.keys() {
                let place = ItemPlace::MenuSlot { menu, slot: *slot };
                let stack = saved.get(slot).ok_or("missing saved stack")?;
                let amount = place.amount(host);
                if amount == 0
                    || place.extract(host, tx, &ItemResource::of(stack), amount) != amount
                {
                    return Err("container clear refused");
                }
            }
            for (destination, source) in &assignment {
                let stack = saved.get(source).ok_or("missing source stack")?;
                let place = ItemPlace::MenuSlot {
                    menu,
                    slot: *destination,
                };
                if place.insert(host, tx, &ItemResource::of(stack), stack.count()) != stack.count()
                {
                    return Err("container insert refused");
                }
            }
            Ok(moves.len())
        });
        let count = match applied {
            Ok(count) => count,
            Err(why) => {
                event.replies.push(Text::literal(format!(
                    "invtweaks: container sort refused ({why}); nothing moved"
                )));
                return Flow::Cancel;
            }
        };

        // Totals guard: the container must hold exactly the same items after
        // the permutation. Writes are committed here, so this is a report.
        let after_box = container_snapshot(host, menu);
        if !container_sort_conserves(&before_box, &after_box) {
            event.replies.push(Text::literal(
                "invtweaks: container sort guard refused; item counts changed",
            ));
            return Flow::Cancel;
        }

        event.replies.push(Text::literal(format!(
            "invtweaks: sorted {count} container stacks into item-id order{scope}"
        )));
        Flow::Cancel
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Upstream's three sort keybinds have no stamped client-to-server action at
    /// this pin, so the same server rule is reached by a chat command instead.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::new("invtweaks sort"));
        event
            .commands
            .push(Command::new("invtweaks throw <item:id>"));
        event.commands.push(Command::new("invtweaks quickstack"));
        event.commands.push(Command::new("invtweaks sortcontainer"));
        event
            .commands
            .push(Command::new("invtweaks lock <slot:integer>"));
        event
            .commands
            .push(Command::new("invtweaks freeze <slot:integer>"));
        event
            .commands
            .push(Command::new("invtweaks container <range:word>"));
        event
            .commands
            .push(Command::new("invtweaks other <spec:word>"));
        event.commands.push(Command::new("invtweaks rules"));
        event.commands.push(Command::new("invtweaks help"));
    }

    /// The command bodies. Replies go through `event.replies` (the player's chat),
    /// which is the parsed readout the in-game harness asserts on.
    fn player_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerCommandEvent<'_>,
    ) -> Flow {
        let words: Vec<&str> = event.command.split_whitespace().collect();
        match words.as_slice() {
            ["invtweaks", "help"] => {
                event.replies.push(Text::literal(
                    "invtweaks: /invtweaks sort — condense equal stacks and sort your main inventory; /invtweaks throw <item> — throw every stack of that item; /invtweaks quickstack — move matching stacks into the open container; /invtweaks sortcontainer — sort the open container's own slots; /invtweaks container <low-high> — narrow the container sort to a slot range; /invtweaks other <grid> — set the /OTHER fallback order (A1-C9, D9-A1, A1-C9v, ...); /invtweaks lock <slot> — lock a main slot 9-35; /invtweaks freeze <slot> — freeze a main slot (never a sort source, quick-stack source or throw target); /invtweaks rules — read the locked, frozen, container range and /OTHER back; /invtweaks help — this list",
                ));
                Flow::Cancel
            }
            ["invtweaks", "rules"] => {
                let rules = load_rules(host);
                if let Some((low, high)) = rules.container_range {
                    event.replies.push(Text::literal(format!(
                        "invtweaks: container range: {low}-{high}"
                    )));
                }
                if let Some(spec) = &rules.other {
                    event
                        .replies
                        .push(Text::literal(format!("invtweaks: other: {spec}")));
                }
                if rules.locked.is_empty()
                    && rules.frozen.is_empty()
                    && rules.container_range.is_none()
                    && rules.other.is_none()
                {
                    event.replies.push(Text::literal(
                        "invtweaks: no slots locked, frozen, ranged or /OTHER",
                    ));
                } else {
                    for (slots, tag) in [(&rules.locked, "locked"), (&rules.frozen, "frozen")] {
                        if slots.is_empty() {
                            continue;
                        }
                        let slots = slots
                            .iter()
                            .map(u32::to_string)
                            .collect::<Vec<_>>()
                            .join(",");
                        event
                            .replies
                            .push(Text::literal(format!("invtweaks: {tag} slots: {slots}")));
                    }
                }
                Flow::Cancel
            }
            ["invtweaks", "lock", slot] => {
                let Some(slot) = slot
                    .parse::<u32>()
                    .ok()
                    .filter(|s| (MAIN_FIRST..=MAIN_LAST).contains(s))
                else {
                    event
                        .replies
                        .push(Text::literal("invtweaks: lock needs a main slot 9-35"));
                    return Flow::Cancel;
                };
                let mut rules = load_rules(host);
                rules.locked.insert(slot);
                if save_rules(host, &rules) {
                    event
                        .replies
                        .push(Text::literal(format!("invtweaks: locked slot {slot}")));
                } else {
                    event
                        .replies
                        .push(Text::literal("invtweaks: could not write the rules file"));
                }
                Flow::Cancel
            }
            ["invtweaks", "freeze", slot] => {
                let Some(slot) = slot
                    .parse::<u32>()
                    .ok()
                    .filter(|s| (MAIN_FIRST..=MAIN_LAST).contains(s))
                else {
                    event
                        .replies
                        .push(Text::literal("invtweaks: freeze needs a main slot 9-35"));
                    return Flow::Cancel;
                };
                let mut rules = load_rules(host);
                rules.frozen.insert(slot);
                if save_rules(host, &rules) {
                    event
                        .replies
                        .push(Text::literal(format!("invtweaks: froze slot {slot}")));
                } else {
                    event
                        .replies
                        .push(Text::literal("invtweaks: could not write the rules file"));
                }
                Flow::Cancel
            }
            ["invtweaks", "container", range] => {
                let parsed = match range.split_once('-') {
                    Some((low, high)) => low
                        .parse::<usize>()
                        .ok()
                        .zip(high.parse::<usize>().ok())
                        .filter(|(low, high)| low <= high),
                    None => None,
                };
                let Some((low, high)) = parsed else {
                    event.replies.push(Text::literal(
                        "invtweaks: container needs a slot range like 300-302",
                    ));
                    return Flow::Cancel;
                };
                let mut rules = load_rules(host);
                rules.container_range = Some((low, high));
                if save_rules(host, &rules) {
                    event.replies.push(Text::literal(format!(
                        "invtweaks: container sort range {low}-{high}"
                    )));
                } else {
                    event
                        .replies
                        .push(Text::literal("invtweaks: could not write the rules file"));
                }
                Flow::Cancel
            }
            ["invtweaks", "other", spec] => {
                let Some(order) = parse_grid_spec(spec, GridRole::Fallback) else {
                    event.replies.push(Text::literal(
                        "invtweaks: other needs a grid spec like A1-C9 or D9-A1",
                    ));
                    return Flow::Cancel;
                };
                let mut rules = load_rules(host);
                rules.other = Some((*spec).to_owned());
                if save_rules(host, &rules) {
                    let destinations = order
                        .iter()
                        .filter(|slot| (MAIN_FIRST..=MAIN_LAST).contains(slot))
                        .count();
                    event.replies.push(Text::literal(format!(
                        "invtweaks: /OTHER set to {spec} ({destinations} main-inventory destinations)"
                    )));
                } else {
                    event
                        .replies
                        .push(Text::literal("invtweaks: could not write the rules file"));
                }
                Flow::Cancel
            }
            ["invtweaks", "sort"] => self.sort(host, event),
            ["invtweaks", "throw", item] => self.throw(host, event, item),
            ["invtweaks", "quickstack"] => self.quick_stack(host, event),
            ["invtweaks", "sortcontainer"] => self.sort_container(host, event),
            _ => Flow::Continue,
        }
    }
}
