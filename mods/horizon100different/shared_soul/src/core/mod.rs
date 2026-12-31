//! The soul: one authoritative state, and the bodies that act on it.
//!
//! Every body remembers the state it was last in step with (its *base*). Whatever it changed since
//! then is captured as a difference, merged into the shared state, and only then is the body
//! brought up to date, slot by slot. A body is never written without being captured first, so no
//! change is lost, and it always acts on the newest state, so none is made twice.
//!
//! Nothing here knows the game: [`World`] is implemented over Horizon's API in `crate::world`, and
//! by a simulated server in the tests.
pub mod effects;
pub mod inventory;
pub mod vitals;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use effects::{Effect, Effects, NEVER};
use inventory::{Limits, Slots, Stack};
use vitals::{Echo, Vitals};

pub type Id = u128;

/// `Inventory`'s slots: 36 main (the first 9 the hotbar), armour, off hand, body, saddle.
pub const ITEM_SLOTS: usize = 43;
const MAIN_SLOTS: usize = 36;
pub const ENDER_SLOTS: usize = 27;

/// The parts of the state that are kept in step on their own.
pub const ITEMS: u8 = 1;
pub const ENDER: u8 = 2;
pub const VITALS: u8 = 4;
pub const EFFECTS: u8 = 8;
pub const ALL: u8 = ITEMS | ENDER | VITALS | EFFECTS;

/// How often changes no event tells of (exhaustion, commands) are looked for, in ticks.
const VITALS_EVERY: i64 = 10;
const ITEMS_EVERY: i64 = 100;

/// Exhaustion the hunger effect costs a tick, for each level of it.
const HUNGER_EXHAUSTION: f32 = 0.005;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// In the world; `mortal` unless creative.
    Alive {
        mortal: bool,
    },
    Dead,
    /// Watching: shares nothing.
    Spectator,
}

/// The players' bodies, as the soul reads and writes them. Reads answer `None` for a player who is
/// not there; writes answer whether they took.
pub trait World: Limits<Self::Item> {
    type Item: Stack;
    type Effect: Clone + PartialEq;

    fn presence(&self, id: Id) -> Option<Presence>;
    fn items(&self, id: Id) -> Option<Slots<Self::Item>>;
    fn ender(&self, id: Id) -> Option<Slots<Self::Item>>;
    fn vitals(&self, id: Id) -> Option<Vitals>;
    /// The active effects, each with the ticks it has left as its end ([`NEVER`] for no end).
    fn effects(&self, id: Id) -> Option<Effects<Self::Effect>>;
    fn is_hunger(&self, effect: &Self::Effect) -> bool;

    fn set_item(&mut self, id: Id, slot: usize, item: Option<&Self::Item>) -> bool;
    fn set_ender(&mut self, id: Id, slot: usize, item: Option<&Self::Item>) -> bool;
    /// Writes the numbers of `to` that differ from `from`.
    fn set_vitals(&mut self, id: Id, from: &Vitals, to: &Vitals);
    /// `effect.ends` is the ticks it has left.
    fn add_effect(&mut self, id: Id, key: &Self::Effect, effect: Effect);
    fn remove_effect(&mut self, id: Id, key: &Self::Effect);
    fn drop_item(&mut self, id: Id, item: Self::Item);
    fn keep_inventory(&self) -> bool;
}

/// What the game must do once the soul is released: each of these runs hooks that come back to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Hits add up to a death nobody died yet: hurt this body for good, so a totem still counts.
    Finish(Id),
    /// The soul died with another body: this one follows, totem or not.
    Follow(Id),
    Respawn(Id),
}

struct Base<S, K> {
    items: Slots<S>,
    ender: Slots<S>,
    vitals: Vitals,
    effects: Effects<K>,
    /// When the vitals were read.
    tick: i64,
}

struct Body<S, K> {
    base: Option<Base<S, K>>,
    /// The parts it may have changed since its base.
    dirty: u8,
    /// The shared versions it is in step with.
    seen: [u64; 4],
    echo: Echo,
    /// A totem just saved it: its health is the soul's, whatever was counted before.
    saved_by_totem: bool,
    dead: bool,
}

