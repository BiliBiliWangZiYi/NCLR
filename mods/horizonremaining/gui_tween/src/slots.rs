// SPDX-License-Identifier: MIT
//! Container item motion (port of upstream `ContainerItemTween` and the same-item shake).
//!
//! Upstream reacts to the click packet it sends; Horizon exposes no such hook, so the port compares the slot
//! contents of two consecutive frames and classifies the change the same way upstream classifies the click:
//! PICKUP (one slot changed together with the carried stack), PICKUP_ALL (double-click collected matching
//! stacks into the carried stack), QUICK_CRAFT (several slots filled from the carried stack), QUICK_MOVE
//! (one source slot emptied into others) and SWAP (two slots exchanged).

use crate::ease::{Ease, punch, shake_with, tween};
use crate::settings::ItemMotion;
use std::collections::HashMap;

/// What is in a slot: a comparable item kind (item, damage, components) and a count.
pub type Content<K> = Option<(K, u32)>;

#[derive(Clone, Debug, PartialEq)]
pub enum Change<K> {
    Pickup(usize),
    Quick(usize),
    /// A stack flew from `from` to `to` while `to` visually retains `dest_before` until arrival.
    Move {
        from: usize,
        to: usize,
        stack: (K, u32),
        dest_before: Content<K>,
        is_swap: bool,
    },
    /// Double-click collect (`PICKUP_ALL`): matching items flew from `from` to the cursor.
    PickupAll {
        from: usize,
        stack: (K, u32),
    },
}

