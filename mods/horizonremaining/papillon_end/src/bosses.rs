//! The bosses' fights: the Void Worm, the Shulker Queen, the Void Guardian and the ancient dragons.
use crate::util::*;
use mod_api::{BossBarColor, BossBarOverlay, EntityRef, Host, LevelRef, LivingRef, MobRef, PlayerRef, Pose, ServerHost};
use std::collections::VecDeque;
use std::f64::consts::{PI, TAU};

trait EntityPoseCompat {
    fn set_pose(&self, _host: &mut dyn ServerHost, _pose: Pose, _forced: bool) {}
}
impl EntityPoseCompat for EntityRef {}


/// Poses the client reads as a boss's gesture; see `client::renderers`.
pub const OPEN: Pose = Pose::Roaring;
pub const CASTING: Pose = Pose::Emerging;

const HOME: &str = "papillon_end.home.";
/// Without anyone to fight for this long, a boss recovers and starts over.
const RESET: i32 = 200;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Dragon {
    Aurora,
    Void,
    Obsidian,
}
enum Fight {
    Worm(Worm),
    Queen(Queen),
    Guardian(Guardian),
    Dragon(Dragon, Flight),
}
pub struct Boss {
    kind: &'static str,
    fight: Fight,
    home: Option<[i32; 3]>,
    alone: i32,
    health: f32,
}
/// What every fight needs to know this tick.
struct Turn {
    level: LevelRef,
    living: LivingRef,
    me: EntityRef,
    at: V3,
    age: i32,
    home: V3,
    /// 0 to 1.
    health: f32,
}
impl Turn {
    fn enraged(&self) -> bool {
        self.health < 0.5
    }
    fn sound(&self, host: &mut dyn ServerHost, name: &str, volume: f32, pitch: f32) {
        hostile_sound(host, self.level, name, self.at, volume, pitch);
    }
    fn fx(&self, host: &mut dyn ServerHost, name: &str, up: f64, count: i32, spread: V3, speed: f64) {
        particles(host, self.level, name, add(self.at, [0.0, up, 0.0]), count, spread, speed);
    }
    /// Moves towards `goal`, facing it, or facing `face`.
    fn glide(&self, host: &mut dyn ServerHost, goal: V3, speed: f64, face: Option<V3>) {
        let motion = step(sub(goal, self.at), speed);
        self.me.set_velocity(host, motion);
        let gaze = face.map_or(motion, |f| flat(sub(f, self.at)));
        if len(flat(gaze)) > 0.01 {
            let [yaw, pitch] = angles(gaze);
            self.me.set_rotation(host, yaw, pitch);
        }
    }
    fn hit(&self, host: &mut dyn ServerHost, victim: PlayerRef, amount: f32) -> bool {
        strike(host, self.me, victim.entity(), amount)
    }
    fn touches(&self, host: &dyn Host, player: PlayerRef, margin: f64) -> bool {
        let (Some([a, b]), Some([c, d])) = (self.me.bounding_box(host), player.entity().bounding_box(host)) else { return false };
        (0..3).all(|i| a[i] - margin <= d[i] && c[i] <= b[i] + margin)
    }
}

/// The boss bar of the boss with this entity id.
fn bar_id(entity: u32) -> String {
    format!("papillon_end:boss_{entity}")
}
pub fn remove_bar(host: &mut dyn ServerHost, entity: u32) {
    if let Some(bar) = host.boss_bar(&bar_id(entity)) {
        bar.remove(host);
    }
}
/// Bars a crash left in the save.
pub fn sweep_bars(host: &mut dyn ServerHost) {
    let left: Vec<_> = host.boss_bars();
    for bar in left {
        if bar.id(host).is_some_and(|id| id.starts_with("papillon_end:boss_")) {
            bar.remove(host);
        }
    }
}

fn parse_home(tag: &str) -> Option<[i32; 3]> {
    let mut numbers = tag.strip_prefix(HOME)?.split('.').map(str::parse);
    let mut next = || numbers.next()?.ok();
    Some([next()?, next()?, next()?])
}

impl Boss {
    pub fn of(kind: &str) -> Option<Self> {
        let (kind, fight) = match kind {
            "void_worm" => ("void_worm", Fight::Worm(Worm::default())),
            "shulker_queen" => ("shulker_queen", Fight::Queen(Queen::default())),
            "void_guardian" => ("void_guardian", Fight::Guardian(Guardian::default())),
            "aurora_dragon" => ("aurora_dragon", Fight::Dragon(Dragon::Aurora, Flight::default())),
            "void_dragon" => ("void_dragon", Fight::Dragon(Dragon::Void, Flight::default())),
            "obsidian_dragon" => ("obsidian_dragon", Fight::Dragon(Dragon::Obsidian, Flight::default())),
            _ => return None,
        };
        Some(Self { kind, fight, home: None, alone: 0, health: 1.0 })
    }

    pub fn prepare(&self, host: &mut dyn ServerHost, me: EntityRef) {
        if let Some(living) = host.living(me) {
            MobRef::new(living.entity()).set_persistence_required(host);
        }
        if !matches!(self.fight, Fight::Guardian(_)) {
            me.set_no_gravity(host, true);
        }
        if matches!(self.fight, Fight::Worm(_) | Fight::Dragon(..)) {
            me.set_no_physics(host, true);
        }
    }

    /// The share of a blow that goes through its shield.
    pub fn shield(&self) -> f32 {
        match &self.fight {
            Fight::Queen(queen) if queen.crystals > 0 => 0.0,
            Fight::Queen(queen) if !queen.open => 0.15,
            Fight::Guardian(guardian) if guardian.invulnerable > 0 => 0.0,
            _ => 1.0,
        }
    }

