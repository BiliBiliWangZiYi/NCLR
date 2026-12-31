//! A small simulated server: bodies with inventories, a ground for drops, and the order a real
//! tick has (packets, then the players' own ticks, then the end). Everything the soul promises is
//! checked against it, by hand and with random play.
use super::effects::{Effect, Effects, NEVER};
use super::inventory::{self, Limits, Slots, Stack};
use super::vitals::{Echo, Vitals, xp_level, xp_needed, xp_of_level, xp_points};
use super::*;

#[derive(Clone, Debug, PartialEq)]
struct Item {
    kind: u8,
    count: u32,
    damage: u32,
    name: u8,
}

/// Kinds from here on are tools: they do not stack and wear out at 100.
const TOOL: u8 = 100;
const APPLE: u8 = 1;
const STONE: u8 = 2;

fn item(kind: u8, count: u32) -> Item {
    Item {
        kind,
        count,
        damage: 0,
        name: 0,
    }
}

impl Stack for Item {
    fn count(&self) -> u32 {
        self.count
    }
    fn with_count(&self, count: u32) -> Self {
        assert!(count > 0, "an empty stack");
        Self {
            count,
            ..self.clone()
        }
    }
    fn same_item(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
    fn stacks_with(&self, other: &Self) -> bool {
        self.kind == other.kind && self.damage == other.damage && self.name == other.name
    }
    fn damage(&self) -> u32 {
        self.damage
    }
    fn with_damage(&self, damage: u32) -> Self {
        Self {
            damage,
            ..self.clone()
        }
    }
    fn same_but_damage(&self, other: &Self) -> bool {
        self.kind == other.kind && self.name == other.name
    }
}

struct SimBody {
    items: Slots<Item>,
    ender: Slots<Item>,
    vitals: Vitals,
    effects: Effects<&'static str>,
    presence: Presence,
}

impl SimBody {
    fn new() -> Self {
        Self {
            items: vec![None; ITEM_SLOTS],
            ender: vec![None; ENDER_SLOTS],
            vitals: Vitals::fresh(0),
            effects: Vec::new(),
            presence: Presence::Alive { mortal: true },
        }
    }
}

#[derive(Default)]
struct Sim {
    bodies: BTreeMap<Id, SimBody>,
    ground: Vec<Item>,
    keep: bool,
    writes: usize,
}

impl Limits<Item> for Sim {
    fn max_stack(&self, stack: &Item) -> u32 {
        if stack.kind >= TOOL { 1 } else { 64 }
    }
    fn max_damage(&self, _: &Item) -> u32 {
        100
    }
}

impl World for Sim {
    type Item = Item;
    type Effect = &'static str;
    fn presence(&self, id: Id) -> Option<Presence> {
        let body = self.bodies.get(&id)?;
        Some(match body.vitals.health > 0.0 {
            true => body.presence,
            false => Presence::Dead,
        })
    }
    fn items(&self, id: Id) -> Option<Slots<Item>> {
        self.bodies.get(&id).map(|b| b.items.clone())
    }
    fn ender(&self, id: Id) -> Option<Slots<Item>> {
        self.bodies.get(&id).map(|b| b.ender.clone())
    }
    fn vitals(&self, id: Id) -> Option<Vitals> {
        self.bodies.get(&id).map(|b| b.vitals)
    }
    fn effects(&self, id: Id) -> Option<Effects<&'static str>> {
        self.bodies.get(&id).map(|b| b.effects.clone())
    }
    fn is_hunger(&self, effect: &&'static str) -> bool {
        *effect == "hunger"
    }
    fn set_item(&mut self, id: Id, slot: usize, item: Option<&Item>) -> bool {
        self.writes += 1;
        let body = self.bodies.get_mut(&id).unwrap();
        assert_ne!(
            body.presence,
            Presence::Dead,
            "the game refuses writes to the dead"
        );
        body.items[slot] = item.cloned();
        true
    }
    fn set_ender(&mut self, id: Id, slot: usize, item: Option<&Item>) -> bool {
        self.writes += 1;
        self.bodies.get_mut(&id).unwrap().ender[slot] = item.cloned();
        true
    }
    fn set_vitals(&mut self, id: Id, _: &Vitals, to: &Vitals) {
        self.writes += 1;
        assert!(to.health > 0.0, "the soul never writes a death");
        let body = self.bodies.get_mut(&id).unwrap();
        assert!(body.vitals.health > 0.0, "a dying body is left alone");
        let max_health = body.vitals.max_health;
        body.vitals = Vitals {
            health: to.health.min(max_health),
            max_health,
            ..*to
        };
    }
    fn add_effect(&mut self, id: Id, key: &&'static str, effect: Effect) {
        self.writes += 1;
        let body = self.bodies.get_mut(&id).unwrap();
        body.give_effect(key, effect);
    }
    fn remove_effect(&mut self, id: Id, key: &&'static str) {
        self.writes += 1;
        self.bodies
            .get_mut(&id)
            .unwrap()
            .effects
            .retain(|(k, _)| k != key);
    }
    fn drop_item(&mut self, _: Id, item: Item) {
        self.ground.push(item);
    }
    fn keep_inventory(&self) -> bool {
        self.keep
    }
}

