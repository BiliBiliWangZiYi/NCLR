// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Snowballs: where one is aimed, how it is made and thrown, and what it hits.
use super::{
    fnr_dreams_fx::Vertex,
    fnr_dreams_mth::{DEG, Dice, smooth},
    fnr_dreams_particles::{Emitter, POWDER, SHATTER},
    fnr_dreams_style::{Kind, Throw},
    fnr_dreams_layout::Layout,
};
use glam::{Mat3, Mat4, Vec3};
use mod_dreamsmenu::audio::effects;
use std::collections::HashMap;

/// What a snowball can hit: the scene's blocks, each as the box round its shape.
pub struct Ground {
    cells: HashMap<[i32; 3], usize>,
    /// By palette index: the box, and whether it is snow that can be picked up.
    kinds: Vec<(Option<[Vec3; 2]>, bool)>,
}

impl Ground {
    /// `boxes` gives the box round a block state's shape, none for what has none.
    pub fn new(room: &Layout, boxes: impl Fn(&str) -> Option<[Vec3; 2]>) -> Self {
        let kinds = room.palette.iter().map(|state| {
            let name = state.split('[').next().unwrap_or(state);
            if name != "snow" {
                return (boxes(state), name == "snow_block");
            }
            let layers = state.split("layers=").nth(1).and_then(|l| l.trim_end_matches(']').split(',').next()?.parse().ok());
            (Some([Vec3::ZERO, Vec3::new(1.0, layers.unwrap_or(1.0) / 8.0, 1.0)]), true)
        });
        let blocks = room.blocks.as_chunks::<4>().0.iter();
        Self { kinds: kinds.collect(), cells: blocks.map(|&[x, y, z, state]| ([x, y, z], state as usize)).collect() }
    }

    fn at(&self, p: Vec3) -> Option<&(Option<[Vec3; 2]>, bool)> {
        self.kinds.get(*self.cells.get(&p.floor().as_ivec3().to_array())?)
    }

    pub fn solid(&self, p: Vec3) -> bool {
        let Some((Some([min, max]), _)) = self.at(p) else { return false };
        let inner = p - p.floor();
        inner.cmpge(*min).all() && inner.cmple(*max).all()
    }

    /// Snow lies there, seen from above.
    fn snow_top(&self, aim: &Aim) -> bool {
        aim.normal.y >= 0.7 && self.at(aim.point - Vec3::Y * 0.03).is_some_and(|k| k.1)
    }

    /// Which way the surface looks that was hit on the way along `travel`.
    fn normal(&self, inside: Vec3, travel: Vec3) -> Vec3 {
        let mut best = (f32::MIN, None);
        for axis in [Vec3::Y, Vec3::NEG_Y, Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let mut probe = 0.04;
            while probe < 0.6 && self.solid(inside + axis * probe) {
                probe += 0.04;
            }
            let score = -axis.dot(travel) - probe * 20.0;
            if probe < 0.6 && score > best.0 {
                best = (score, Some(axis));
            }
        }
        best.1.unwrap_or_else(|| (-travel).normalize_or(Vec3::Y))
    }
}

/// An animal as a snowball sees it.
#[derive(Clone, Copy)]
pub struct Ball {
    pub animal: usize,
    pub at: Vec3,
    pub radius: f32,
}

#[derive(Clone, Copy)]
pub struct Aim {
    pub point: Vec3,
    normal: Vec3,
    animal: Option<usize>,
}

impl Aim {
    fn target(&self) -> Vec3 {
        if self.animal.is_some() { self.point } else { self.point + self.normal * 0.06 }
    }

    /// An animal is aimed at where it is now.
    fn follow(self, animals: &[Ball], from: Vec3) -> Self {
        let there = animals.iter().find(|b| Some(b.animal) == self.animal);
        there.map_or(self, |b| Self { point: b.at, normal: (from - b.at).normalize_or(Vec3::Y), ..self })
    }