/// What is shared, and saved with the world.
pub struct Shared<S, K> {
    pub items: Slots<S>,
    pub ender: Slots<S>,
    pub vitals: Vitals,
    pub effects: Effects<K>,
    /// Everyone who has ever joined.
    pub members: BTreeSet<Id>,
}

struct Death {
    victim: Id,
    keep: bool,
    /// The victim's body was behind the shared items, so its own drops are not the right ones.
    behind: bool,
}

pub struct Soul<S, K> {
    pub shared: Shared<S, K>,
    versions: [u64; 4],
    /// Grows with every change to what is saved.
    revision: u64,
    bodies: BTreeMap<Id, Body<S, K>>,
    tick: i64,
    /// The death under way, until the first body's items have dropped.
    death: Option<Death>,
    /// Bodies still to follow the first into death.
    doomed: BTreeSet<Id>,
    /// Bodies whose death is part of one already paid for: they drop nothing.
    wave: BTreeSet<Id>,
    last_hurt: Option<Id>,
}

fn part(index: usize) -> u8 {
    1 << index
}

impl<S: Stack, K: Clone + PartialEq> Default for Soul<S, K> {
    fn default() -> Self {
        Self {
            shared: Shared {
                items: vec![None; ITEM_SLOTS],
                ender: vec![None; ENDER_SLOTS],
                vitals: Vitals::fresh(0),
                effects: Vec::new(),
                members: BTreeSet::new(),
            },
            versions: [1; 4],
            revision: 0,
            bodies: BTreeMap::new(),
            tick: 0,
            death: None,
            doomed: BTreeSet::new(),
            wave: BTreeSet::new(),
            last_hurt: None,
        }
    }
}

impl<S: Stack, K: Clone + PartialEq> Soul<S, K> {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Goes on from a saved state.
    pub fn restore(&mut self, shared: Shared<S, K>, revision: u64) {
        self.shared = shared;
        self.revision = revision;
        self.bump(ALL);
    }

    /// The soul's clock, which effect ends are counted on.
    pub fn now(&self) -> i64 {
        self.tick
    }

    fn bump(&mut self, parts: u8) {
        for (i, version) in self.versions.iter_mut().enumerate() {
            if parts & part(i) != 0 {
                *version += 1;
                self.revision += 1;
            }
        }
    }

    /// Whether `id` shares the soul's state right now.
    fn in_step(&self, id: Id) -> bool {
        self.bodies
            .get(&id)
            .is_some_and(|body| !body.dead && body.base.is_some())
    }

    /// The shared parts `id` has not been given yet.
    fn behind(&self, id: Id) -> u8 {
        let Some(body) = self.bodies.get(&id) else {
            return 0;
        };
        (0..4)
            .filter(|&i| body.seen[i] != self.versions[i])
            .fold(0, |parts, i| parts | part(i))
            & self.shares(id)
    }

    /// The parts `id` takes part in. A body that follows another into death may take a tick to get
    /// there: its last health is not the soul's, which already starts over.
    fn shares(&self, id: Id) -> u8 {
        if self.wave.contains(&id) {
            ITEMS | ENDER
        } else {
            ALL
        }
    }

    pub fn mark(&mut self, id: Id, parts: u8) {
        if let Some(body) = self.bodies.get_mut(&id) {
            body.dirty |= parts;
        }
    }

    pub fn mark_all(&mut self, parts: u8) {
        for body in self.bodies.values_mut() {
            body.dirty |= parts;
        }
    }

    pub fn hurt(&mut self, id: Id) {
        self.last_hurt = Some(id);
        self.mark(id, ALL);
    }

    pub fn totem(&mut self, id: Id) {
        if let Some(body) = self.bodies.get_mut(&id) {
            body.saved_by_totem = true;
            body.dirty = ALL;
        }
    }