/// Classifies the difference between two frames. `before`/`after` map slot ids to contents.
pub fn classify<K: Clone + PartialEq>(
    before: &HashMap<usize, Content<K>>,
    after: &HashMap<usize, Content<K>>,
    carried_before: &Content<K>,
    carried_after: &Content<K>,
    carried_changed: bool,
) -> Vec<Change<K>> {
    let mut changed: Vec<usize> = after
        .keys()
        .filter(|s| before.get(s).is_some_and(|b| b != &after[s]))
        .copied()
        .collect();
    changed.sort_unstable();
    if changed.is_empty() {
        return Vec::new();
    }
    fn get<K>(m: &HashMap<usize, Content<K>>, s: usize) -> Option<&(K, u32)> {
        m.get(&s).and_then(|c| c.as_ref())
    }
    fn kind<K>(c: Option<&(K, u32)>) -> Option<&K> {
        c.map(|(k, _)| k)
    }
    fn count<K>(c: Option<&(K, u32)>) -> u32 {
        c.map_or(0, |(_, n)| *n)
    }
    let gained: Vec<usize> = changed
        .iter()
        .copied()
        .filter(|&s| {
            let (b, a) = (get(before, s), get(after, s));
            a.is_some() && (kind(b) != kind(a) || count(a) > count(b))
        })
        .collect();
    let lost: Vec<usize> = changed
        .iter()
        .copied()
        .filter(|&s| {
            let (b, a) = (get(before, s), get(after, s));
            b.is_some() && (kind(b) != kind(a) || count(a) < count(b))
        })
        .collect();
    // The carried stack and the slots can update in different frames, so the caller reports a recent change.
    if carried_changed {
        // PICKUP_ALL (double-click collect to cursor): carried gained count of `k`, and one or more slots
        // lost items of `k` (never gained). Distinguishes from a single-click pickup of one slot: a single
        // click while already carrying `k` places into the slot (slot gains), whereas PICKUP_ALL pulls into
        // the cursor (carried count grows from c0 > 0, or >= 2 slots lose `k` simultaneously).
        if gained.is_empty()
            && !lost.is_empty()
            && let Some((ck, c_after)) = carried_after.as_ref()
        {
            let grew_existing = carried_before
                .as_ref()
                .is_some_and(|(bk, c_before)| bk == ck && *c_after > *c_before);
            let multi_source = lost.len() >= 2 && *c_after > 0;
            if (grew_existing || multi_source)
                && lost.iter().all(|&s| kind(get(before, s)) == Some(ck))
            {
                let mut out = Vec::new();
                for &s in &lost {
                    let b_cnt = count(get(before, s));
                    let a_cnt = if kind(get(after, s)) == Some(ck) {
                        count(get(after, s))
                    } else {
                        0
                    };
                    if b_cnt > a_cnt {
                        out.push(Change::PickupAll {
                            from: s,
                            stack: (ck.clone(), b_cnt - a_cnt),
                        });
                    }
                }
                if !out.is_empty() {
                    return out;
                }
            }
        }
        // QUICK_CRAFT: the carried stack was spread over several slots.
        if gained.len() >= 2 && lost.is_empty() {
            return gained.into_iter().map(Change::Quick).collect();
        }
        // PICKUP: one slot changed with the carried stack; animate it when it still holds items.
        if changed.len() == 1 && get(after, changed[0]).is_some() {
            return vec![Change::Pickup(changed[0])];
        }
        return Vec::new();
    }
    // SWAP: two slots exchanged their contents (number keys / offhand key).
    if changed.len() == 2 {
        let (x, y) = (changed[0], changed[1]);
        if get(before, x) == get(after, y) && get(before, y) == get(after, x) {
            let mut out = Vec::new();
            if let Some(sx) = get(before, x) {
                out.push(Change::Move {
                    from: x,
                    to: y,
                    stack: sx.clone(),
                    // Upstream sets SWAP destination fake items to empty (no finish punch on landing).
                    dest_before: None,
                    is_swap: true,
                });
            }
            if let Some(sy) = get(before, y) {
                out.push(Change::Move {
                    from: y,
                    to: x,
                    stack: sy.clone(),
                    dest_before: None,
                    is_swap: true,
                });
            }
            return out;
        }
    }
    // QUICK_MOVE: one source lost items of the kind the destinations gained.
    if lost.len() == 1 && !gained.is_empty() {
        let from = lost[0];
        let Some((src_k, _)) = get(before, from) else {
            return Vec::new();
        };
        if gained
            .iter()
            .all(|&s| kind(get(after, s)) == Some(src_k) && s != from)
        {
            let mut out = Vec::new();
            for to in gained {
                let before_cnt = if kind(get(before, to)) == Some(src_k) {
                    count(get(before, to))
                } else {
                    0
                };
                let after_cnt = count(get(after, to));
                let moved = after_cnt.saturating_sub(before_cnt);
                if moved > 0 {
                    out.push(Change::Move {
                        from,
                        to,
                        stack: (src_k.clone(), moved),
                        dest_before: get(before, to).cloned(),
                        is_swap: false,
                    });
                }
            }
            return out;
        }
    }
    Vec::new()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Anim {
    Pickup(f32),
    Quick(f32),
    Finish(f32),
    /// Delayed arrival punch when an external mod (Inventory Dynamics) owns the slot-to-slot flight.
    PendingFinish(f32),
}

#[derive(Clone, Debug, PartialEq)]
struct Flight<K> {
    from_slot: usize,
    /// `None` means the flight targets the cursor (`PICKUP_ALL`).
    to_slot: Option<usize>,
    stack: (K, u32),
    tick: f32,
    rewind: bool,
}

impl<K> Flight<K> {
    fn arrival(&self) -> Option<usize> {
        if self.rewind {
            Some(self.from_slot)
        } else {
            self.to_slot
        }
    }
}

/// Running per-slot animations, flying copies and destination fake items, advanced in game ticks.
#[derive(Debug)]
pub struct SlotMotion<K> {
    anims: HashMap<usize, Anim>,
    flights: Vec<Flight<K>>,
    /// Destination slots whose visual contents are frozen to their pre-arrival stack (or `None` = empty)
    /// while flights are still en route to them (upstream `ContainerItemTween.fakeItems`).
    fake_items: HashMap<usize, Content<K>>,
    same_tick: f32,
}

impl<K> Default for SlotMotion<K> {
    fn default() -> Self {
        Self {
            anims: HashMap::new(),
            flights: Vec::new(),
            fake_items: HashMap::new(),
            same_tick: 0.0,
        }
    }
}

/// Transform of one slot's item: uniform scale about its centre and a translation in GUI pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotFx {
    pub scale: f32,
    pub offset: (f32, f32),
}