impl SimBody {
    /// As vanilla's `addEffect`: only a stronger or longer one takes.
    fn give_effect(&mut self, key: &'static str, effect: Effect) {
        if effects::get(&self.effects, &key).is_none_or(|had| effect.beats(&had)) {
            self.effects.retain(|(k, _)| *k != key);
            self.effects.push((key, effect));
        }
        if key == "absorption" {
            self.vitals.absorption = self
                .vitals
                .absorption
                .max(4.0 * (effect.amplifier + 1) as f32);
        }
    }
}

fn lasting(amplifier: i32, ends: i64) -> Effect {
    Effect {
        amplifier,
        ends,
        ambient: false,
        visible: true,
        show_icon: true,
    }
}

struct Server {
    sim: Sim,
    /// At no health, but not dead before its own next tick, as in the game.
    dying: Vec<Id>,
    soul: Soul<Item, &'static str>,
}

impl Server {
    fn with(players: u128) -> Self {
        let mut server = Self {
            sim: Sim::default(),
            dying: Vec::new(),
            soul: Soul::default(),
        };
        for id in 1..=players {
            server.join(id, SimBody::new());
        }
        server.tick();
        server
    }
    fn join(&mut self, id: Id, body: SimBody) {
        self.sim.bodies.insert(id, body);
        self.soul.join(&mut self.sim, id);
    }
    fn leave(&mut self, id: Id) -> SimBody {
        self.soul.leave(&mut self.sim, id);
        self.sim.bodies.remove(&id).unwrap()
    }
    fn body(&mut self, id: Id) -> &mut SimBody {
        self.sim.bodies.get_mut(&id).unwrap()
    }
    /// A packet of `id`'s, handled as the game does right after the mod heard it.
    fn act<R>(&mut self, id: Id, action: impl FnOnce(&mut SimBody, &mut Vec<Item>) -> R) -> R {
        self.soul.before_act(&mut self.sim, id, ALL);
        action(self.sim.bodies.get_mut(&id).unwrap(), &mut self.sim.ground)
    }
    /// Something that happens to `id` with no packet: a pickup, a hit.
    fn happens(&mut self, id: Id, what: impl FnOnce(&mut SimBody, &mut Vec<Item>)) {
        what(self.sim.bodies.get_mut(&id).unwrap(), &mut self.sim.ground);
        self.soul.mark(id, ALL);
    }
    fn hit(&mut self, id: Id, damage: f32) {
        let body = self.body(id);
        body.vitals.health = (body.vitals.health - damage).max(0.0);
        self.soul.hurt(id);
        if self.body(id).vitals.health <= 0.0 {
            self.dying.push(id);
        }
    }
    /// The game's `die`: the hook, the drops as the mods leave them, an empty inventory.
    fn die(&mut self, id: Id) {
        if self.body(id).presence == Presence::Dead {
            return;
        }
        self.body(id).vitals.health = 0.0;
        self.body(id).presence = Presence::Dead;
        self.soul.died(&mut self.sim, id);
        if !self.sim.keep {
            let empty = vec![None; ITEM_SLOTS];
            let own = std::mem::replace(&mut self.body(id).items, empty);
            let drops = self
                .soul
                .drops(id)
                .unwrap_or_else(|| own.into_iter().flatten().collect());
            self.sim.ground.extend(drops);
        }
    }
    fn respawn(&mut self, id: Id) {
        let keep = self.sim.keep;
        let body = self.body(id);
        assert_eq!(body.presence, Presence::Dead);
        let old = std::mem::replace(body, SimBody::new());
        body.ender = old.ender;
        if keep {
            body.items = old.items;
            body.vitals.xp = old.vitals.xp;
        }
        self.soul.respawned(&mut self.sim, id);
    }
    fn tick(&mut self) {
        self.soul.start_tick();
        for id in std::mem::take(&mut self.dying) {
            if self.sim.bodies.contains_key(&id) {
                self.die(id);
            }
        }
        for body in self.sim.bodies.values_mut() {
            for (_, effect) in &mut body.effects {
                if effect.ends != NEVER {
                    effect.ends -= 1;
                }
            }
            body.effects.retain(|(_, effect)| effect.ends > 0);
        }
        for act in self.soul.end_tick(&mut self.sim) {
            match act {
                Act::Finish(id) => self.hit(id, 1000.0),
                Act::Follow(id) => self.hit(id, 1000.0),
                Act::Respawn(id) => self.respawn(id),
            }
        }
    }
    fn ticks(&mut self, count: usize) {
        for _ in 0..count {
            self.tick();
        }
    }
    fn assert_in_step(&self) {
        for (id, body) in &self.sim.bodies {
            if matches!(body.presence, Presence::Alive { .. }) {
                assert_eq!(body.items, self.soul.shared.items, "items of {id}");
                assert_eq!(body.ender, self.soul.shared.ender, "ender chest of {id}");
                assert_eq!(body.vitals, self.soul.shared.vitals, "vitals of {id}");
            }
        }
    }
    /// How many of `kind` exist: once in the soul, and on the ground.
    fn exist(&self, kind: u8) -> u32 {
        let shared = self
            .soul
            .shared
            .items
            .iter()
            .chain(&self.soul.shared.ender)
            .flatten();
        shared
            .chain(&self.sim.ground)
            .filter(|i| i.kind == kind)
            .map(|i| i.count)
            .sum()
    }
}