    /// The body that stands for all where the same thing happens in each: the first mortal one.
    pub fn bearer<W: World<Item = S, Effect = K>>(&self, world: &W) -> Option<Id> {
        self.bodies.keys().copied().find(|&id| {
            self.in_step(id) && world.presence(id) == Some(Presence::Alive { mortal: true })
        })
    }

    /// `id` healed or was hurt by something every body goes through at once.
    pub fn echo(&mut self, id: Id, echo: Echo) {
        if let Some(body) = self.bodies.get_mut(&id) {
            body.echo.health += echo.health;
            body.echo.exhaustion += echo.exhaustion;
            body.echo.hit |= echo.hit;
            body.dirty |= VITALS;
        }
    }

    pub fn has_effect(&self, key: &K) -> bool {
        effects::get(&self.shared.effects, key).is_some()
    }

    // --- Coming and going

    pub fn join<W: World<Item = S, Effect = K>>(&mut self, world: &mut W, id: Id) {
        let first = self.shared.members.is_empty();
        let known = !self.shared.members.insert(id);
        self.bodies.insert(
            id,
            Body {
                base: None,
                dirty: 0,
                seen: [0; 4],
                echo: Echo::default(),
                saved_by_totem: false,
                dead: world.presence(id) == Some(Presence::Dead),
            },
        );
        if first {
            // The soul starts as whoever is there first, in a world that may be years old.
            self.shared.items = world.items(id).unwrap_or_else(|| vec![None; ITEM_SLOTS]);
            self.shared.ender = world.ender(id).unwrap_or_else(|| vec![None; ENDER_SLOTS]);
            if let Some(vitals) = world.vitals(id) {
                self.shared.vitals = match vitals.health > 0.0 {
                    true => vitals,
                    false => Vitals::fresh(vitals.xp),
                };
            }
            self.shared.effects = self.read_effects(world, id).unwrap_or_default();
            self.bump(ALL);
        } else if !known {
            // A new body brings what it carried on its own; what does not fit lands at its feet.
            let empty = vec![None; ITEM_SLOTS];
            if let Some(items) = world.items(id) {
                self.merge_items(world, id, &empty, &items);
            }
            if let Some(ender) = world.ender(id) {
                self.merge_ender(world, id, &empty[..ENDER_SLOTS].to_vec(), &ender);
            }
            if let Some(vitals) = world.vitals(id) {
                self.shared.vitals.xp += vitals.xp;
            }
            self.bump(ALL);
        }
        self.adopt(world, id);
    }

    /// The last look at a body before it goes.
    pub fn leave<W: World<Item = S, Effect = K>>(&mut self, world: &mut W, id: Id) {
        if self.in_step(id) {
            self.mark(id, ALL);
            self.capture(world, id);
        }
        self.forget(id);
    }

    pub fn forget(&mut self, id: Id) {
        self.bodies.remove(&id);
        self.doomed.remove(&id);
        self.wave.remove(&id);
    }

    /// `id` starts or stops watching: called before the change, it is captured for the last time.
    pub fn before_mode_change<W: World<Item = S, Effect = K>>(&mut self, world: &mut W, id: Id) {
        if self.in_step(id) {
            self.mark(id, ALL);
            self.capture(world, id);
        }
    }

    // --- Acting

    /// `id` is about to act: it must see what the others did before it. Afterwards `parts` of it
    /// may have changed.
    pub fn before_act<W: World<Item = S, Effect = K>>(&mut self, world: &mut W, id: Id, parts: u8) {
        self.capture_others(world, id);
        if self.bodies.get(&id).is_some_and(|body| body.base.is_none()) {
            // Back from watching: it must not act with what it carried then.
            self.adopt(world, id);
        }
        if self.in_step(id) {
            if self.behind(id) != 0 {
                self.sync(world, id);
            }
            self.mark(id, parts);
        }
    }