    /// Whether a player this far from its home stands where it fights (see `world::lairs`).
    fn in_arena(&self, away: V3) -> bool {
        let (out, up) = (len(flat(away)), away[1]);
        match self.fight {
            Fight::Worm(_) => out < 13.0,
            Fight::Queen(_) => out < 14.0 && (-4.0..13.0).contains(&up),
            Fight::Guardian(_) => up > -12.0,
            // The rooms under a nest are out of its sight, and so are the galleries around the pit.
            Fight::Dragon(..) => up > -18.0 && (out < 36.0 || up > -8.0),
        }
    }

    pub fn tick(&mut self, host: &mut dyn ServerHost, level: LevelRef, living: LivingRef) {
        let me = living.entity();
        let (Some(at), Some(age)) = (me.position(host), me.tick_count(host)) else { return };
        let home = *self.home.get_or_insert_with(|| {
            let saved = me.tags(host).unwrap_or_default().iter().find_map(|t| parse_home(t));
            saved.unwrap_or_else(|| {
                let here = block_of(at);
                me.add_tag(host, &format!("{HOME}{}.{}.{}", here[0], here[1], here[2]));
                here
            })
        });
        let (Some(now), Some(full)) = (living.health(host), living.max_health(host)) else { return };
        let health = now / full.max(1.0);
        let turn = Turn { level, living, me, at, age, home: centre(home), health };
        if living.alive(host) != Some(true) {
            if matches!(self.fight, Fight::Dragon(..)) && age % 4 == 0 {
                turn.fx(host, "explosion", 1.5, 1, [3.0, 1.5, 3.0], 0.0);
            }
            if age % 20 == 0 || self.health > 0.0 {
                self.health = 0.0;
                self.bar(host, &turn, &[]);
            }
            return;
        }
        let radius = match self.fight {
            Fight::Worm(_) => 48.0,
            Fight::Queen(_) => 30.0,
            Fight::Guardian(_) => 40.0,
            Fight::Dragon(..) => 64.0,
        };
        let mut players = prey_near(host, level, turn.home, radius);
        // Not through the walls of its dungeon.
        players.retain(|p| p.entity().position(host).is_some_and(|at| self.in_arena(sub(at, turn.home))));
        self.alone = if players.is_empty() { self.alone + 1 } else { 0 };
        if self.alone == RESET && health < 1.0 {
            // Whoever fought it is dead or gone: the next fight is a whole one.
            living.set_health(host, full);
            me.teleport_to(host, turn.home, None);
            me.set_pose(host, Pose::Standing, false);
            if let Some(fresh) = Self::of(self.kind) {
                self.fight = fresh.fight;
            }
            return;
        }
        if age % 20 == 0 || (health - self.health).abs() > 1e-3 {
            self.health = health;
            self.bar(host, &turn, &players);
        }
        match &mut self.fight {
            Fight::Worm(worm) => worm.tick(host, &turn, &players),
            Fight::Queen(queen) => queen.tick(host, &turn, &players),
            Fight::Guardian(guardian) => guardian.tick(host, &turn, &players),
            Fight::Dragon(dragon, flight) => flight.tick(host, &turn, &players, *dragon),
        }
    }

    fn bar(&self, host: &mut dyn ServerHost, turn: &Turn, players: &[PlayerRef]) {
        let id = bar_id(turn.me.id());
        let (color, overlay, name) = match &self.fight {
            Fight::Worm(_) => (BossBarColor::Blue, BossBarOverlay::Progress, "blue"),
            Fight::Queen(q) if q.crystals > 0 => (BossBarColor::Purple, BossBarOverlay::Notched10, "gold"),
            Fight::Queen(_) => (BossBarColor::Pink, BossBarOverlay::Notched10, "gold"),
            Fight::Guardian(g) => {
                ([BossBarColor::Purple, BossBarColor::Pink, BossBarColor::Red][g.phase], BossBarOverlay::Progress, "dark_purple")
            }
            Fight::Dragon(Dragon::Aurora, _) => (BossBarColor::Green, BossBarOverlay::Notched20, "green"),
            Fight::Dragon(Dragon::Void, _) => (BossBarColor::Purple, BossBarOverlay::Notched20, "dark_purple"),
            Fight::Dragon(Dragon::Obsidian, _) => (BossBarColor::Red, BossBarOverlay::Notched20, "red"),
        };
        let shielded = matches!(&self.fight, Fight::Queen(q) if q.crystals > 0);
        let color = if turn.enraged() && !shielded && !matches!(self.fight, Fight::Guardian(_)) { BossBarColor::Red } else { color };
        let bar = match host.boss_bar(&id) {
            Some(bar) => bar,
            None if players.is_empty() => return,
            None => {
                let title = colored(&format!("entity.papillon_end.{}", self.kind), name, true);
                let Ok(Some(bar)) = host.create_boss_bar(&id, title) else { return };
                bar.set_max(host, 1000);
                bar.set_overlay(host, overlay);
                bar
            }
        };
        bar.set_value(host, (turn.health.clamp(0.0, 1.0) * 1000.0) as i32);
        bar.set_color(host, color);
        let shown = bar.players(host).unwrap_or_default();
        for player in &shown {
            if !players.iter().any(|p| p.uuid() == player.uuid()) {
                bar.remove_player(host, *player);
            }
        }
        for player in players {
            if !shown.iter().any(|p| p.uuid() == player.uuid()) {
                bar.add_player(host, *player);
            }
        }
    }
}