/// Takes one of what `slot` holds, as eating or placing does. Whether there was one.
fn use_one(body: &mut SimBody, slot: usize) -> bool {
    let Some(held) = body.items[slot].take() else {
        return false;
    };
    body.items[slot] = (held.count > 1).then(|| held.with_count(held.count - 1));
    true
}

#[test]
fn a_pickup_reaches_everyone() {
    let mut server = Server::with(3);
    server.happens(2, |body, _| body.items[0] = Some(item(STONE, 5)));
    server.tick();
    server.assert_in_step();
    assert_eq!(server.exist(STONE), 5);
}

#[test]
fn the_last_apple_is_eaten_once() {
    let mut server = Server::with(2);
    server.happens(1, |body, _| body.items[0] = Some(item(APPLE, 1)));
    server.tick();
    let first = server.act(1, |body, _| use_one(body, 0));
    let second = server.act(2, |body, _| use_one(body, 0));
    server.tick();
    assert!(first && !second, "only one of them had the apple");
    assert_eq!(server.exist(APPLE), 0);
    server.assert_in_step();
}

#[test]
fn both_dropping_the_same_stack_in_one_tick_drops_it_once() {
    let mut server = Server::with(2);
    server.happens(1, |body, _| body.items[4] = Some(item(STONE, 64)));
    server.tick();
    for id in [1, 2] {
        server.act(id, |body, ground| ground.extend(body.items[4].take()));
    }
    server.tick();
    assert_eq!(server.exist(STONE), 64);
    server.assert_in_step();
}

#[test]
fn two_pickups_in_one_tick_both_count() {
    let mut server = Server::with(2);
    server.happens(1, |body, _| body.items[0] = Some(item(STONE, 60)));
    server.tick();
    // The world's own phase: neither has seen the other's change.
    server.happens(1, |body, _| body.items[0] = Some(item(STONE, 64)));
    server.happens(2, |body, _| body.items[0] = Some(item(STONE, 63)));
    server.tick();
    assert_eq!(server.exist(STONE), 67);
    server.assert_in_step();
}