    fn capture_others<W: World<Item = S, Effect = K>>(&mut self, world: &mut W, id: Id) {
        // The common case, everyone clean but the one acting, must cost nothing.
        while let Some(other) = self
            .bodies
            .iter()
            .find(|&(&other, body)| other != id && body.dirty != 0 && self.in_step(other))
            .map(|(&other, _)| other)
        {
            self.capture(world, other);
        }
    }

    /// Merges what anyone changed, before the soul is saved.
    pub fn capture_all<W: World<Item = S, Effect = K>>(&mut self, world: &mut W) {
        self.capture_others(world, Id::MAX);
    }

    pub fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.bodies.keys().copied()
    }

    // --- The tick

    pub fn start_tick(&mut self) {
        self.tick += 1;
    }

    /// Brings everyone in step. What the game must do next is left in the answer.
    pub fn end_tick<W: World<Item = S, Effect = K>>(&mut self, world: &mut W) -> Vec<Act> {
        self.finish_death(world);
        if !self.doomed.is_empty() {
            return std::mem::take(&mut self.doomed)
                .into_iter()
                .map(Act::Follow)
                .collect();
        }
        if self.bodies.is_empty() {
            return Vec::new();
        }
        if self.tick % VITALS_EVERY == 0 {
            self.mark_all(VITALS | EFFECTS);
            self.watch_presence(world);
        }
        if self.tick % ITEMS_EVERY == 0 {
            self.mark_all(ALL);
        }
        let mut acts = Vec::new();
        self.capture_others(world, Id::MAX);
        // The game takes up to a tick to let a body die, and the others wait for it unharmed. With
        // nobody dying, hits on several bodies have added up to a death none of them saw.
        let dying = |(id, body): (&Id, &Body<S, K>)| {
            !self.wave.contains(id)
                && body
                    .base
                    .as_ref()
                    .is_some_and(|base| base.vitals.health <= 0.0)
        };
        if self.shared.vitals.health <= 0.0 && self.bodies.iter().any(dying) {
            self.shared.vitals.health = 0.0;
        } else if self.shared.vitals.health <= 0.0 {
            self.shared.vitals.health = 0.5;
            self.bump(VITALS);
            let mortal = |id: &Id| {
                self.in_step(*id) && world.presence(*id) == Some(Presence::Alive { mortal: true })
            };
            acts.extend(
                self.last_hurt
                    .filter(mortal)
                    .or_else(|| self.bearer(world))
                    .map(Act::Finish),
            );
        }
        let late: Vec<Id> = self
            .ids()
            .filter(|&id| self.in_step(id) && self.behind(id) != 0)
            .collect();
        for id in late {
            self.sync(world, id);
        }
        // One soul: while anyone lives, nobody stays dead.
        if self
            .ids()
            .any(|id| self.in_step(id) && !self.wave.contains(&id))
        {
            acts.extend(
                self.bodies
                    .iter()
                    .filter(|(_, b)| b.dead)
                    .map(|(&id, _)| Act::Respawn(id)),
            );
        }
        acts
    }

    /// Notices what no event told of: spectators, and a death another mod undid.
    fn watch_presence<W: World<Item = S, Effect = K>>(&mut self, world: &mut W) {
        let ids: Vec<Id> = self.bodies.keys().copied().collect();
        for id in ids {
            let presence = world.presence(id);
            let alive = matches!(presence, Some(Presence::Alive { .. }));
            // Something kept it from following: it lives on with the soul.
            let spared = alive && self.wave.contains(&id);
            if spared {
                self.mark(id, ALL);
                self.capture(world, id);
                self.wave.remove(&id);
            }
            let Some(body) = self.bodies.get_mut(&id) else {
                continue;
            };
            match presence {
                Some(Presence::Alive { .. }) => {
                    if spared || body.base.is_none() || body.dead {
                        body.dead = false;
                        self.adopt(world, id);
                    }
                }
                Some(Presence::Spectator) => {
                    body.base = None;
                    body.dead = false;
                }
                _ => {}
            }
        }
    }

    // --- Death and rebirth

    /// `id` died. The first death takes everyone; the others are part of it.
    ///
    /// Until they follow, at the end of the tick, the others stay in step with the soul, which is
    /// empty by then: they can neither use what already dropped nor lose what they still pick up.
    pub fn died<W: World<Item = S, Effect = K>>(&mut self, world: &mut W, id: Id) {
        let follows = self.wave.contains(&id);
        self.doomed.remove(&id);
        if !self.in_step(id) {
            if let Some(body) = self.bodies.get_mut(&id) {
                body.dead = true;
            }
            return;
        }
        self.finish_death(world);
        self.capture_others(world, id);
        let mut behind = false;
        if let Some(items) = world.items(id) {
            let base = self.bodies.get_mut(&id).and_then(|body| body.base.take());
            if let Some(base) = base {
                let mut changed = self.merge_items(world, id, &base.items, &items);
                if let Some(ender) = world.ender(id) {
                    changed |= self.merge_ender(world, id, &base.ender, &ender);
                }
                self.bump(changed);
            }
            behind = self.shared.items != items;
        }
        let keep = world.keep_inventory();
        if let Some(body) = self.bodies.get_mut(&id) {
            body.dead = true;
            body.dirty = 0;
        }
        self.death = Some(Death {
            victim: id,
            keep,
            behind,
        });
        if !follows {
            self.wave = self.ids().filter(|&other| self.in_step(other)).collect();
            self.doomed = self.wave.clone();
            let xp = if keep { self.shared.vitals.xp } else { 0 };
            self.shared.vitals = Vitals::fresh(xp);
            self.shared.effects.clear();
            self.last_hurt = None;
            self.bump(VITALS | EFFECTS);
        }
    }

    /// Whether `id` is dying along with another body, whose death already paid the experience.
    pub fn follows(&self, id: Id) -> bool {
        self.wave.contains(&id)
    }

    /// `id`'s items are about to drop. `Some` replaces them with the shared ones, for a body that
    /// was behind; the soul holds nothing afterwards, so whoever follows drops nothing again.
    pub fn drops(&mut self, id: Id) -> Option<Vec<S>> {
        let death = self.death.take_if(|death| death.victim == id)?;
        if death.keep {
            return None;
        }
        let items = self.empty_items();
        death.behind.then_some(items)
    }
    fn empty_items(&mut self) -> Vec<S> {
        let items = std::mem::replace(&mut self.shared.items, vec![None; ITEM_SLOTS]);
        self.bump(ITEMS);
        items.into_iter().flatten().collect()
    }

    /// Ends a death whose items were never asked about.
    fn finish_death<W: World<Item = S, Effect = K>>(&mut self, world: &mut W) {
        if let Some(death) = self.death.take().filter(|death| !death.keep) {
            let items = self.empty_items();
            if death.behind {
                for item in items {
                    world.drop_item(death.victim, item);
                }
            }
        }
    }

    pub fn respawned<W: World<Item = S, Effect = K>>(&mut self, world: &mut W, id: Id) {
        self.wave.remove(&id);
        self.doomed.remove(&id);
        if let Some(body) = self.bodies.get_mut(&id) {
            body.dead = false;
            body.base = None;
        }
        self.adopt(world, id);
    }

    // --- Capturing and giving

    /// Gives `id` the whole shared state, whatever it had.
    fn adopt<W: World<Item = S, Effect = K>>(&mut self, world: &mut W, id: Id) {
        if self.bodies.get(&id).is_none_or(|body| body.dead)
            || !matches!(world.presence(id), Some(Presence::Alive { .. }))
        {
            return;
        }
        let (Some(items), Some(ender), Some(vitals), Some(effects)) = (
            world.items(id),
            world.ender(id),
            world.vitals(id),
            self.read_effects(world, id),
        ) else {
            return;
        };
        let base = Base {
            items,
            ender,
            vitals,
            effects,
            tick: self.tick,
        };
        if let Some(body) = self.bodies.get_mut(&id) {
            body.base = Some(base);
            body.dirty = 0;
            body.echo = Echo::default();
            body.saved_by_totem = false;
        }
        self.give(world, id, ALL);
    }

    fn sync<W: World<Item = S, Effect = K>>(&mut self, world: &mut W, id: Id) {
        let behind = self.behind(id);
        self.mark(id, behind);
        self.capture(world, id);
        // The capture may have changed more, or have ended with the soul's last health gone.
        let behind = self.behind(id);
        self.give(world, id, behind);
    }

    /// Merges what `id` changed in its dirty parts into the shared state.
    fn capture<W: World<Item = S, Effect = K>>(&mut self, world: &mut W, id: Id) {
        let is_bearer = self.bearer(world).is_none_or(|bearer| bearer == id);
        let shares = self.shares(id);
        let Some(body) = self.bodies.get_mut(&id) else {
            return;
        };
        let dirty = std::mem::take(&mut body.dirty) & shares;
        let Some(mut base) = body.base.take() else {
            return;
        };
        let mut echo = body.echo;
        let mut changed = 0;
        if dirty & VITALS != 0 {
            body.echo = Echo::default();
        }
        let saved = dirty & VITALS != 0 && std::mem::take(&mut body.saved_by_totem);
        if dirty & ITEMS != 0
            && let Some(items) = world.items(id)
        {
            changed |= self.merge_items(world, id, &base.items, &items);
            base.items = items;
        }
        if dirty & ENDER != 0
            && let Some(ender) = world.ender(id)
        {
            changed |= self.merge_ender(world, id, &base.ender, &ender);
            base.ender = ender;
        }
        if dirty & EFFECTS != 0
            && let Some(effects) = self.read_effects(world, id)
        {
            if saved {
                self.shared.effects = effects.clone();
                changed |= EFFECTS;
            } else if effects::merge(&mut self.shared.effects, &base.effects, &effects, self.tick) {
                changed |= EFFECTS;
            }
            base.effects = effects;
        }
        if dirty & VITALS != 0
            && let Some(vitals) = world.vitals(id)
        {
            if !is_bearer {
                echo.exhaustion += self.hunger(world, base.tick);
            }
            if vitals::merge(&mut self.shared.vitals, &base.vitals, &vitals, echo) {
                changed |= VITALS;
            }
            if saved {
                self.shared.vitals.health = vitals.health;
                self.shared.vitals.absorption = vitals.absorption;
                changed |= VITALS;
            }
            base.vitals = vitals;
            base.tick = self.tick;
        }
        // Alone with the change, the body already holds what is now shared.
        let up_to_date = [
            base.items == self.shared.items,
            base.ender == self.shared.ender,
            base.vitals == self.shared.vitals,
            false,
        ];
        self.bump(changed);
        let versions = self.versions;
        if let Some(body) = self.bodies.get_mut(&id) {
            for (i, equal) in up_to_date.into_iter().enumerate() {
                if equal && changed & part(i) != 0 {
                    body.seen[i] = versions[i];
                }
            }
            body.base = Some(base);
        }
    }

    /// The exhaustion the shared hunger effect cost a body since `since`.
    fn hunger<W: World<Item = S, Effect = K>>(&self, world: &W, since: i64) -> f32 {
        self.shared
            .effects
            .iter()
            .filter(|(key, _)| world.is_hunger(key))
            .map(|(_, e)| HUNGER_EXHAUSTION * (e.amplifier + 1) as f32 * (self.tick - since) as f32)
            .sum()
    }

    /// Writes the shared `parts` that differ to `id`, which was just captured.
    fn give<W: World<Item = S, Effect = K>>(&mut self, world: &mut W, id: Id, parts: u8) {
        let Some(body) = self.bodies.get_mut(&id) else {
            return;
        };
        let Some(mut base) = body.base.take() else {
            return;
        };
        // Health written to a body about to die would leave it half alive.
        let parts = match base.vitals.health > 0.0 {
            true => parts,
            false => parts & (ITEMS | ENDER),
        };
        if parts & ITEMS != 0 {
            for (slot, item) in self.shared.items.iter().enumerate() {
                if base.items[slot] != *item && world.set_item(id, slot, item.as_ref()) {
                    base.items[slot] = item.clone();
                }
            }
        }
        if parts & ENDER != 0 {
            for (slot, item) in self.shared.ender.iter().enumerate() {
                if base.ender[slot] != *item && world.set_ender(id, slot, item.as_ref()) {
                    base.ender[slot] = item.clone();
                }
            }
        }
        if parts & EFFECTS != 0 {
            let (now, mut wrote) = (self.tick, false);
            for (key, had) in &base.effects {
                match effects::get(&self.shared.effects, key) {
                    // `addEffect` only ever strengthens: a weaker one goes in once it is gone.
                    Some(to) if to.same(had) || to.beats(had) => {}
                    _ => {
                        world.remove_effect(id, key);
                        wrote = true;
                    }
                }
            }
            for (key, to) in &self.shared.effects {
                if effects::get(&base.effects, key).is_none_or(|had| !to.same(&had)) {
                    let left = if to.ends == NEVER {
                        NEVER
                    } else {
                        (to.ends - now).max(1)
                    };
                    world.add_effect(id, key, Effect { ends: left, ..*to });
                    wrote = true;
                }
            }
            if wrote {
                // An effect moves the numbers too (absorption, a health boost).
                base.effects = self.read_effects(world, id).unwrap_or_default();
                base.vitals = world.vitals(id).unwrap_or(base.vitals);
            }
        }
        // Nor does the soul ever write a death: that is the game's to decide.
        if parts & (VITALS | EFFECTS) != 0
            && self.shared.vitals.health > 0.0
            && base.vitals != self.shared.vitals
        {
            world.set_vitals(id, &base.vitals, &self.shared.vitals);
            base.vitals = world.vitals(id).unwrap_or(base.vitals);
        }
        let versions = self.versions;
        if let Some(body) = self.bodies.get_mut(&id) {
            for (i, version) in versions.into_iter().enumerate() {
                if parts & part(i) != 0 {
                    body.seen[i] = version;
                }
            }
            body.base = Some(base);
        }
    }

    fn read_effects<W: World<Item = S, Effect = K>>(
        &self,
        world: &W,
        id: Id,
    ) -> Option<Effects<K>> {
        let mut effects = world.effects(id)?;
        for (_, effect) in &mut effects {
            effect.ends = effect.ends.saturating_add(self.tick);
        }
        Some(effects)
    }

    fn merge_items<W: World<Item = S, Effect = K>>(
        &mut self,
        world: &mut W,
        id: Id,
        base: &Slots<S>,
        cur: &Slots<S>,
    ) -> u8 {
        let merged = inventory::merge(&mut self.shared.items, base, cur, 0..MAIN_SLOTS, world);
        for item in merged.overflow {
            world.drop_item(id, item);
        }
        if merged.changed { ITEMS } else { 0 }
    }

    fn merge_ender<W: World<Item = S, Effect = K>>(
        &mut self,
        world: &mut W,
        id: Id,
        base: &Slots<S>,
        cur: &Slots<S>,
    ) -> u8 {
        let merged = inventory::merge(&mut self.shared.ender, base, cur, 0..ENDER_SLOTS, world);
        for item in merged.overflow {
            world.drop_item(id, item);
        }
        if merged.changed { ENDER } else { 0 }
    }

    /// Adds `items` a body holds outside its slots (the cursor, a crafting grid) if all of them
    /// fit; otherwise nothing, and the game drops them itself.
    pub fn stow<W: World<Item = S, Effect = K>>(&mut self, world: &W, items: Vec<S>) {
        let mut slots = self.shared.items.clone();
        if items
            .iter()
            .all(|i| inventory::insert(&mut slots, 9, i, 0..MAIN_SLOTS, world) == 0)
        {
            self.shared.items = slots;
            self.bump(ITEMS);
        }
    }
}