impl SlotFx {
    pub const IDENTITY: SlotFx = SlotFx {
        scale: 1.0,
        offset: (0.0, 0.0),
    };
}

impl<K: Clone + PartialEq> SlotMotion<K> {
    pub fn clear(&mut self) {
        self.anims.clear();
        self.flights.clear();
        self.fake_items.clear();
        self.same_tick = 0.0;
    }

    pub fn is_idle(&self) -> bool {
        self.anims.is_empty() && self.flights.is_empty() && self.fake_items.is_empty()
    }

    pub fn has_flights(&self) -> bool {
        !self.flights.is_empty()
    }

    /// If `slot` currently holds a visual fake item while flights are arriving, returns `Some(&content)`
    /// (`&None` means draw empty; `&Some((k, n))` means draw the old stack).
    pub fn fake_item(&self, slot: usize) -> Option<&Content<K>> {
        self.fake_items.get(&slot)
    }

    /// Starts animations for classified changes (GUI Tween owns all flights).
    pub fn start(&mut self, changes: &[Change<K>], cfg: &ItemMotion) {
        self.start_with_mode(changes, cfg, false, 0.0);
    }

    /// Starts animations for classified changes. When `yield_slot_flights` is true, slot-to-slot
    /// flights (`QUICK_MOVE` and `SWAP`) are left to an external mod (Inventory Dynamics) while
    /// `PICKUP_ALL` (double-click gather to cursor) stays with GUI Tween and `Finish` punches are
    /// synchronized to `external_flight_ticks`.
    pub fn start_with_mode(
        &mut self,
        changes: &[Change<K>],
        cfg: &ItemMotion,
        yield_slot_flights: bool,
        external_flight_ticks: f32,
    ) {
        if yield_slot_flights {
            self.clear_slot_flights();
        }
        // Handle SWAP mid-flight rewind (upstream `ContainerItemTween.swapMoveTween`).
        if !yield_slot_flights
            && cfg.move_item
            && !changes.is_empty()
            && changes
                .iter()
                .all(|c| matches!(c, Change::Move { is_swap: true, .. }))
        {
            let (slot1, slot2) = match &changes[0] {
                Change::Move { from, to, .. } => (*from, *to),
                _ => unreachable!(),
            };
            let mut rewound_any = false;
            for f in &mut self.flights {
                if (f.from_slot == slot1 && f.to_slot == Some(slot2))
                    || (f.from_slot == slot2 && f.to_slot == Some(slot1))
                {
                    f.rewind = !f.rewind;
                    rewound_any = true;
                }
            }
            if rewound_any {
                self.fake_items.entry(slot1).or_insert(None);
                self.fake_items.entry(slot2).or_insert(None);
                return;
            }
        }
        // Direct interaction or outgoing motion from a slot supersedes any *prior* in-flight
        // arrivals still targeting that slot (done before pushing the new batch so two-way
        // SWAP flights don't cancel each other).
        for c in changes {
            match c {
                Change::Pickup(s) | Change::Quick(s) => self.cancel_arrivals_at(*s),
                Change::Move { from, .. } | Change::PickupAll { from, .. } if cfg.move_item => {
                    self.cancel_arrivals_at(*from);
                }
                _ => {}
            }
        }
        for c in changes {
            match c {
                Change::Pickup(s) if cfg.pickup => {
                    self.anims.insert(*s, Anim::Pickup(0.0));
                }
                Change::Quick(s) if cfg.quick => {
                    self.anims.insert(*s, Anim::Quick(0.0));
                }
                Change::Move {
                    from,
                    to,
                    stack,
                    dest_before,
                    is_swap,
                } if cfg.move_item => {
                    if yield_slot_flights {
                        if cfg.finish && !*is_swap && dest_before.is_some() {
                            let anim = if external_flight_ticks > 0.0 {
                                Anim::PendingFinish(external_flight_ticks)
                            } else {
                                Anim::Finish(0.0)
                            };
                            self.anims.insert(*to, anim);
                        }
                        continue;
                    }
                    if *is_swap {
                        self.flights
                            .retain(|f| !(f.from_slot == *from && f.to_slot == Some(*to)));
                        self.fake_items.remove(to);
                    }
                    self.flights.push(Flight {
                        from_slot: *from,
                        to_slot: Some(*to),
                        stack: stack.clone(),
                        tick: 0.0,
                        rewind: false,
                    });
                    self.fake_items
                        .entry(*to)
                        .or_insert_with(|| dest_before.clone());
                }
                Change::PickupAll { from, stack } if cfg.move_item => {
                    self.flights.push(Flight {
                        from_slot: *from,
                        to_slot: None,
                        stack: stack.clone(),
                        tick: 0.0,
                        rewind: false,
                    });
                }
                _ => {}
            }
        }
    }