#[test]
fn a_move_that_races_a_use_is_not_a_copy() {
    let mut server = Server::with(2);
    server.happens(1, |body, _| body.items[0] = Some(item(APPLE, 1)));
    server.tick();
    // Both at once, unseen by each other: one eats it, the other moves it.
    server.happens(1, |body, _| assert!(use_one(body, 0)));
    server.happens(2, |body, _| body.items[5] = body.items[0].take());
    server.tick();
    assert_eq!(server.exist(APPLE), 0);
    server.assert_in_step();
}

#[test]
fn wear_from_two_bodies_adds_up() {
    let mut server = Server::with(2);
    server.happens(1, |body, _| body.items[0] = Some(item(TOOL, 1)));
    server.tick();
    for id in [1, 2] {
        server.happens(id, |body, _| body.items[0].as_mut().unwrap().damage += 3);
    }
    server.tick();
    assert_eq!(server.soul.shared.items[0].as_ref().unwrap().damage, 6);
    server.assert_in_step();
}

#[test]
fn a_renamed_item_stays_one_item() {
    let mut server = Server::with(2);
    server.happens(1, |body, _| body.items[0] = Some(item(TOOL, 1)));
    server.tick();
    server.happens(1, |body, _| body.items[0].as_mut().unwrap().damage += 1);
    server.happens(2, |body, _| body.items[0].as_mut().unwrap().name = 7);
    server.tick();
    assert_eq!(server.exist(TOOL), 1);
    assert_eq!(server.soul.shared.items[0].as_ref().unwrap().name, 7);
    server.assert_in_step();
}

#[test]
fn a_full_inventory_drops_the_rest_once() {
    let mut server = Server::with(2);
    server.happens(1, |body, _| {
        for slot in 0..MAIN_SLOTS - 1 {
            body.items[slot] = Some(item(STONE, 64));
        }
    });
    server.tick();
    let last = MAIN_SLOTS - 1;
    server.happens(1, |body, _| body.items[last] = Some(item(APPLE, 64)));
    server.happens(2, |body, _| body.items[last] = Some(item(3, 10)));
    server.tick();
    assert_eq!((server.exist(APPLE), server.exist(3)), (64, 10));
    assert_eq!(server.sim.ground.len(), 1);
    server.assert_in_step();
}

#[test]
fn hits_and_heals_add_up() {
    let mut server = Server::with(3);
    server.hit(1, 4.0);
    server.hit(2, 5.0);
    server.tick();
    assert_eq!(server.soul.shared.vitals.health, 11.0);
    server.happens(3, |body, _| body.vitals.health += 6.0);
    server.tick();
    assert_eq!(server.soul.shared.vitals.health, 17.0);
    server.assert_in_step();
}

#[test]
fn hits_that_only_kill_together_kill_everyone_once() {
    let mut server = Server::with(3);
    server.happens(1, |body, _| {
        body.items[0] = Some(item(STONE, 7));
        body.vitals.xp = 500;
    });
    server.tick();
    server.hit(1, 11.0);
    server.hit(2, 11.0);
    server.ticks(4);
    assert!(
        server
            .sim
            .bodies
            .values()
            .all(|b| b.presence == Presence::Dead)
    );
    assert_eq!(server.exist(STONE), 7);
    assert_eq!(server.sim.ground.len(), 1);
    assert_eq!(server.soul.shared.vitals.xp, 0);
}

#[test]
fn one_death_is_everyones_and_one_respawn_too() {
    let mut server = Server::with(4);
    server.happens(1, |body, _| body.items[0] = Some(item(STONE, 7)));
    server.tick();
    server.hit(3, 50.0);
    server.ticks(3);
    assert!(
        server
            .sim
            .bodies
            .values()
            .all(|b| b.presence == Presence::Dead)
    );
    assert_eq!(server.exist(STONE), 7, "dropped by one body only");
    server.respawn(2);
    server.ticks(2);
    assert!(
        server
            .sim
            .bodies
            .values()
            .all(|b| b.presence != Presence::Dead)
    );
    assert_eq!(server.soul.shared.vitals, Vitals::fresh(0));
    server.assert_in_step();
    // The next death counts again.
    server.happens(1, |body, _| body.items[0] = Some(item(APPLE, 3)));
    server.tick();
    server.hit(2, 50.0);
    server.ticks(4);
    assert_eq!(server.exist(APPLE), 3);
    assert_eq!(
        server.sim.ground.iter().filter(|i| i.kind == APPLE).count(),
        1
    );
}