    /// What a ray meets first.
    pub fn cast(ground: &Ground, animals: &[Ball], origin: Vec3, way: Vec3) -> Option<Self> {
        let way = way.try_normalize()?;
        let mut nearest: Option<(f32, &Ball)> = None;
        for ball in animals {
            let to = ball.at - origin;
            let along = to.dot(way);
            let off = to.length_squared() - along * along;
            let reach = ball.radius * ball.radius;
            if along > 0.0 && off < reach {
                let hit = along - (reach - off).sqrt();
                if hit > 0.0 && nearest.is_none_or(|n| hit < n.0) {
                    nearest = Some((hit, ball));
                }
            }
        }
        let limit = nearest.map_or(60.0, |n| n.0.min(60.0));
        let (mut before, mut t) = (0.2, 0.2);
        while t <= limit {
            if ground.solid(origin + way * t) {
                let (mut lo, mut hi) = (before, t);
                for _ in 0..12 {
                    let mid = (lo + hi) * 0.5;
                    if ground.solid(origin + way * mid) { hi = mid } else { lo = mid }
                }
                let normal = ground.normal(origin + way * (lo + 0.02), way);
                return Some(Self { point: origin + way * lo, normal, animal: None });
            }
            before = t;
            t += 0.08;
        }
        let (t, ball) = nearest?;
        let point = origin + way * t;
        Some(Self { point, normal: (point - ball.at).normalize_or(Vec3::Y), animal: Some(ball.animal) })
    }
}

/// How far along its way a ball may fly, where 1 is the target.
const FARTHEST: f32 = 1.6;

#[derive(Clone, Copy)]
struct Path {
    from: Vec3,
    to: Vec3,
    apex: f32,
    seconds: f32,
}