    /// Drops slot-to-slot flights and fake items (e.g. when yielding to Inventory Dynamics),
    /// while preserving cursor-bound `PICKUP_ALL` flights.
    pub fn clear_slot_flights(&mut self) {
        self.flights.retain(|f| f.to_slot.is_none());
        self.fake_items.clear();
    }

    fn cancel_arrivals_at(&mut self, slot: usize) {
        self.flights.retain(|f| f.arrival() != Some(slot));
        self.fake_items.remove(&slot);
        if matches!(self.anims.get(&slot), Some(Anim::PendingFinish(_))) {
            self.anims.remove(&slot);
        }
    }

    /// Drops stale flights and fake items if the live container rolled back (e.g. high server latency
    /// rejected a move) or removed a slot, preventing ghost/duplicated visual stacks.
    pub fn reconcile_live(&mut self, live: &HashMap<usize, Content<K>>) {
        if self.flights.is_empty() && self.fake_items.is_empty() {
            return;
        }
        let fake_items = &self.fake_items;
        self.flights.retain(|f| {
            if !live.contains_key(&f.from_slot) {
                return false;
            }
            if let Some(arr) = f.arrival() {
                let Some(real) = live.get(&arr) else {
                    return false;
                };
                if fake_items.get(&arr).is_some_and(|fake| fake == real) {
                    return false;
                }
            }
            true
        });
        let active_arrivals: Vec<usize> = self.flights.iter().filter_map(Flight::arrival).collect();
        self.fake_items
            .retain(|slot, _| active_arrivals.contains(slot));
    }

    /// Advances every animation and flight by `dt` ticks; finished flights update or release fake items
    /// and play the finish punch when landing onto a non-empty fake stack (upstream `ContainerItemTween`).
    pub fn advance(&mut self, dt: f32, cfg: &ItemMotion) {
        if !cfg.move_item && (!self.flights.is_empty() || !self.fake_items.is_empty()) {
            self.flights.clear();
            self.fake_items.clear();
        }
        if self.is_idle() {
            return;
        }
        self.anims.retain(|_, a| match a {
            Anim::Pickup(t) => {
                *t += dt;
                *t < cfg.pickup_duration
            }
            Anim::Quick(t) => {
                *t += dt;
                *t < cfg.quick_duration
            }
            Anim::Finish(t) => {
                *t += dt;
                *t < cfg.finish_duration
            }
            Anim::PendingFinish(rem) => {
                *rem -= dt;
                if *rem <= 0.0 {
                    *a = Anim::Finish((-*rem).min(cfg.finish_duration));
                    cfg.finish_duration > 0.0
                } else {
                    true
                }
            }
        });
        let mut finished = Vec::new();
        let mut i = 0;
        while i < self.flights.len() {
            let f = &mut self.flights[i];
            f.tick += if f.rewind { -dt } else { dt };
            let done = if f.rewind {
                f.tick <= 0.0
            } else {
                f.tick >= cfg.move_duration
            };
            if done {
                finished.push(self.flights.swap_remove(i));
            } else {
                i += 1;
            }
        }
        for f in finished {
            let arrival = f.arrival();
            if let Some(arr) = arrival {
                // Upstream triggers finish punch only when the destination already held a non-empty stack.
                if cfg.finish && self.fake_items.get(&arr).is_some_and(|fake| fake.is_some()) {
                    self.anims.entry(arr).or_insert(Anim::Finish(0.0));
                }
                // Accumulate arrived count into the fake item in case more flights are still en route.
                if let Some(Some((_, cnt))) = self.fake_items.get_mut(&arr) {
                    *cnt = cnt.saturating_add(f.stack.1);
                }
            }
            if let Some(to) = f.to_slot
                && !self.has_flight_arriving_at(to)
            {
                self.fake_items.remove(&to);
            }
            if let Some(arr) = arrival
                && !self.has_flight_arriving_at(arr)
            {
                self.fake_items.remove(&arr);
            }
        }
        // Invariant: a fake item never survives once no flight targets its slot.
        if !self.fake_items.is_empty() {
            let active_arrivals: Vec<usize> =
                self.flights.iter().filter_map(Flight::arrival).collect();
            self.fake_items
                .retain(|slot, _| active_arrivals.contains(slot));
        }
    }