/// The first one back must not find what is left of the others' lives.
#[test]
fn respawning_before_the_others_have_died_is_a_fresh_start() {
    let mut server = Server::with(3);
    server.hit(1, 50.0);
    server.tick();
    assert_eq!(server.body(1).presence, Presence::Dead);
    server.respawn(1);
    server.ticks(20);
    assert!(
        server
            .sim
            .bodies
            .values()
            .all(|b| b.presence != Presence::Dead)
    );
    server.assert_in_step_health(20.0);
}

#[test]
fn two_deaths_in_the_same_tick_drop_once() {
    let mut server = Server::with(3);
    server.happens(1, |body, _| body.items[0] = Some(item(STONE, 7)));
    server.tick();
    server.hit(1, 50.0);
    server.hit(2, 50.0);
    server.ticks(4);
    assert_eq!(server.exist(STONE), 7);
    assert!(
        server
            .sim
            .bodies
            .values()
            .all(|b| b.presence == Presence::Dead)
    );
}

#[test]
fn a_death_drops_what_others_just_picked_up() {
    let mut server = Server::with(2);
    server.happens(1, |body, _| body.items[3] = Some(item(STONE, 9)));
    server.hit(2, 50.0);
    server.ticks(4);
    assert_eq!(server.sim.ground, [item(STONE, 9)]);
    assert!(server.soul.shared.items.iter().all(Option::is_none));
}

#[test]
fn keep_inventory_keeps_everything() {
    let mut server = Server::with(3);
    server.sim.keep = true;
    server.happens(1, |body, _| {
        body.items[0] = Some(item(STONE, 7));
        body.vitals.xp = 90;
    });
    server.tick();
    server.hit(2, 50.0);
    server.ticks(4);
    server.respawn(1);
    server.ticks(2);
    assert_eq!((server.exist(STONE), server.sim.ground.len()), (7, 0));
    assert_eq!(server.soul.shared.vitals.xp, 90);
    server.assert_in_step();
}

#[test]
fn a_totem_saves_the_soul() {
    let mut server = Server::with(3);
    server.happens(1, |body, _| body.effects.push(("speed", lasting(0, 900))));
    server.hit(1, 6.0);
    server.happens(2, |body, _| {
        body.vitals.health = 1.0;
        body.effects = vec![("regeneration", lasting(1, 900))];
    });
    server.soul.totem(2);
    server.tick();
    assert_eq!(server.soul.shared.vitals.health, 1.0);
    for body in server.sim.bodies.values() {
        assert_eq!(
            body.effects.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
            ["regeneration"]
        );
    }
    server.assert_in_step();
}

#[test]
fn effects_spread_run_out_and_are_cured_together() {
    let mut server = Server::with(3);
    server.act(1, |body, _| body.give_effect("speed", lasting(1, 200)));
    server.ticks(20);
    for body in server.sim.bodies.values() {
        let left = effects::get(&body.effects, &"speed").unwrap().ends;
        assert!((170..=190).contains(&left), "{left} ticks left");
    }
    let quiet = server.sim.writes;
    server.ticks(40);
    assert_eq!(server.sim.writes, quiet, "a countdown is not a change");
    server.act(2, |body, _| body.effects.clear());
    server.ticks(2);
    assert!(server.sim.bodies.values().all(|b| b.effects.is_empty()));
    // And one that ends by itself does not come back.
    server.act(3, |body, _| body.give_effect("speed", lasting(0, 60)));
    server.ticks(90);
    assert!(server.sim.bodies.values().all(|b| b.effects.is_empty()));
    assert!(server.soul.shared.effects.is_empty());
}

#[test]
fn absorption_is_shared_not_multiplied() {
    let mut server = Server::with(3);
    server.act(1, |body, _| {
        body.give_effect("absorption", lasting(0, 2400))
    });
    server.ticks(2);
    assert_eq!(server.soul.shared.vitals.absorption, 4.0);
    server.happens(2, |body, _| body.vitals.absorption -= 3.0);
    server.ticks(2);
    assert_eq!(server.soul.shared.vitals.absorption, 1.0);
    server.assert_in_step();
}