fn still_prey(host: &dyn Host, turn: &Turn, player: Option<PlayerRef>) -> Option<(PlayerRef, V3)> {
    let player = player.filter(|&p| is_prey(host, p))?;
    let same = player.level(host).is_some_and(|l| l.dimension_id() == turn.level.dimension_id());
    same.then(|| player.entity().position(host)).flatten().map(|at| (player, at))
}
fn nearest(host: &dyn Host, at: V3, players: &[PlayerRef]) -> Option<PlayerRef> {
    let distance = |p: &PlayerRef| p.entity().distance_to_sqr(host, at).unwrap_or(f64::MAX);
    players.iter().copied().min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

// ---------------------------------------------------------------- Void Worm

#[derive(Default, Clone, Copy, PartialEq, Debug)]
enum Hunt {
    #[default]
    Lurk,
    Warn,
    Surge,
    Arc,
    Spit,
}
pub struct Worm {
    mode: Hunt,
    ticks: i32,
    surges: i32,
    prey: Option<PlayerRef>,
    dive: V3,
    trail: Trail,
}
impl Default for Worm {
    fn default() -> Self {
        Self { mode: Hunt::Lurk, ticks: 90, surges: 0, prey: None, dive: [0.0; 3], trail: Trail::default() }
    }
}

/// The path a worm's head has taken, along which its body follows. The renderer keeps its own.
#[derive(Default, Clone)]
pub struct Trail(VecDeque<V3>);
pub const SEGMENTS: usize = 11;
const TRAIL: usize = 220;
const HEAD_BACK: f64 = 1.125;
const SEGMENT: f64 = 1.5;
impl Trail {
    pub fn push(&mut self, head: V3) {
        if self.0.front().is_none_or(|&p| len(sub(p, head)) > 0.2) {
            self.0.push_front(head);
            self.0.truncate(TRAIL);
        }
    }
    /// The joints of the body behind `head`: the first is the neck, the last the tail's end.
    pub fn joints(&self, head: V3, yaw: f32) -> [V3; SEGMENTS + 1] {
        let mut joints = [head; SEGMENTS + 1];
        let (mut next, mut walked, mut wanted, mut previous) = (0, 0.0, HEAD_BACK, head);
        for &point in &self.0 {
            let stretch = len(sub(point, previous));
            while next < joints.len() && stretch > 1e-6 && walked + stretch >= wanted {
                joints[next] = add(previous, scale(sub(point, previous), (wanted - walked) / stretch));
                next += 1;
                wanted += SEGMENT;
            }
            if next == joints.len() {
                return joints;
            }
            walked += stretch;
            previous = point;
        }
        // A worm that has hardly moved yet: straight on from what there is.
        let back = if next >= 2 { unit(sub(joints[next - 1], joints[next - 2])) } else { scale(look(yaw, 0.0), -1.0) };
        let mut last = if next > 0 { joints[next - 1] } else { add(head, scale(back, HEAD_BACK - SEGMENT)) };
        for joint in &mut joints[next..] {
            last = add(last, scale(back, SEGMENT));
            *joint = last;
        }
        joints
    }
}

impl Worm {
    fn lurk(&mut self, host: &mut dyn ServerHost, turn: &Turn) {
        (self.mode, self.ticks, self.prey) = (Hunt::Lurk, if turn.enraged() { 50 } else { 90 }, None);
        turn.me.set_pose(host, Pose::Standing, false);
    }
    fn arc(&mut self, host: &mut dyn ServerHost, turn: &Turn, floor: f64) {
        (self.mode, self.ticks) = (Hunt::Arc, 50);
        turn.me.set_pose(host, Pose::Standing, false);
        let angle = chance(host, turn.level) * TAU;
        self.dive = [turn.home[0] + angle.cos() * 9.0, floor - 6.0, turn.home[2] + angle.sin() * 9.0];
    }
    fn tick(&mut self, host: &mut dyn ServerHost, turn: &Turn, players: &[PlayerRef]) {
        self.trail.push(turn.at);
        // Its home is the bottom of the pit; the arena's floor is eight blocks above.
        let floor = turn.home[1] + 8.0;
        self.ticks -= 1;
        let done = self.ticks <= 0;
        let prey = still_prey(host, turn, self.prey);
        match self.mode {
            Hunt::Lurk => {
                let t = f64::from(turn.age) * 0.035;
                let bob = 1.0 + (f64::from(turn.age) * 0.07).sin();
                turn.glide(host, add(turn.home, [t.cos() * 7.0, bob, t.sin() * 7.0]), 0.45, None);
                if done {
                    self.prey = nearest(host, turn.at, players);
                    (self.mode, self.ticks) = match self.prey {
                        None => (Hunt::Lurk, 40),
                        Some(_) if turn.enraged() && self.surges % 3 == 2 => (Hunt::Spit, 70),
                        Some(_) => (Hunt::Warn, 26),
                    };
                    if self.mode == Hunt::Warn {
                        turn.sound(host, "boss.worm.burrow", 4.0, 1.0);
                    }
                }
            }
            Hunt::Warn => {
                let Some((_, at)) = prey else { return self.lurk(host, turn) };
                turn.glide(host, [at[0], floor - 5.0, at[2]], 1.2, None);
                let mark = [at[0], floor + 0.2, at[2]];
                particles(host, turn.level, "reverse_portal", mark, 12, [1.2, 0.05, 1.2], 0.05);
                particles(host, turn.level, "smoke", mark, 4, [1.0, 0.05, 1.0], 0.02);
                if done {
                    (self.mode, self.ticks) = (Hunt::Surge, 30);
                    self.surges += 1;
                    turn.me.set_pose(host, OPEN, true);
                    turn.sound(host, "boss.worm.roar", 5.0, 1.0);
                    if turn.enraged() && self.surges % 2 == 0 {
                        for _ in 0..2 {
                            let [x, z] = [between(host, turn.level, -4, 4), between(host, turn.level, -4, 4)].map(f64::from);
                            spawn(host, turn.level, "void_creeper", add(turn.home, [x, 9.0, z]));
                        }
                    }
                }
            }
            Hunt::Surge => {
                let Some((player, at)) = prey.filter(|_| !done && turn.at[1] <= floor + 9.0) else { return self.arc(host, turn, floor) };
                turn.glide(host, [at[0], floor + 10.0, at[2]], if turn.enraged() { 1.6 } else { 1.3 }, None);
                turn.fx(host, "reverse_portal", 0.0, 8, [1.0, 0.8, 1.0], 0.03);
                if turn.touches(host, player, 0.6) {
                    turn.hit(host, player, 16.0);
                    player.entity().push(host, [0.0, 1.2, 0.0]);
                    if let Some(living) = living_of(host, player) {
                        give_effect(host, living, "slowness", 60, 1);
                    }
                    turn.sound(host, "boss.worm.bite", 4.0, 1.0);
                    self.arc(host, turn, floor);
                }
            }
            Hunt::Arc => {
                turn.glide(host, self.dive, 1.1, None);
                if done || len(sub(self.dive, turn.at)) < 2.0 {
                    self.lurk(host, turn);
                }
            }
            Hunt::Spit => {
                turn.glide(host, add(turn.home, [0.0, 9.5, 0.0]), 0.6, prey.map(|(_, at)| at));
                if self.ticks % 20 == 7 {
                    turn.me.set_pose(host, OPEN, true);
                } else if self.ticks % 20 == 0 {
                    turn.me.set_pose(host, Pose::Standing, false);
                }
                if let Some((_, at)) = prey
                    && self.ticks < 50
                    && self.ticks % 15 == 0
                {
                    let mouth = add(turn.at, [0.0, 1.2, 0.0]);
                    let aim = unit(sub(add(at, [0.0, 1.6, 0.0]), mouth));
                    dragon_fireball(host, turn.level, turn.me, add(mouth, scale(aim, 2.0)), aim);
                    turn.sound(host, "boss.worm.spit", 4.0, 1.0);
                }
                if done {
                    self.surges += 1;
                    self.lurk(host, turn);
                }
            }
        }
        if turn.age % 4 == 0 {
            self.crush(host, turn, players);
        }
    }
    /// Its body hurts and throws whoever it brushes.
    fn crush(&self, host: &mut dyn ServerHost, turn: &Turn, players: &[PlayerRef]) {
        let joints = self.trail.joints(turn.at, turn.me.rotation(host).map_or(0.0, |r| r[0]));
        for &player in players {
            let Some(at) = player.entity().position(host) else { continue };
            let chest = add(at, [0.0, 0.9, 0.0]);
            if let Some(&joint) = joints[..SEGMENTS].iter().find(|&&j| len(sub(chest, j)) < 1.48) {
                turn.hit(host, player, 6.0);
                shove(host, player, joint, 0.8, 0.4);
            }
        }
    }
}

// ------------------------------------------------------------ Shulker Queen

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hover {
    Still,
    Rise,
    Fall,
}
pub struct Queen {
    action: Hover,
    ticks: i32,
    pub open: bool,
    shell: i32,
    openings: i32,
    slam: i32,
    levitate: i32,
    guards: bool,
    target: V3,
    crystals: usize,
}
impl Default for Queen {
    fn default() -> Self {
        Self {
            action: Hover::Still,
            ticks: 0,
            open: false,
            shell: 120,
            openings: 0,
            slam: 200,
            levitate: 260,
            guards: false,
            target: [0.0; 3],
            crystals: 0,
        }
    }
}
const ARENA: f64 = 10.0;
impl Queen {
    fn set_open(&mut self, host: &mut dyn ServerHost, turn: &Turn, open: bool) {
        if self.open != open {
            self.open = open;
            turn.me.set_pose(host, if open { OPEN } else { Pose::Standing }, open);
            turn.sound(host, if open { "boss.queen.shell_open" } else { "boss.queen.shell_close" }, 3.0, 1.0);
        }
    }
    fn tick(&mut self, host: &mut dyn ServerHost, turn: &Turn, players: &[PlayerRef]) {
        let (level, enraged) = (turn.level, turn.enraged());
        if turn.age % 10 == 0 {
            // Her own four stand in the hall's corners; one a player puts elsewhere is not hers.
            let reach = [12.0, 8.0, 12.0];
            let near = level.entities_in(host, sub(turn.home, reach), add(turn.home, reach)).unwrap_or_default();
            self.crystals = near.iter().filter(|e| e.kind(host).is_some_and(|k| k.id(host) == "minecraft:end_crystal")).count();
        }
        let face = nearest(host, turn.at, players).and_then(|p| p.entity().position(host));
        match self.action {
            Hover::Still => {
                let t = f64::from(turn.age) * 0.02;
                let bob = 2.5 + (f64::from(turn.age) * 0.05).sin() * 0.5;
                turn.glide(host, add(turn.home, [t.sin() * 3.0, bob, t.cos() * 3.0]), 0.12, face);
            }
            Hover::Rise => {
                turn.glide(host, self.target, 0.25, face);
                self.ticks -= 1;
                if self.ticks <= 0 {
                    (self.action, self.ticks) = (Hover::Fall, 40);
                }
            }
            Hover::Fall => {
                turn.me.set_velocity(host, [0.0, -1.4, 0.0]);
                self.ticks -= 1;
                if turn.me.on_ground(host) == Some(true) || turn.at[1] <= turn.home[1] + 0.2 || self.ticks <= 0 {
                    self.land(host, turn, players);
                }
            }
        }
        if players.is_empty() {
            return;
        }
        if self.action == Hover::Still {
            self.shell -= 1;
            if self.shell <= 0 {
                let open = !self.open;
                self.set_open(host, turn, open);
                self.shell = if enraged {
                    90
                } else if open {
                    70
                } else {
                    130
                };
                if open {
                    self.openings += 1;
                    self.volley(host, turn, players, if enraged { 4 } else { 2 });
                    if self.openings % 2 == 0 {
                        shard_ring(host, turn, if enraged { 16 } else { 10 });
                    }
                }
            }
        }
        if !enraged {
            return;
        }
        if self.open
            && turn.age % 25 == 0
            && let Some(victim) = pick(host, level, players)
        {
            shulker_bullet(host, level, turn.me, victim.entity(), add(turn.at, [0.0, 1.8, 0.0]));
        }
        if !self.guards {
            self.guards = true;
            turn.sound(host, "boss.queen.roar", 5.0, 1.0);
            for _ in 0..2 {
                let angle = chance(host, level) * TAU;
                spawn(host, level, "minecraft:shulker", add(turn.home, [angle.cos() * 8.0, 0.0, angle.sin() * 8.0]));
            }
        }
        self.levitate -= 1;
        if self.levitate <= 0 {
            self.levitate = 300;
            for living in players.iter().filter_map(|&p| living_of(host, p)).collect::<Vec<_>>() {
                give_effect(host, living, "levitation", 50, 1);
            }
            turn.fx(host, "end_rod", 2.0, 80, [8.0, 1.0, 8.0], 0.05);
            turn.sound(host, "boss.queen.roar", 4.0, 1.2);
        }
        if self.action == Hover::Still {
            self.slam -= 1;
            if self.slam <= 0
                && let Some(at) = pick(host, level, players).and_then(|p| p.entity().position(host))
            {
                self.slam = 260;
                let mut offset = flat(sub(at, turn.home));
                if len(offset) > ARENA {
                    offset = scale(unit(offset), ARENA);
                }
                self.target = add(add(turn.home, offset), [0.0, 6.0, 0.0]);
                (self.action, self.ticks) = (Hover::Rise, 40);
                self.set_open(host, turn, false);
            }
        }
    }
    /// She hits the ground, and lies open and stunned for a while.
    fn land(&mut self, host: &mut dyn ServerHost, turn: &Turn, players: &[PlayerRef]) {
        self.action = Hover::Still;
        turn.me.set_velocity(host, [0.0; 3]);
        turn.sound(host, "boss.queen.slam", 5.0, 1.0);
        turn.fx(host, "explosion", 0.5, 6, [2.0, 0.2, 2.0], 0.0);
        turn.fx(host, "end_rod", 0.2, 120, [5.0, 0.1, 5.0], 0.15);
        for &player in players {
            let distance = player.entity().position(host).map_or(f64::MAX, |at| len(sub(at, turn.at)));
            if distance < 7.0 {
                turn.hit(host, player, (14.0 - distance) as f32);
                shove(host, player, turn.at, 1.6, 0.9);
            }
        }
        self.set_open(host, turn, true);
        self.shell = 80;
    }
    fn volley(&self, host: &mut dyn ServerHost, turn: &Turn, players: &[PlayerRef], each: i32) {
        for player in players {
            for i in 0..each {
                let side = f64::from(i) / f64::from(each) * TAU;
                shulker_bullet(host, turn.level, turn.me, player.entity(), add(turn.at, [side.cos() * 1.9, 1.8, side.sin() * 1.9]));
            }
        }
        turn.sound(host, "boss.queen.volley", 4.0, 1.0);
    }
}
fn shard_ring(host: &mut dyn ServerHost, turn: &Turn, count: i32) {
    let offset = chance(host, turn.level) * PI;
    for i in 0..count {
        let angle = offset + TAU * f64::from(i) / f64::from(count);
        crystal_shard(host, turn.level, turn.me, add(turn.at, [0.0, 1.2, 0.0]), [angle.cos(), 0.0, angle.sin()], 0.8, 0.0);
    }
}
/// Six shards dropped from `height` around a player.
fn shard_rain(host: &mut dyn ServerHost, turn: &Turn, player: PlayerRef, height: f64, spread: i32, speed: f64) {
    let Some(at) = player.entity().position(host) else { return };
    for _ in 0..6 {
        let [x, z] = [between(host, turn.level, -spread, spread), between(host, turn.level, -spread, spread)].map(f64::from);
        crystal_shard(host, turn.level, turn.me, add(at, [x, height, z]), [0.0, -1.0, 0.0], speed, 5.0);
    }
}

// ------------------------------------------------------------ Void Guardian

pub struct Guardian {
    phase: usize,
    invulnerable: i32,
    blink: i32,
    swap: i32,
    shades: i32,
    sky: i32,
    pull: i32,
    swing: i32,
    strike: Option<(LivingRef, i32)>,
    gesture: i32,
    awake: bool,
}
impl Default for Guardian {
    fn default() -> Self {
        Self {
            phase: 0,
            invulnerable: 0,
            blink: 140,
            swap: 260,
            shades: 160,
            sky: 120,
            pull: 80,
            swing: 0,
            strike: None,
            gesture: 0,
            awake: false,
        }
    }
}
fn guardian_phase(health: f32) -> usize {
    if health < 0.25 {
        2
    } else if health < 0.5 {
        1
    } else {
        0
    }
}
/// Counts down; true, and back to `again`, when it runs out.
fn due(timer: &mut i32, again: i32) -> bool {
    *timer -= 1;
    if *timer > 0 {
        return false;
    }
    *timer = again;
    true
}
impl Guardian {
    fn gesture(&mut self, host: &mut dyn ServerHost, turn: &Turn, pose: Pose, ticks: i32) {
        self.gesture = ticks;
        turn.me.set_pose(host, Pose::Standing, false);
        turn.me.set_pose(host, pose, true);
    }
    fn cast(&mut self, host: &mut dyn ServerHost, turn: &Turn) {
        self.gesture(host, turn, CASTING, 30);
        turn.sound(host, "boss.guardian.cast", 4.0, 1.0);
    }
    fn tick(&mut self, host: &mut dyn ServerHost, turn: &Turn, players: &[PlayerRef]) {
        let level = turn.level;
        if self.gesture > 0 {
            self.gesture -= 1;
            if self.gesture == 0 {
                turn.me.set_pose(host, Pose::Standing, false);
            }
        }
        if !self.awake {
            self.awake = true;
            // A guardian loaded half-way through its fight does not start its phases over.
            self.phase = guardian_phase(turn.health);
            turn.sound(host, "boss.guardian.roar", 6.0, 1.0);
        }
        if len(sub(turn.at, turn.home)) > 30.0 {
            turn.me.teleport_to(host, turn.home, None);
        }
        if players.is_empty() {
            return;
        }
        let phase = guardian_phase(turn.health);
        if phase > self.phase {
            self.phase = phase;
            self.outburst(host, turn, players);
        }
        if self.invulnerable > 0 {
            self.invulnerable -= 1;
            return;
        }
        let target = MobRef::new(turn.me).target(host);
        if let Some((victim, wait)) = self.strike {
            self.strike = (wait > 1).then_some((victim, wait - 1));
            if wait <= 1 && victim.entity().distance_to_sqr(host, turn.at).is_some_and(|d| d < 25.0) {
                self.slash(host, turn);
            }
        }
        self.swing = (self.swing - 1).max(0);
        if self.swing == 0
            && self.strike.is_none()
            && let Some(victim) = target
            && victim.entity().distance_to_sqr(host, turn.at).is_some_and(|d| d < 12.0)
        {
            self.swing = 20;
            self.gesture(host, turn, OPEN, 14);
            self.slash(host, turn);
        }
        if due(&mut self.blink, if self.phase == 2 { 90 } else { 140 })
            && let Some(victim) = target
        {
            self.blink_behind(host, turn, victim);
        }
        if due(&mut self.swap, 300)
            && let Some(victim) = pick(host, level, players)
        {
            let (angle, radius) = (chance(host, level) * TAU, 4.0 + chance(host, level) * 8.0);
            if let Some(from) = victim.entity().position(host) {
                particles(host, level, "reverse_portal", add(from, [0.0, 1.0, 0.0]), 40, [0.4, 0.8, 0.4], 0.1);
            }
            let to = add(turn.home, [angle.cos() * radius, 1.0, angle.sin() * radius]);
            // Never into a pillar.
            if open(host, level, block_of(to)) && open(host, level, block_of(add(to, [0.0, 1.0, 0.0]))) {
                victim.entity().teleport_to(host, to, None);
                if let Some(living) = living_of(host, victim) {
                    give_effect(host, living, "darkness", 60, 0);
                }
                hostile_sound(host, level, "boss.guardian.blink", to, 3.0, 0.8);
            }
        }
        if due(&mut self.shades, 460) {
            self.cast(host, turn);
            for i in 0..3 {
                let angle = TAU * f64::from(i) / 3.0 + chance(host, level);
                spawn(host, level, "void_shade", add(turn.at, [angle.cos() * 5.0, 0.0, angle.sin() * 5.0]));
            }
            turn.fx(host, "portal", 2.0, 120, [3.0, 2.0, 3.0], 0.5);
        }
        if self.phase >= 1 && due(&mut self.sky, 220) {
            self.cast(host, turn);
            for &player in players {
                if let Some(living) = living_of(host, player) {
                    give_effect(host, living, "levitation", 30, 2);
                }
                shard_rain(host, turn, player, 14.0, 3, 0.9);
            }
        }
        if self.phase >= 2 && due(&mut self.pull, 90) {
            self.cast(host, turn);
            for &player in players {
                let Some(at) = player.entity().position(host) else { continue };
                if len(flat(sub(turn.at, at))) > 2.0 {
                    shove(host, player, turn.at, -1.4, 0.3);
                }
            }
            turn.fx(host, "reverse_portal", 3.0, 150, [6.0, 3.0, 6.0], 0.2);
        }
    }
    fn outburst(&mut self, host: &mut dyn ServerHost, turn: &Turn, players: &[PlayerRef]) {
        self.invulnerable = 40;
        self.gesture(host, turn, CASTING, 30);
        turn.sound(host, "boss.guardian.phase", 6.0, 1.0);
        turn.fx(host, "explosion_emitter", 1.0, 1, [0.0; 3], 0.0);
        turn.fx(host, "end_rod", 2.0, 150, [4.0, 2.0, 4.0], 0.3);
        for &player in players {
            if player.entity().distance_to_sqr(host, turn.at).is_some_and(|d| d < 100.0) {
                shove(host, player, turn.at, 2.0, 0.8);
            }
        }
    }
    fn blink_behind(&mut self, host: &mut dyn ServerHost, turn: &Turn, victim: LivingRef) {
        let entity = victim.entity();
        let (Some(at), Some([yaw, _])) = (entity.position(host), entity.rotation(host)) else { return };
        let behind = sub(at, scale(look(yaw, 0.0), 2.5));
        let feet = block_of(behind);
        if (0..4).any(|h| !open(host, turn.level, [feet[0], feet[1] + h, feet[2]])) {
            return;
        }
        turn.fx(host, "reverse_portal", 2.0, 60, [0.6, 1.6, 0.6], 0.15);
        turn.sound(host, "boss.guardian.blink", 4.0, 1.0);
        turn.me.teleport_to(host, behind, Some([yaw, 0.0]));
        particles(host, turn.level, "portal", add(behind, [0.0, 2.0, 0.0]), 60, [0.6, 1.6, 0.6], 0.4);
        hostile_sound(host, turn.level, "boss.guardian.blink", behind, 4.0, 0.8);
        self.strike = Some((victim, 10));
        self.gesture(host, turn, OPEN, 14);
    }
    /// Cuts everyone in front of it.
    fn slash(&self, host: &mut dyn ServerHost, turn: &Turn) {
        turn.sound(host, "boss.guardian.slash", 4.0, 1.0);
        let Some([yaw, _]) = turn.me.rotation(host) else { return };
        let Some([min, max]) = turn.me.bounding_box(host) else { return };
        let forward = look(yaw, 0.0);
        particles(host, turn.level, "sweep_attack", add(turn.at, add(scale(forward, 2.0), [0.0, 2.0, 0.0])), 3, [1.0, 0.3, 1.0], 0.0);
        let reach = [3.5, 1.0, 3.5];
        for victim in turn.level.entities_in(host, sub(min, reach), add(max, reach)).unwrap_or_default() {
            let ally = victim.id() == turn.me.id() || victim.kind(host).is_some_and(|k| k.id(host) == "papillon_end:void_shade");
            if ally || host.living(victim).is_none() || victim.is_alive(host) != Some(true) {
                continue;
            }
            let Some(at) = victim.position(host) else { continue };
            let to = flat(sub(at, turn.at));
            if len(to) < 0.1 || dot(unit(to), forward) > 0.2 {
                strike(host, turn.me, victim, 16.0);
                let push = scale(unit(to), 0.7);
                victim.push(host, [push[0], 0.3, push[2]]);
            }
        }
    }
}

// ---------------------------------------------------------- Ancient dragons

#[derive(Clone, Copy, PartialEq, Debug)]
enum Course {
    Circle,
    Dive,
    Climb,
}
pub struct Flight {
    course: Course,
    ticks: i32,
    angle: f64,
    prey: Option<PlayerRef>,
    breath: i32,
    brood: i32,
}
impl Default for Flight {
    fn default() -> Self {
        Self { course: Course::Circle, ticks: 100, angle: 0.0, prey: None, breath: 80, brood: 200 }
    }
}
impl Flight {
    fn climb(&mut self) {
        (self.course, self.ticks, self.prey) = (Course::Climb, 40, None);
    }
    fn tick(&mut self, host: &mut dyn ServerHost, turn: &Turn, players: &[PlayerRef], dragon: Dragon) {
        let (level, enraged) = (turn.level, turn.enraged());
        let speed = if enraged { 1.3 } else { 1.0 };
        if turn.age % 22 == 0 {
            turn.sound(host, "boss.dragon.wing", 4.0, 0.8);
        }
        self.ticks -= 1;
        match self.course {
            Course::Circle => {
                self.angle += 0.035 * speed;
                let (sin, cos) = self.angle.sin_cos();
                let orbit = add(turn.home, [cos * 22.0, 14.0 + (self.angle * 2.0).sin() * 3.0, sin * 22.0]);
                turn.glide(host, orbit, 0.9 * speed, None);
                if players.is_empty() {
                    return;
                }
                if due(&mut self.breath, if enraged { 70 } else { 110 })
                    && let Some(at) = pick(host, level, players).and_then(|p| p.entity().position(host))
                {
                    breathe(host, turn, dragon, at, enraged);
                }
                if enraged && due(&mut self.brood, 400) {
                    call_brood(host, turn, dragon, players);
                }
                if self.ticks <= 0 {
                    self.prey = pick(host, level, players);
                    (self.course, self.ticks) = (Course::Dive, 80);
                    turn.sound(host, "boss.dragon.roar", 6.0, 1.0);
                }
            }
            Course::Dive => {
                let Some((prey, at)) = still_prey(host, turn, self.prey).filter(|_| self.ticks > 0) else { return self.climb() };
                turn.glide(host, add(at, [0.0, 1.0, 0.0]), 1.5 * speed, None);
                if turn.touches(host, prey, 0.5) {
                    turn.hit(host, prey, 16.0);
                    // Hard enough to feel, not to be thrown off the island: the void kills through any armour.
                    shove(host, prey, turn.at, 1.1, 0.45);
                    if dragon == Dragon::Obsidian {
                        for &near in players.iter().filter(|p| p.uuid() != prey.uuid()) {
                            if near.entity().distance_to_sqr(host, at).is_some_and(|d| d < 64.0) {
                                shove(host, near, at, 1.5, 0.6);
                            }
                        }
                        particles(host, level, "explosion_emitter", at, 1, [0.0; 3], 0.0);
                        turn.sound(host, "entity.generic.explode", 4.0, 0.6);
                    }
                    self.climb();
                }
            }
            Course::Climb => {
                let (sin, cos) = self.angle.sin_cos();
                turn.glide(host, add(turn.home, [cos * 22.0, 16.0, sin * 22.0]), 1.1 * speed, None);
                if self.ticks <= 0 {
                    (self.course, self.ticks) = (Course::Circle, if enraged { 100 } else { 160 });
                }
            }
        }
    }
}

/// `count` directions fanned out around `aim`, `gap` radians apart.
fn fan(aim: V3, count: i32, gap: f64) -> Vec<V3> {
    (0..count)
        .map(|i| {
            let (sin, cos) = ((f64::from(i) - f64::from(count - 1) / 2.0) * gap).sin_cos();
            [aim[0] * cos - aim[2] * sin, aim[1], aim[0] * sin + aim[2] * cos]
        })
        .collect()
}
fn breathe(host: &mut dyn ServerHost, turn: &Turn, dragon: Dragon, target: V3, enraged: bool) {
    let mouth = add(turn.at, [0.0, 1.0, 0.0]);
    let aim = unit(sub(add(target, [0.0, 1.0, 0.0]), mouth));
    match dragon {
        Dragon::Aurora => {
            for _ in 0..if enraged { 10 } else { 6 } {
                crystal_shard(host, turn.level, turn.me, add(mouth, scale(aim, 3.0)), aim, 1.6, 8.0);
            }
            turn.sound(host, "block.amethyst_block.resonate", 5.0, 0.6);
        }
        Dragon::Void | Dragon::Obsidian => {
            let count = if dragon == Dragon::Obsidian {
                1
            } else if enraged {
                5
            } else {
                3
            };
            for direction in fan(aim, count, 0.18) {
                dragon_fireball(host, turn.level, turn.me, add(mouth, scale(direction, 3.0)), direction);
            }
            turn.sound(host, "entity.ender_dragon.shoot", 5.0, if count == 1 { 0.4 } else { 0.6 });
        }
    }
}
fn call_brood(host: &mut dyn ServerHost, turn: &Turn, dragon: Dragon, players: &[PlayerRef]) {
    let brood = match dragon {
        Dragon::Aurora => {
            for &player in players {
                if let Some(living) = living_of(host, player) {
                    give_effect(host, living, "levitation", 40, 2);
                }
                shard_rain(host, turn, player, 16.0, 4, 1.0);
            }
            return turn.fx(host, "end_rod", 0.0, 120, [4.0, 2.0, 4.0], 0.1);
        }
        Dragon::Void => {
            for living in players.iter().filter_map(|&p| living_of(host, p)).collect::<Vec<_>>() {
                give_effect(host, living, "darkness", 120, 0);
            }
            "void_creeper"
        }
        Dragon::Obsidian => {
            give_effect(host, turn.living, "resistance", 200, 1);
            "obsidian_beetle"
        }
    };
    for _ in 0..3 {
        let [x, z] = [between(host, turn.level, -6, 6), between(host, turn.level, -6, 6)].map(f64::from);
        spawn(host, turn.level, brood, add(turn.home, [x, 1.0, z]));
    }
    turn.sound(host, "boss.dragon.roar", 5.0, 0.9);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_follows_the_path_the_head_took() {
        // The head goes 30 blocks along x, then turns and goes 6 along z.
        let mut trail = Trail::default();
        for i in 0..=60 {
            trail.push([f64::from(i) * 0.5, 0.0, 0.0]);
        }
        for i in 1..=12 {
            trail.push([30.0, 0.0, f64::from(i) * 0.5]);
        }
        let joints = trail.joints([30.0, 0.0, 6.0], 0.0);
        assert!(len(sub(joints[0], [30.0, 0.0, 6.0 - 1.125])) < 1e-9, "the neck is behind the head: {:?}", joints[0]);
        // 1.125 + 5 × 1.5 = 8.625 back along the path is 2.625 past the corner.
        assert!(len(sub(joints[5], [30.0 - 2.625, 0.0, 0.0])) < 1e-9, "{:?}", joints[5]);
    }

    #[test]
    fn a_new_worm_lies_straight_behind_its_head() {
        let joints = Trail::default().joints([0.0; 3], 0.0);
        // Yaw 0 looks along +z, so the body lies along -z, evenly spaced.
        assert!((joints[0][2] + 1.125).abs() < 1e-9 && (joints[11][2] + 1.125 + 16.5).abs() < 1e-9);
    }

    #[test]
    fn homes_survive_a_save_with_negative_coordinates() {
        assert_eq!(parse_home("papillon_end.home.-1200.40.7"), Some([-1200, 40, 7]));
        assert_eq!(parse_home("papillon_end.home.1.2"), None);
    }

    #[test]
    fn a_closed_queen_shrugs_blows_off_and_crystals_stop_them() {
        let shield = |crystals, open| {
            let queen = Queen { crystals, open, ..Queen::default() };
            Boss { kind: "shulker_queen", fight: Fight::Queen(queen), home: None, alone: 0, health: 1.0 }.shield()
        };
        assert_eq!((shield(2, true), shield(0, false), shield(0, true)), (0.0, 0.15, 1.0));
    }

    #[test]
    fn the_guardian_changes_at_half_and_a_quarter() {
        assert_eq!([1.0, 0.5, 0.49, 0.25, 0.1].map(guardian_phase), [0, 0, 1, 1, 2]);
    }

    #[test]
    fn a_boss_leaves_those_in_the_rooms_around_alone() {
        let sees = |kind: &str, away| Boss::of(kind).unwrap().in_arena(away);
        assert!(sees("void_worm", [9.0, 9.0, 0.0]) && !sees("void_worm", [17.0, 19.0, 0.0]), "pit, catacombs");
        assert!(sees("shulker_queen", [10.0, 0.0, 8.0]) && !sees("shulker_queen", [0.0, 16.0, 0.0]), "hall, maze above");
        assert!(sees("aurora_dragon", [20.0, -12.0, 0.0]) && !sees("aurora_dragon", [14.0, -20.0, 0.0]), "terrace, top floor");
        assert!(sees("void_dragon", [45.0, 2.0, 0.0]) && !sees("void_dragon", [46.0, -11.0, 0.0]), "stands, gallery");
    }

    #[test]
    fn a_fan_is_centred_on_its_aim() {
        let fan = fan([1.0, 0.0, 0.0], 3, 0.18);
        assert_eq!(fan[1], [1.0, 0.0, 0.0]);
        assert!((fan[0][2] + fan[2][2]).abs() < 1e-12 && fan[2][2] > 0.17);
    }
}