    fn has_flight_arriving_at(&self, slot: usize) -> bool {
        self.flights.iter().any(|f| f.arrival() == Some(slot))
    }

    /// Current screen-space positions (truncated to integer GUI px, like upstream) and stacks of all
    /// active flying items. `cursor_target` is the target top-left for `PICKUP_ALL` flights.
    pub fn flying_items(
        &self,
        cfg: &ItemMotion,
        pos: impl Fn(usize) -> Option<(f32, f32)>,
        cursor_target: (f32, f32),
    ) -> Vec<((f32, f32), (K, u32))> {
        if !cfg.move_item || self.flights.is_empty() {
            return Vec::new();
        }
        let dur = cfg.move_duration.max(0.0001);
        let mut out = Vec::with_capacity(self.flights.len());
        for f in &self.flights {
            let Some(from) = pos(f.from_slot) else {
                continue;
            };
            let Some(to) = f.to_slot.map_or(Some(cursor_target), &pos) else {
                continue;
            };
            let p = (f.tick / dur).clamp(0.0, 1.0);
            let x = tween(from.0, to.0, p, cfg.move_ease).trunc();
            let y = tween(from.1, to.1, p, cfg.move_ease).trunc();
            out.push(((x, y), f.stack.clone()));
        }
        out
    }

    /// Advances the same-item cycle while the carried stack stays the same (`renderContentsBefore`).
    pub fn advance_same_item(&mut self, carrying: bool, changed: bool, dt: f32, cfg: &ItemMotion) {
        if changed || !carrying {
            self.same_tick = 0.0;
        } else {
            self.same_tick = (self.same_tick + dt) % cfg.same_item_cycle().max(0.0001);
        }
    }

    /// Whether `slot` currently has an active scale animation (`Pickup`, `Quick`, or `Finish`).
    pub fn has_scale_anim(&self, slot: usize) -> bool {
        matches!(
            self.anims.get(&slot),
            Some(Anim::Pickup(_) | Anim::Quick(_) | Anim::Finish(_))
        )
    }