#[test]
fn a_lost_health_boost_is_not_damage() {
    let mut server = Server::with(3);
    for id in 1..=3 {
        server.happens(id, |body, _| body.vitals.max_health = 40.0);
    }
    server.happens(1, |body, _| body.vitals.health = 40.0);
    server.tick();
    server.assert_in_step_health(40.0);
    for id in 1..=3 {
        server.happens(id, |body, _| {
            body.vitals.max_health = 20.0;
            body.vitals.health = 20.0;
        });
    }
    server.ticks(2);
    server.assert_in_step_health(20.0);
}

impl Server {
    fn assert_in_step_health(&self, health: f32) {
        assert_eq!(self.soul.shared.vitals.health, health);
        for body in self.sim.bodies.values() {
            assert_eq!(body.vitals.health, health);
        }
    }
}

#[test]
fn poison_in_every_body_hurts_once() {
    let mut server = Server::with(4);
    server.act(1, |body, _| body.give_effect("poison", lasting(0, 400)));
    server.ticks(2);
    let bearer = server.soul.bearer(&server.sim).unwrap();
    for id in 1..=4 {
        server.happens(id, |body, _| body.vitals.health -= 1.0);
        if id != bearer {
            server.soul.echo(
                id,
                Echo {
                    health: -1.0,
                    exhaustion: 0.0,
                    hit: true,
                },
            );
        }
    }
    server.tick();
    server.assert_in_step_health(19.0);
}

#[test]
fn natural_healing_in_every_body_heals_and_costs_once() {
    let mut server = Server::with(3);
    server.hit(1, 5.0);
    server.tick();
    let bearer = server.soul.bearer(&server.sim).unwrap();
    for id in 1..=3 {
        server.happens(id, |body, _| {
            body.vitals.health += 1.0;
            body.vitals.exhaustion += 3.0;
        });
        if id != bearer {
            server.soul.echo(
                id,
                Echo {
                    health: 1.0,
                    exhaustion: 3.0,
                    hit: false,
                },
            );
        }
    }
    server.tick();
    server.assert_in_step_health(16.0);
    assert_eq!(server.soul.shared.vitals.exhaustion, 3.0);
}

/// `FoodData.tick`'s first half.
fn food_tick(vitals: &mut Vitals) {
    if vitals.exhaustion > 4.0 {
        vitals.exhaustion -= 4.0;
        if vitals.saturation > 0.0 {
            vitals.saturation = (vitals.saturation - 1.0).max(0.0);
        } else {
            vitals.food = (vitals.food - 1).max(0);
        }
    }
}

#[test]
fn hunger_costs_what_was_done_not_how_many_are_there() {
    // The same total exertion, by one body or spread over five, must cost about the same.
    let mut spent = Vec::new();
    for players in [1u128, 5] {
        let mut server = Server::with(players);
        for _ in 0..4000 {
            for id in 1..=players {
                server.happens(id, |body, _| {
                    body.vitals.exhaustion += 0.05 / players as f32;
                    food_tick(&mut body.vitals);
                });
            }
            server.tick();
        }
        let v = server.soul.shared.vitals;
        spent.push(25.0 - v.food as f32 - v.saturation + v.exhaustion / 4.0);
    }
    assert!((spent[0] - spent[1]).abs() <= 1.5, "{spent:?}");
}

#[test]
fn experience_adds_up_and_an_enchantment_costs_once() {
    let mut server = Server::with(2);
    server.happens(1, |body, _| body.vitals.xp += 30);
    server.happens(2, |body, _| body.vitals.xp += 12);
    server.tick();
    assert_eq!(server.soul.shared.vitals.xp, 42);
    server.act(1, |body, _| body.vitals.xp -= 40);
    server.tick();
    assert_eq!(server.soul.shared.vitals.xp, 2);
    server.assert_in_step();
}

#[test]
fn experience_points_and_levels_agree() {
    for level in 0..200 {
        assert_eq!(
            xp_of_level(level) + xp_needed(level),
            xp_of_level(level + 1),
            "level {level}"
        );
    }
    for points in (0..200_000).step_by(37) {
        let (level, into) = xp_level(points);
        let progress = into as f32 / xp_needed(i64::from(level)) as f32;
        assert_eq!(xp_points(level, progress), points);
    }
}