impl Path {
    fn new(from: Vec3, to: Vec3, apex: f32, speed: f32) -> Self {
        let apex = apex.max(0.0);
        let flat = (to - from).with_y(0.0).length();
        let lift = (8.0 * apex / 30.0).sqrt();
        Self { from, to, apex, seconds: (flat / speed.max(2.0)).max(lift).max(0.35) }
    }
    fn at(&self, u: f32) -> Vec3 {
        self.from + (self.to - self.from) * u + Vec3::Y * (4.0 * self.apex * u * (1.0 - u))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Hits {
    Target,
    /// Something in the way.
    Block,
    Animal(usize),
    Nothing,
}

#[derive(Clone, Copy)]
struct Impact {
    hits: Hits,
    at: Vec3,
    normal: Vec3,
    u: f32,
}

#[derive(Clone, Copy)]
struct Flight {
    path: Path,
    impact: Impact,
    /// Nothing gets there.
    blocked: bool,
}

impl Flight {
    /// The flattest arc that reaches the target.
    fn solve(ground: &Ground, animals: &[Ball], from: Vec3, aim: &Aim, style: &Throw) -> Self {
        let target = aim.target();
        let natural = style.arc_base + style.arc_per_block * (target - from).with_y(0.0).length();
        let try_apex = |apex: f32| {
            let path = Path::new(from, target, apex, style.speed);
            Self { path, impact: trace(ground, animals, &path, aim.normal), blocked: false }
        };
        let first = try_apex(natural);
        if first.impact.hits != Hits::Block {
            return first;
        }
        let higher = (1..=12).map(|k| natural + k as f32 * 0.4).take_while(|&apex| apex <= 5.5);
        higher.map(try_apex).find(|f| f.impact.hits != Hits::Block).unwrap_or(Self { blocked: true, ..first })
    }
}

fn trace(ground: &Ground, animals: &[Ball], path: &Path, normal: Vec3) -> Impact {
    let length = (path.from.distance(path.to) + 2.7 * path.apex + 0.5) * FARTHEST;
    let steps = ((length / 0.07).ceil() as i32).max(8);
    let target_cell = (path.to - normal * 0.1).floor();
    let mut before = path.from;
    for i in 1..=steps {
        let u = FARTHEST * i as f32 / steps as f32;
        let p = path.at(u);
        for ball in animals {
            let off = p - ball.at;
            if off.length() <= ball.radius + 0.08 {
                return Impact { hits: Hits::Animal(ball.animal), at: p, normal: off.normalize_or(Vec3::Y), u };
            }
        }
        if p.distance_squared(path.from) > 0.09 && ground.solid(p) {
            let (mut lo, mut hi) = (before, p);
            for _ in 0..10 {
                let mid = (lo + hi) * 0.5;
                if ground.solid(mid) { hi = mid } else { lo = mid }
            }
            let reached = lo.distance_squared(path.to) <= 0.25 || hi.floor() == target_cell;
            let hits = if reached { Hits::Target } else { Hits::Block };
            return Impact { hits, at: lo, normal: ground.normal(hi, p - before), u };
        }
        if p.y < -6.0 {
            return Impact { hits: Hits::Nothing, at: p, normal: Vec3::Y, u };
        }
        before = p;
    }
    Impact { hits: Hits::Nothing, at: before, normal: Vec3::Y, u: FARTHEST }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Phase {
    Roll,
    Windup,
    /// Until the player says where to.
    Hold,
    Throw,
    Follow,
    Done,
}

const PHASES: [Phase; 6] = [Phase::Roll, Phase::Windup, Phase::Hold, Phase::Throw, Phase::Follow, Phase::Done];

/// The making and throwing of one snowball, as the body does it.
pub struct Plan {
    pub style: &'static Throw,
    aimed: bool,
    committed: bool,
    phase: Phase,
    t: f32,
    age: f32,
    released: bool,
    taken: bool,
    cancelled: Option<f32>,
}

impl Plan {
    /// `aimed`: waits to be told where to throw.
    pub fn new(style: &'static Throw, aimed: bool) -> Self {
        let mut plan = Self {
            style,
            aimed,
            committed: !aimed,
            phase: Phase::Roll,
            t: 0.0,
            age: 0.0,
            released: false,
            taken: false,
            cancelled: None,
        };
        plan.skip();
        plan
    }
    pub fn commit(&mut self) {
        self.committed = true;
        self.skip();
    }
    pub fn aiming(&self) -> bool {
        self.aimed && !self.committed && self.cancelled.is_none() && self.phase != Phase::Done
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn cancel(&mut self) {
        if self.phase != Phase::Done {
            self.cancelled.get_or_insert(0.0);
        }
    }
    pub fn is_done(&self) -> bool {
        self.phase == Phase::Done
    }
    pub fn cancelled(&self) -> bool {
        self.cancelled.is_some()
    }
    pub fn released(&self) -> bool {
        self.released
    }
    pub fn advance(&mut self, dt: f32) {
        self.age += dt;
        if let Some(t) = &mut self.cancelled {
            *t += dt;
            if *t >= 0.35 {
                self.phase = Phase::Done;
            }
        } else {
            self.t += dt;
            self.skip();
        }
    }
    fn seconds(&self) -> f32 {
        match self.phase {
            Phase::Roll => self.style.roll,
            Phase::Windup => self.style.windup,
            Phase::Hold if self.committed => 0.0,
            Phase::Hold => 8.0,
            Phase::Throw => self.style.release,
            Phase::Follow => self.style.follow,
            Phase::Done => f32::MAX,
        }
    }
    /// Goes on to the phase the time is in.
    fn skip(&mut self) {
        while self.phase != Phase::Done && self.t >= self.seconds() {
            self.t = if self.phase == Phase::Hold { 0.0 } else { self.t - self.seconds() };
            self.committed |= self.phase == Phase::Hold;
            self.released |= self.phase == Phase::Throw;
            self.phase = PHASES[self.phase as usize + 1];
        }
    }
    /// True once, when the ball leaves the hand.
    pub fn take_release(&mut self) -> bool {
        let now = self.released && !self.taken && self.cancelled.is_none();
        self.taken |= now;
        now
    }
    pub fn progress(&self) -> f32 {
        let seconds = self.seconds();
        if self.phase == Phase::Done || seconds <= 0.0 { 1.0 } else { (self.t / seconds).min(1.0) }
    }
    /// How much the arms are the throw's.
    pub fn weight(&self) -> f32 {
        if self.style.kind == Kind::Still {
            return 0.0;
        }
        let out = match (self.cancelled, self.phase) {
            (Some(t), _) => 1.0 - smooth(t / 0.35),
            (None, Phase::Follow) => 1.0 - smooth((self.progress() - 0.45) / 0.55),
            (None, Phase::Done) => 0.0,
            _ => 1.0,
        };
        smooth(self.age / 0.3) * out
    }
    pub fn crouch(&self) -> f32 {
        match self.phase {
            _ if self.style.kind == Kind::Still => 0.0,
            Phase::Roll => smooth(self.progress() / 0.4),
            Phase::Windup => 1.0 - smooth(self.progress() / 0.8),
            _ => 0.0,
        }
    }
    /// The ball in the hand.
    pub fn ball(&self) -> f32 {
        if self.released || self.cancelled() || self.phase >= Phase::Follow {
            0.0
        } else if self.phase == Phase::Roll {
            smooth((self.progress() - 0.1) / 0.8)
        } else {
            1.0
        }
    }

    /// Both arms' x, y, z and elbow, right first.
    pub fn arms(&self, time: f32) -> [[f32; 4]; 2] {
        let wobble = super::fnr_dreams_mth::sin(time * 9.0) * 0.1;
        let rolling = [[-0.95 + wobble, -0.5, 0.0, -55.0], [-0.95 - wobble, 0.5, 0.0, -55.0]];
        let mix = |a: [f32; 4], b: [f32; 4], t: f32| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
        let [cocked, release, follow, left] = match self.style.kind {
            Kind::Underarm => [[0.8, -0.1, 0.1, -10.0], [-1.1, 0.0, 0.0, -5.0], [-1.6, 0.0, 0.0, -20.0], [-0.3, 0.0, -0.25, -20.0]],
            Kind::Wild => {
                [[0.9, 0.0, 0.45, -10.0], [-7.733186, 0.0, 0.3, -8.0], [-7.2831855, 0.2, 0.0, -30.0], [0.6, 0.0, -0.6, -15.0]]
            }
            _ => [[-2.3, -0.2, 0.35, -110.0], [-1.45, 0.0, 0.1, -8.0], [-0.5, 0.3, -0.1, -30.0], [-0.9, 0.0, -0.9, -20.0]],
        };
        let p = self.progress();
        let right = match self.phase {
            Phase::Roll => return rolling,
            Phase::Windup => mix(rolling[0], cocked, smooth(p)),
            Phase::Throw => mix(cocked, release, 1.0 - (1.0 - p) * (1.0 - p)),
            Phase::Follow => mix(release, follow, p),
            // As in the original, the arm is already forward while it waits.
            Phase::Hold => release,
            Phase::Done => follow,
        };
        [right, mix(rolling[1], left, if self.phase == Phase::Windup { smooth(p) } else { 1.0 })]
    }
}

/// How a throw is let go: by a drag, or by a second click.
#[derive(Default)]
pub enum Hand {
    #[default]
    Off,
    /// The button is still down from picking up the snow, for so long.
    Pressed(f32),
    Clicked,
}

impl Hand {
    pub fn pressed(&self) -> bool {
        matches!(self, Self::Pressed(_))
    }
    /// True when the drag ends.
    pub fn update(&mut self, dt: f32, down: bool) -> bool {
        let Self::Pressed(held) = self else { return false };
        *held += dt;
        if down {
            return false;
        }
        let dragged = *held >= 0.35;
        *self = if dragged { Self::Off } else { Self::Clicked };
        dragged
    }
    /// True when this click throws.
    pub fn click(&mut self) -> bool {
        let throws = matches!(self, Self::Clicked);
        if throws {
            *self = Self::Off;
        }
        throws
    }
}

enum Flying {
    No,
    /// In the air for so long, and where it is.
    Air(Flight, f32, Vec3),
    /// What is left of it on the ground, for so long.
    Pile(Vec3, f32),
}

const PILE_TIME: f32 = 1.6;

/// What the animals learn of a throw.
pub enum News {
    Hit(usize),
    /// It passes close by.
    Near(usize),
}

/// The snowball that flies, and the one being aimed.
pub struct Session {
    ball: Flying,
    way: Vec3,
    aim: Option<Aim>,
    aiming: bool,
    preview: Option<Flight>,
    dice: Dice,
    pub puffs: Vec<Emitter>,
    pub news: Vec<News>,
}

impl Session {
    pub fn new() -> Self {
        Self {
            ball: Flying::No,
            way: Vec3::Z,
            aim: None,
            aiming: false,
            preview: None,
            dice: Dice::new(),
            puffs: Vec::new(),
            news: Vec::new(),
        }
    }

    pub fn flies(&self) -> bool {
        matches!(self.ball, Flying::Air(..))
    }

    /// Snow can be picked up there: close to the player, though not under their feet.
    pub fn can_start(ground: &Ground, aim: &Aim, feet: Vec3) -> bool {
        let away = (aim.point - feet).with_y(0.0).length();
        aim.animal.is_none() && ground.snow_top(aim) && (0.8..=11.0).contains(&away)
    }

    pub fn start(&mut self, aim: Aim) {
        self.preview = None;
        self.aim = Some(aim);
    }

    /// Off everything, the last aim stays.
    pub fn set_aim(&mut self, aim: Option<Aim>) {
        self.aim = aim.or(self.aim);
    }

    pub fn aim(&self) -> Option<Aim> {
        self.aim
    }

    pub fn set_aiming(&mut self, on: bool) {
        self.aiming = on;
        if !on {
            self.preview = None;
        }
    }

    pub fn update_preview(&mut self, ground: &Ground, animals: &[Ball], hand: Vec3, style: &Throw) {
        let Some(aim) = self.aim.filter(|_| self.aiming) else { return self.preview = None };
        let close = |a: Vec3, b: Vec3| a.distance_squared(b) < 4.0e-4;
        if self.preview.is_none_or(|p| !close(p.path.from, hand) || !close(p.path.to, aim.target())) {
            self.preview = Some(Flight::solve(ground, animals, hand, &aim.follow(animals, hand), style));
        }
    }

    pub fn launch(&mut self, ground: &Ground, animals: &[Ball], hand: Vec3, style: &Throw) {
        self.set_aiming(false);
        let Some(mut aim) = self.aim else { return };
        if aim.animal.is_some() {
            aim = aim.follow(animals, hand);
        } else if style.spread > 0.0 {
            let (angle, off) = (self.dice.float() * std::f32::consts::TAU, self.dice.float() * style.spread);
            let above = aim.point + Vec3::new(angle.cos() * off, 3.0, angle.sin() * off);
            aim = Aim::cast(ground, &[], above, Vec3::NEG_Y).unwrap_or(aim);
        }
        let flight = Flight::solve(ground, animals, hand, &aim, style);
        self.ball = Flying::Air(flight, 0.0, hand);
        effects::play("snowball.throw", "", hand.into());
        let end = flight.impact.u.min(FARTHEST);
        for ball in animals {
            if (0..=40).any(|i| flight.path.at(end * i as f32 / 40.0).distance(ball.at) < ball.radius + 0.8) {
                self.news.push(News::Near(ball.animal));
            }
        }
    }

    pub fn update(&mut self, dt: f32) {
        match &mut self.ball {
            Flying::No => {}
            Flying::Air(flight, t, at) => {
                *t += dt;
                if *t >= flight.path.seconds * flight.impact.u {
                    let impact = flight.impact;
                    self.burst(impact);
                } else {
                    let next = flight.path.at(*t / flight.path.seconds);
                    self.way = (next - *at).normalize_or(self.way);
                    *at = next;
                }
            }
            Flying::Pile(_, t) => {
                *t += dt;
                if *t >= PILE_TIME {
                    self.ball = Flying::No;
                }
            }
        }
    }

    fn burst(&mut self, Impact { hits, at, normal, .. }: Impact) {
        self.puffs.extend([&SHATTER, &POWDER].map(|effect| Emitter::new(effect, at).toward(normal)));
        self.ball = Flying::No;
        if let Hits::Animal(animal) = hits {
            let name = ["wolf", "fox"][animal.min(1)];
            effects::play("snowball.hit", name, at.into());
            effects::play("animal.yelp", name, at.into());
            self.news.push(News::Hit(animal));
        } else {
            effects::play("snowball.shatter", "", at.into());
            if hits != Hits::Nothing && normal.y > 0.7 {
                self.ball = Flying::Pile(at, 0.0);
            }
        }
    }

    pub fn clear(&mut self) {
        (self.ball, self.aim, self.aiming, self.preview) = (Flying::No, None, false, None);
    }

    pub fn draw(&self, time: f32, out: &mut Vec<Vertex>) {
        match &self.ball {
            Flying::No => {}
            Flying::Air(_, t, at) => cube(*at, 1.0, t * 420.0, out),
            Flying::Pile(at, t) => {
                let scale = ((PILE_TIME - t) / 0.5).clamp(0.0, 1.0);
                for [x, z, size, turn] in [[0.0, 0.0, 0.55, 12.0], [0.07, 0.03, 0.4, 40.0], [-0.05, 0.06, 0.35, 70.0], [0.0, -0.07, 0.3, 20.0]] {
                    let size = size * scale;
                    cube(*at + Vec3::new(x, SIZE * size / 2.0, z), size, turn, out);
                }
            }
        }
        let Some(flight) = self.preview.filter(|_| self.aiming) else { return };
        let end = flight.impact.u.min(FARTHEST);
        let (mut dots, mut before, mut carried) = (Vec::new(), flight.path.from, 0.0);
        for i in 1..=80 {
            let p = flight.path.at(end * i as f32 / 80.0);
            carried += p.distance(before);
            if carried >= 0.4 {
                carried = 0.0;
                dots.push(p);
            }
            before = p;
        }
        for (i, dot) in dots.iter().enumerate() {
            cube(*dot, 0.16 + 0.1 * i as f32 / dots.len() as f32, 0.0, out);
        }
        let pulse = if flight.blocked { 0.3 } else { 0.4 + 0.08 * super::fnr_dreams_mth::sin(time * 6.0) };
        cube(flight.impact.at + flight.impact.normal * 0.05, pulse, time * 60.0, out);
    }
}

const SIZE: f32 = 0.2;

/// A snowball: a cube with the snow's texture on every side.
pub fn cube(at: Vec3, scale: f32, degrees: f32, out: &mut Vec<Vertex>) {
    if scale <= 0.01 {
        return;
    }
    let place = Mat4::from_translation(at) * Mat4::from_rotation_y(degrees * DEG) * Mat4::from_rotation_x(degrees * 0.6 * DEG);
    let turn = Mat3::from_mat4(place);
    let h = SIZE * scale / 2.0;
    const FACES: [([[f32; 3]; 4], Vec3); 6] = [
        ([[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, -1.0, 1.0], [-1.0, -1.0, 1.0]], Vec3::NEG_Y),
        ([[-1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0]], Vec3::Y),
        ([[1.0, -1.0, -1.0], [-1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [1.0, 1.0, -1.0]], Vec3::NEG_Z),
        ([[-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0]], Vec3::Z),
        ([[-1.0, -1.0, -1.0], [-1.0, -1.0, 1.0], [-1.0, 1.0, 1.0], [-1.0, 1.0, -1.0]], Vec3::NEG_X),
        ([[1.0, -1.0, 1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [1.0, 1.0, 1.0]], Vec3::X),
    ];
    for (corners, normal) in FACES {
        let [x, y, z] = (turn * normal).to_array().map(|n| (n * 127.0).round() as i8);
        for (corner, uv) in corners.into_iter().zip([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]) {
            let pos = place.transform_point3(Vec3::from(corner) * h).to_array();
            out.push(Vertex { pos, color: [255; 4], uv, light: [240; 2], normal: [x, y, z, 0] });
        }
    }
}