    /// The transform for `slot`; `same_item` tells whether it holds the carried kind.
    pub fn fx(&self, slot: usize, same_item: bool, click_scale: f32, cfg: &ItemMotion) -> SlotFx {
        let mut fx = SlotFx::IDENTITY;
        match self.anims.get(&slot) {
            Some(Anim::Pickup(t)) => {
                fx.scale = tween(
                    click_scale,
                    1.0,
                    t / cfg.pickup_duration.max(0.0001),
                    cfg.pickup_ease,
                );
            }
            Some(Anim::Quick(t)) => {
                fx.scale = tween(
                    click_scale,
                    1.0,
                    t / cfg.quick_duration.max(0.0001),
                    Ease::InOutSine,
                );
            }
            Some(Anim::Finish(t)) => {
                fx.scale = punch(cfg.finish_strength, 1, t / cfg.finish_duration.max(0.0001));
            }
            Some(Anim::PendingFinish(_)) | None => {}
        }
        if cfg.same_item && same_item {
            let t = self.same_tick - cfg.same_item_delay;
            let d = cfg.same_item_shake_duration;
            if t > 0.0 && t < d {
                let seed = crate::ease::DEFAULT_SHAKE_SEED + slot as i64 * 100;
                let (s, f) = (cfg.same_item_shake_strength, cfg.same_item_shake_frequency);
                fx.offset.0 += shake_with(0, t, d, s, f, seed);
                fx.offset.1 += shake_with(1, t, d, s, f, seed);
            }
        }
        fx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(v: &[(usize, Content<u8>)]) -> HashMap<usize, Content<u8>> {
        v.iter().cloned().collect()
    }

    #[test]
    fn shift_click_into_empty_vs_existing_stack() {
        let b = m(&[(0, Some((1, 20))), (9, Some((1, 10))), (10, None)]);
        let a = m(&[(0, None), (9, Some((1, 20))), (10, Some((1, 10)))]);
        assert_eq!(
            classify(&b, &a, &None, &None, false),
            vec![
                Change::Move {
                    from: 0,
                    to: 9,
                    stack: (1, 10),
                    dest_before: Some((1, 10)),
                    is_swap: false,
                },
                Change::Move {
                    from: 0,
                    to: 10,
                    stack: (1, 10),
                    dest_before: None,
                    is_swap: false,
                },
            ]
        );
    }

    #[test]
    fn placing_is_pickup_and_spreading_is_quick() {
        let b = m(&[(0, None), (1, None)]);
        let one = m(&[(0, Some((1, 64))), (1, None)]);
        assert_eq!(
            classify(&b, &one, &Some((1, 64)), &None, true),
            vec![Change::Pickup(0)]
        );
        let two = m(&[(0, Some((1, 32))), (1, Some((1, 32)))]);
        assert_eq!(
            classify(&b, &two, &Some((1, 64)), &None, true),
            vec![Change::Quick(0), Change::Quick(1)]
        );
        // Taking the whole stack from empty hand leaves the slot empty: not PICKUP_ALL, no pickup pulse.
        assert!(classify(&one, &b, &None, &Some((1, 64)), true).is_empty());
    }

    #[test]
    fn double_click_collect_is_pickup_all() {
        let b = m(&[(0, Some((1, 10))), (1, Some((1, 15))), (2, Some((2, 5)))]);
        let a = m(&[(0, None), (1, None), (2, Some((2, 5)))]);
        // Already carrying 5 of kind 1, double-click collects 10 + 15 = 25 into cursor (total 30).
        assert_eq!(
            classify(&b, &a, &Some((1, 5)), &Some((1, 30)), true),
            vec![
                Change::PickupAll {
                    from: 0,
                    stack: (1, 10),
                },
                Change::PickupAll {
                    from: 1,
                    stack: (1, 15),
                },
            ]
        );
        // Single-slot collect while already carrying the same kind also classifies as PICKUP_ALL.
        let b1 = m(&[(0, Some((1, 10))), (2, Some((2, 5)))]);
        let a1 = m(&[(0, None), (2, Some((2, 5)))]);
        assert_eq!(
            classify(&b1, &a1, &Some((1, 5)), &Some((1, 15)), true),
            vec![Change::PickupAll {
                from: 0,
                stack: (1, 10),
            }]
        );
    }

    #[test]
    fn swap_moves_both_ways_and_rewinds_mid_flight() {
        let cfg = ItemMotion::default();
        let b = m(&[(0, Some((1, 5))), (5, Some((2, 1)))]);
        let a = m(&[(0, Some((2, 1))), (5, Some((1, 5)))]);
        let changes = classify(&b, &a, &None, &None, false);
        assert_eq!(
            changes,
            vec![
                Change::Move {
                    from: 0,
                    to: 5,
                    stack: (1, 5),
                    dest_before: None,
                    is_swap: true,
                },
                Change::Move {
                    from: 5,
                    to: 0,
                    stack: (2, 1),
                    dest_before: None,
                    is_swap: true,
                },
            ]
        );
        let mut s = SlotMotion::default();
        s.start(&changes, &cfg);
        assert_eq!(s.fake_item(0), Some(&None));
        assert_eq!(s.fake_item(5), Some(&None));
        s.advance(2.0, &cfg);
        // Swapping back mid-flight reverses the existing flights instead of spawning new ones.
        let back = classify(&a, &b, &None, &None, false);
        s.start(&back, &cfg);
        s.advance(2.0, &cfg);
        assert!(s.is_idle());
    }

    #[test]
    fn fake_item_holds_old_stack_and_punches_only_when_non_empty() {
        let cfg = ItemMotion::default();
        let mut s = SlotMotion::default();
        s.start(
            &[
                Change::Move {
                    from: 0,
                    to: 9,
                    stack: (1_u8, 10),
                    dest_before: Some((1, 5)),
                    is_swap: false,
                },
                Change::Move {
                    from: 0,
                    to: 10,
                    stack: (1_u8, 10),
                    dest_before: None,
                    is_swap: false,
                },
            ],
            &cfg,
        );
        // While flying, slot 9 shows its old stack (5) and slot 10 stays empty.
        assert_eq!(s.fake_item(9), Some(&Some((1, 5))));
        assert_eq!(s.fake_item(10), Some(&None));
        let flying = s.flying_items(&cfg, |i| Some((i as f32 * 18.0, 0.0)), (0.0, 0.0));
        assert_eq!(flying.len(), 2);
        assert_eq!(flying[0], ((0.0, 0.0), (1, 10)));
        // On arrival: fake items clear; slot 9 (non-empty before) gets finish punch, slot 10 (empty) does not.
        s.advance(cfg.move_duration, &cfg);
        assert_eq!(s.fake_item(9), None);
        assert_eq!(s.fake_item(10), None);
        s.advance(1.0, &cfg);
        assert_ne!(s.fx(9, false, 1.2, &cfg).scale, 1.0);
        assert_eq!(s.fx(10, false, 1.2, &cfg).scale, 1.0);
        s.advance(cfg.finish_duration, &cfg);
        assert!(s.is_idle());
    }

    #[test]
    fn pickup_all_flies_toward_cursor() {
        let cfg = ItemMotion::default();
        let mut s = SlotMotion::default();
        s.start(
            &[Change::PickupAll {
                from: 2,
                stack: (1_u8, 16),
            }],
            &cfg,
        );
        let at0 = s.flying_items(&cfg, |_| Some((100.0, 200.0)), (200.0, 100.0));
        assert_eq!(at0, vec![((100.0, 200.0), (1, 16))]);
        s.advance(cfg.move_duration / 2.0, &cfg);
        let mid = s.flying_items(&cfg, |_| Some((100.0, 200.0)), (200.0, 100.0));
        assert_eq!(mid, vec![((150.0, 150.0), (1, 16))]);
        s.advance(cfg.move_duration / 2.0, &cfg);
        assert!(s.is_idle());
    }

    #[test]
    fn same_item_shakes_only_inside_its_window() {
        let cfg = ItemMotion::default();
        let mut s: SlotMotion<u8> = SlotMotion::default();
        s.advance_same_item(true, false, cfg.same_item_delay + 2.5, &cfg);
        assert_ne!(s.fx(3, true, 1.2, &cfg).offset, (0.0, 0.0));
        assert_eq!(s.fx(3, false, 1.2, &cfg).offset, (0.0, 0.0));
        s.advance_same_item(true, false, cfg.same_item_shake_duration, &cfg);
        assert_eq!(s.fx(3, true, 1.2, &cfg).offset, (0.0, 0.0));
    }

    #[test]
    fn rapid_pickup_and_server_rollback_clear_fake_items() {
        let cfg = ItemMotion::default();
        let mut s = SlotMotion::default();
        // Start a QUICK_MOVE from slot 0 -> slot 9 (which already holds 5 of item 1).
        s.start(
            &[Change::Move {
                from: 0,
                to: 9,
                stack: (1_u8, 10),
                dest_before: Some((1_u8, 5)),
                is_swap: false,
            }],
            &cfg,
        );
        assert_eq!(s.fake_item(9), Some(&Some((1, 5))));
        // Live container matches the post-move state (slot 9 now has 15): flight stays active.
        let live_ok = m(&[(0, None), (9, Some((1, 15)))]);
        s.reconcile_live(&live_ok);
        assert!(s.has_flights());
        assert_eq!(s.fake_item(9), Some(&Some((1, 5))));

        // High-latency server rejects and rolls slot 9 back to 5: flight & fake item must vanish immediately.
        let live_rollback = m(&[(0, Some((1, 10))), (9, Some((1, 5)))]);
        s.reconcile_live(&live_rollback);
        assert!(!s.has_flights());
        assert_eq!(s.fake_item(9), None);

        // Rapid sequence: QUICK_MOVE into slot 9 followed immediately by a direct Pickup on slot 9.
        s.start(
            &[Change::Move {
                from: 0,
                to: 9,
                stack: (1_u8, 10),
                dest_before: None,
                is_swap: false,
            }],
            &cfg,
        );
        assert_eq!(s.fake_item(9), Some(&None));
        s.start(&[Change::Pickup(9)], &cfg);
        assert!(!s.has_flights());
        assert_eq!(s.fake_item(9), None);
    }

    #[test]
    fn swap_rewind_survives_reconcile_and_clears_on_disable() {
        let mut cfg = ItemMotion::default();
        let mut s = SlotMotion::default();
        // Swap slot 0 (item 1) -> empty slot 1.
        s.start(
            &[Change::Move {
                from: 0,
                to: 1,
                stack: (1_u8, 8),
                dest_before: None,
                is_swap: true,
            }],
            &cfg,
        );
        s.advance(3.0, &cfg);
        // Immediate second swap reverses it back to slot 0.
        s.start(
            &[Change::Move {
                from: 1,
                to: 0,
                stack: (1_u8, 8),
                dest_before: None,
                is_swap: true,
            }],
            &cfg,
        );
        // Live container now has item 1 back at slot 0 and slot 1 empty.
        let live = m(&[(0, Some((1, 8))), (1, None)]);
        s.reconcile_live(&live);
        assert!(s.has_flights());
        assert_eq!(s.fake_item(0), Some(&None));
        // Disabling move_item mid-flight clears all flights & fake items cleanly.
        cfg.move_item = false;
        s.advance(1.0, &cfg);
        assert!(s.is_idle());
    }

    #[test]
    fn yielding_slot_flights_keeps_pickup_all_and_syncs_finish() {
        let cfg = ItemMotion::default();
        let mut s = SlotMotion::default();
        // Yielding slot-to-slot flights: QUICK_MOVE onto existing stack yields flight + fake_item,
        // but schedules Finish synchronized to external flight duration (2.8 ticks).
        s.start_with_mode(
            &[Change::Move {
                from: 0,
                to: 9,
                stack: (1_u8, 10),
                dest_before: Some((1, 5)),
                is_swap: false,
            }],
            &cfg,
            true,
            2.8,
        );
        assert!(!s.has_flights());
        assert_eq!(s.fake_item(9), None);
        assert!(!s.has_scale_anim(9));
        // Before arrival: no scale punch yet.
        s.advance(2.0, &cfg);
        assert!(!s.has_scale_anim(9));
        // At/after external arrival (2.8t): Finish punch activates.
        s.advance(1.0, &cfg);
        assert!(s.has_scale_anim(9));
        assert!(s.fx(9, false, 1.2, &cfg).scale != 1.0);

        // SWAP yields flight without scheduling Finish.
        s.start_with_mode(
            &[Change::Move {
                from: 1,
                to: 2,
                stack: (2_u8, 1),
                dest_before: None,
                is_swap: true,
            }],
            &cfg,
            true,
            2.8,
        );
        assert!(!s.has_flights());
        assert!(!s.has_scale_anim(2));

        // PICKUP_ALL (double-click gather to cursor) ALWAYS runs even when yielding slot flights!
        s.start_with_mode(
            &[Change::PickupAll {
                from: 3,
                stack: (1_u8, 16),
            }],
            &cfg,
            true,
            2.8,
        );
        assert!(s.has_flights());
        let drawn = s.flying_items(&cfg, |_| Some((10.0, 20.0)), (100.0, 80.0));
        assert_eq!(drawn.len(), 1);
    }
}