#[test]
fn newcomers_bring_their_things_once() {
    let mut server = Server::with(2);
    server.happens(1, |body, _| body.items[0] = Some(item(STONE, 10)));
    server.tick();
    let mut body = SimBody::new();
    body.items[0] = Some(item(APPLE, 5));
    body.ender[0] = Some(item(APPLE, 6));
    body.vitals.xp = 20;
    server.join(9, body);
    server.tick();
    assert_eq!((server.exist(STONE), server.exist(APPLE)), (10, 11));
    server.assert_in_step();
    // Back later with a stale body: what it saved is not added again.
    let stale = server.leave(9);
    server.act(1, |body, ground| ground.extend(body.items[0].take()));
    server.tick();
    server.join(9, stale);
    server.tick();
    assert_eq!((server.exist(STONE), server.exist(APPLE)), (10, 11));
    assert_eq!(server.soul.shared.vitals.xp, 20);
    server.assert_in_step();
}

#[test]
fn leaving_right_after_acting_loses_nothing() {
    let mut server = Server::with(2);
    server.happens(2, |body, _| body.items[0] = Some(item(STONE, 10)));
    server.leave(2);
    server.tick();
    assert_eq!(server.exist(STONE), 10);
    server.assert_in_step();
}

#[test]
fn whoever_left_dead_comes_back_to_life_with_the_others() {
    let mut server = Server::with(2);
    server.hit(1, 50.0);
    server.ticks(4);
    let body = server.leave(2);
    server.respawn(1);
    server.ticks(2);
    server.join(2, body);
    server.ticks(2);
    assert_eq!(server.body(2).presence, Presence::Alive { mortal: true });
    server.assert_in_step();
}

#[test]
fn spectators_share_nothing_until_they_return() {
    let mut server = Server::with(2);
    server.happens(1, |body, _| body.items[0] = Some(item(STONE, 10)));
    server.tick();
    server.soul.before_mode_change(&mut server.sim, 2);
    server.body(2).presence = Presence::Spectator;
    server.ticks(12);
    server.act(1, |body, ground| ground.extend(body.items[0].take()));
    server.ticks(12);
    assert!(
        server.body(2).items[0].is_some(),
        "left alone while watching"
    );
    server.body(2).presence = Presence::Alive { mortal: true };
    let dropped = server.act(2, |body, ground| {
        let held = body.items[0].take();
        ground.extend(held.clone());
        held
    });
    assert_eq!(dropped, None, "what it carried then is the soul's now");
    server.tick();
    assert_eq!(server.exist(STONE), 10);
    server.assert_in_step();
}

#[test]
fn a_restored_soul_wins_over_what_a_body_saved() {
    let mut server = Server::with(1);
    server.happens(1, |body, _| body.items[0] = Some(item(STONE, 10)));
    server.tick();
    let revision = server.soul.revision();
    let saved = std::mem::take(&mut server.soul).shared;
    server.soul.restore(saved, revision);
    let mut old = SimBody::new();
    old.items[0] = Some(item(STONE, 64));
    server.join(1, old);
    server.tick();
    assert_eq!(server.exist(STONE), 10);
    server.assert_in_step();
}

#[test]
fn stowed_items_go_in_whole_or_not_at_all() {
    let mut server = Server::with(1);
    server
        .soul
        .stow(&server.sim, vec![item(APPLE, 3), item(STONE, 2)]);
    assert_eq!((server.exist(APPLE), server.exist(STONE)), (3, 2));
    server.soul.shared.items = vec![Some(item(5, 64)); ITEM_SLOTS];
    server.soul.stow(&server.sim, vec![item(APPLE, 3)]);
    assert_eq!(server.exist(APPLE), 0);
}

#[test]
fn nothing_is_written_while_nothing_happens() {
    let mut server = Server::with(8);
    server.happens(1, |body, _| body.items[0] = Some(item(STONE, 10)));
    server.ticks(3);
    let (writes, revision) = (server.sim.writes, server.soul.revision());
    server.ticks(1000);
    assert_eq!(
        (server.sim.writes, server.soul.revision()),
        (writes, revision)
    );
}

/// A small random source, so a failure names the seed that shows it again.
struct Random(u64);
impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
}

/// Random play: clicks, drops, pickups, crafting, eating, ender chests, hits, deaths, leaving and
/// coming back, many in the same tick. Every item that ever existed is accounted for.
#[test]
fn random_play_never_copies_or_loses_an_item() {
    for seed in 1..=400u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut server = Server::with(4);
        let mut away: Vec<(Id, SimBody)> = Vec::new();
        let mut expected = [0u32; 6];
        for _ in 0..150 {
            for _ in 0..random.below(8) {
                let ids: Vec<Id> = server
                    .sim
                    .bodies
                    .iter()
                    .filter(|(_, b)| b.presence != Presence::Dead && b.vitals.health > 0.0)
                    .map(|(&id, _)| id)
                    .collect();
                let Some(&id) = ids.get(random.below(ids.len().max(1))) else {
                    break;
                };
                let (a, b) = (random.below(MAIN_SLOTS), random.below(MAIN_SLOTS));
                match random.below(12) {
                    0..=2 => server.act(id, |body, _| body.items.swap(a, b)),
                    3 => server.act(id, |body, ground| ground.extend(body.items[a].take())),
                    4 => {
                        let kind = server.act(id, |body, _| {
                            let kind = body.items[a].as_ref().map(|i| i.kind);
                            use_one(body, a);
                            kind
                        });
                        if let Some(kind) = kind {
                            expected[kind as usize] -= 1;
                        }
                    }
                    5 => server.act(id, |body, _| {
                        let e = b % ENDER_SLOTS;
                        std::mem::swap(&mut body.items[a], &mut body.ender[e]);
                    }),
                    6..=8 => {
                        // New items, by an event the mod only hears of afterwards.
                        let kind = 1 + random.below(5) as u8;
                        let count = 1 + random.below(64) as u32;
                        let new = item(kind, count);
                        let limits = Sim::default();
                        let mut left = 0;
                        // The world phase starts with the packets' changes in: bodies see them.
                        server.soul.before_act(&mut server.sim, id, 0);
                        server.happens(id, |body, _| {
                            left =
                                inventory::insert(&mut body.items, a, &new, 0..MAIN_SLOTS, &limits);
                        });
                        expected[kind as usize] += count - left;
                    }
                    9 => {
                        // Pick something up again.
                        if let Some(found) = server.sim.ground.pop() {
                            let limits = Sim::default();
                            server.happens(id, |body, ground| {
                                let left = inventory::insert(
                                    &mut body.items,
                                    b,
                                    &found,
                                    0..MAIN_SLOTS,
                                    &limits,
                                );
                                if left > 0 {
                                    ground.push(found.with_count(left));
                                }
                            });
                        }
                    }
                    10 => server.hit(id, random.below(9) as f32),
                    _ => match away.pop() {
                        Some((id, body)) => server.join(id, body),
                        None if ids.len() > 2 => {
                            let body = server.leave(id);
                            away.push((id, body));
                        }
                        None => {}
                    },
                }
            }
            server.tick();
            let dead: Vec<Id> = server
                .sim
                .bodies
                .iter()
                .filter(|(_, b)| b.presence == Presence::Dead)
                .map(|(&id, _)| id)
                .collect();
            if dead.len() == server.sim.bodies.len() {
                server.respawn(dead[random.below(dead.len())]);
                server.ticks(2);
            }
            for kind in 1..6u8 {
                assert_eq!(
                    server.exist(kind),
                    expected[kind as usize],
                    "kind {kind}, seed {seed}"
                );
            }
        }
        server.ticks(2);
        server.assert_in_step();
    }
}

/// The time a tick takes, printed by `cargo test --release -- --ignored --nocapture tick_cost`.
#[test]
#[ignore = "a measurement, not a check"]
fn tick_cost() {
    for players in [2u128, 10, 50] {
        let mut server = Server::with(players);
        for slot in 0..MAIN_SLOTS {
            server.body(1).items[slot] = Some(item(1 + slot as u8, 20));
        }
        server.soul.mark(1, ALL);
        server.ticks(2);
        for (name, busy) in [("idle", false), ("everyone clicking every tick", true)] {
            let rounds = 20_000;
            let start = std::time::Instant::now();
            for n in 0..rounds {
                if busy {
                    for id in 1..=players {
                        server.soul.before_act(&mut server.sim, id, ITEMS);
                        server.body(id).items.swap(n % 36, (n + 7) % 36);
                    }
                }
                server.soul.start_tick();
                server.soul.end_tick(&mut server.sim);
            }
            let each = start.elapsed().as_nanos() as f64 / rounds as f64 / 1000.0;
            println!("{players:>3} players, {name}: {each:.2} us a tick");
        }
    }
}
