//! What keeps one alive, and what stands around for all: Odin's InvincibilityTimer and Devonian's
//! Deployables.
use crate::compat::ClientCompat as _;

use crate::cfg::{Cat, Feature, argb, checks, choice, color, feature, is, on, pick, ticked, toggle};
use crate::hud::{Element, element};
use crate::item;
use crate::mark::Marks;
use crate::pen::{Pen, WHITE};
use crate::rooms::Point;
use crate::text::{cut, plain};
use crate::wire::{self, Body};
use crate::world::{Ground, What, World, far};
use mod_api::{ClientHost, DrawContext, EquipmentSlot, ItemStack, ParticleKey, ParticleOptions};
use std::f64::consts::TAU;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

pub const FEATURES: &[Feature] = &[
    feature(
        Cat::Dungeon,
        "invincible",
        "Invincibility Timer",
        ["How long your masks and your Phoenix keep you alive, and when they are ready again.", "Combien de temps vos masques et votre Phénix vous protègent, et quand ils sont de nouveau prêts."],
        &[
            toggle("invincible.alert", "Invincibility Alert", true).tip("A title and a sound when one saves you.", "Un titre et un son quand l'un d'eux vous sauve."),
            toggle("invincible.tell", "Announce Invincibility", false).tip("Tells the party.", "Le dit à l'équipe."),
            toggle("invincible.dungeons", "Only In Dungeons", true),
            checks("invincible.items", "Displayed Items", &[("Spirit Mask", true), ("Bonzo Mask", true), ("Phoenix Pet", true)]),
            toggle("invincible.boss", "Show In Boss", false).tip("Only shows it during the boss.", "Ne l'affiche que pendant le boss."),
            pick("invincible.when", "Show", 0, &["Always", "Any", "When Active", "On Cooldown"]),
            color("invincible.worn", "Equipped Mask", 0xFFAA_00AA, false),
            toggle("invincible.slot", "Show on Item", true).tip("Shows the cooldown on the masks themselves.", "Montre le temps de recharge sur les masques eux-mêmes."),
            toggle("invincible.bar", "Display As Durability", false).on("invincible.slot"),
            color("invincible.cover", "Cooldown Color", 0xFF26_2626, true).on("invincible.slot"),
        ],
    ),
    feature(
        Cat::Misc,
        "deployables",
        "Deployables",
        ["The power orb, flare or umberella you stand near, and how long it lasts.", "L'orbe, la fusée ou l'umberella près de vous, et sa durée restante."],
        &[
            toggle("deployables.hud", "Deployable HUD", true),
            toggle("deployables.shade", "Color Deployable Timer", false),
            pick("deployables.puffs", "Deployable Particles", 1, &["Default", "Custom", "None"]),
        ],
    ),
];

const NAMES: [&str; 3] = ["Spirit", "Bonzo", "Phoenix"];
const SKINS: [&str; 3] = [
    "9bbe721d7ad8ab965f08cbec0b834f779b5197f79da4aea3d13d253ece9dec2",
    "12716ecbf5b8da00b05f316ec6af61e8bd02805b21eb8e440151468dc656549c",
    "66b1b59bc890c9c97527787dde20600c8b86f6b9912d51a6bfcdb0e4c2aa3c97",
];
/// How long each protects, in ticks, and when it is ready again, in seconds.
const TIMES: [(u64, u64); 3] = [(60, 30), (60, 180), (80, 60)];
const MASKS: [[&str; 2]; 2] = [["SPIRIT_MASK", "STARRED_SPIRIT_MASK"], ["BONZO_MASK", "STARRED_BONZO_MASK"]];
fn saved(said: &str) -> Option<usize> {
    match said {
        "Second Wind Activated! Your Spirit Mask saved your life!" => Some(0),
        "Your Phoenix Pet saved you from certain death!" => Some(2),
        _ => {
            let mask = said.strip_prefix("Your ")?.strip_suffix("Bonzo's Mask saved your life!")?;
            // A sign and a space when it is starred.
            (mask.is_empty() || mask.ends_with(' ') && mask.chars().count() == 2).then_some(1)
        }
    }
}
/// How much of the cooldown of each mask is left, in thousandths, for the items drawn.
static LEFT: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

#[derive(Default)]
pub struct Gear {
    /// When the protection of each ends, when it is ready, and how long that takes.
    ends: [u64; 3],
    ready: [u64; 3],
    whole: [u64; 3],
    orbs: Vec<Orb>,
    /// The armour stands whose heads were looked at.
    seen: std::collections::HashSet<u32>,
    active: Option<usize>,
    motes: Vec<Mote>,
}
impl Gear {
    /// What is left of a protection and of a cooldown.
    fn left(&self, n: usize, now: u64) -> [u64; 2] {
        [self.ends[n].saturating_sub(now), self.ready[n].saturating_sub(now)]
    }
}
/// The ticks the server counts in a dungeon, ours elsewhere.
fn clock(w: &World) -> u64 {
    if w.dungeon { w.beat } else { w.ticks }
}
pub fn hear(w: &mut World, host: &dyn ClientHost, what: &What) {
    match what {
        What::Said(_, said) if on("invincible") && (w.dungeon || !is("invincible.dungeons")) => {
            let Some(n) = saved(said) else { return };
            let now = clock(w);
            let worn = (n == 1).then(|| host.local_equipment(EquipmentSlot::Head)).flatten();
            let own = worn.and_then(|stack| item::lines(host, &stack).iter().rev().find_map(|l| plain(l).strip_prefix("Cooldown: ")?.strip_suffix('s')?.parse().ok()));
            let whole = own.unwrap_or(TIMES[n].1) * 20;
            let gear = &mut w.all.gear;
            (gear.ends[n], gear.ready[n], gear.whole[n]) = (now + TIMES[n].0, now + whole, whole);
            let used = gear.ready.iter().filter(|r| **r > now).count();
            if is("invincible.tell") {
                w.out.party(&format!("{} Procced! ({used}/3)", NAMES[n]));
            }
            if is("invincible.alert") {
                w.out.title(NAMES[n], "", 1.0);
                w.out.sound("minecraft:block.note_block.pling", 1.0, 1.0);
            }
        }
        What::Tick => {
            let now = clock(w);
            for (n, left) in LEFT.iter().enumerate() {
                let gear = &w.all.gear;
                left.store((gear.ready[n].saturating_sub(now) * 1000).checked_div(gear.whole[n]).unwrap_or(0) as u32, Relaxed);
            }
            if !w.all.gear.orbs.is_empty() || !w.all.gear.motes.is_empty() {
                follow(w, host);
            }
        }
        What::Beat => pass(&mut w.all.gear),
        What::Left => {
            w.all.gear = Gear::default();
            LEFT.iter().for_each(|l| l.store(0, Relaxed));
            *SPOTS.lock().unwrap_or_else(PoisonError::into_inner) = Vec::new();
        }
        _ => {}
    }
}
/// Over an item, in a menu or the hotbar.
pub fn over_item(stack: &ItemStack, [x, y]: [f32; 2], draw: &mut dyn DrawContext) {
    if LEFT.iter().all(|l| l.load(Relaxed) == 0) || !on("invincible") || !is("invincible.slot") {
        return;
    }
    let id = item::id(stack);
    let Some(n) = MASKS.iter().position(|m| m.contains(&id.as_str())) else { return };
    let left = LEFT[n].load(Relaxed) as f32 / 1000.0;
    if left <= 0.0 {
        return;
    }
    let tint = argb("invincible.cover");
    if is("invincible.bar") {
        draw.fill([x + 2.0, y + 13.0, 12.0, 2.0], 0xFF00_0000);
        draw.fill([x + 2.0, y + 13.0, (12.0 * left).ceil(), 1.0], tint);
    } else {
        let from = ((1.0 - left) * 16.0).floor();
        draw.fill([x, y + from, 16.0, 16.0 - from], tint);
    }
}

pub const HUDS: &[Element] = &[
    element("invincible", "Invincibility Timer", [10.0, 260.0], || on("invincible"), masks),
    element("deployables", "Deployables", [600.0, 400.0], || on("deployables") && is("deployables.hud"), near).sized(1.2),
];
fn skull(host: &dyn ClientHost, n: usize) -> Option<&'static ItemStack> {
    static ALL: [OnceLock<Option<ItemStack>>; 3] = [const { OnceLock::new() }; 3];
    ALL[n].get_or_init(|| item::head(host, SKINS[n])).as_ref()
}
fn masks(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    if !sample && (is("invincible.dungeons") && !w.dungeon || is("invincible.boss") && !w.boss) {
        return None;
    }
    let (gear, now) = (&w.all.gear, clock(w));
    let (mut y, mut wide) = (0.0, 0.0_f32);
    for n in 0..3 {
        let [active, cooling] = gear.left(n, now);
        let shown = match choice("invincible.when") {
            0 => true,
            1 => active > 0 || cooling > 0,
            2 => active > 0,
            _ => cooling > 0,
        };
        if !sample && !(shown && ticked("invincible.items", n)) {
            continue;
        }
        if let Some(stack) = skull(pen.host, n) {
            pen.item(stack, [0.0, y - 1.0], 16.0);
        }
        if MASKS.get(n).is_some_and(|m| m.contains(&w.worn[0].as_str())) {
            pen.rect([14.0, y + 3.0, 1.0, 9.0], argb("invincible.worn"));
        }
        let seconds = |ticks: u64| format!("{}s", cut(ticks as f64 / 20.0, 2));
        let (text, tint) = if active > 0 { (seconds(active), 0xFFFF_AA00) } else if cooling > 0 { (seconds(cooling), 0xFFFF_5555) } else { ("✔".into(), 0xFF55_FF55) };
        pen.text(&text, [16.0, y + 3.0], tint);
        wide = wide.max(16.0 + pen.width(&text));
        y += 14.0;
    }
    (y > 0.0).then_some([wide, y])
}

/// A thing one puts down: its id or the owner of its head, how long it lasts and how far it
/// reaches; the first are the better ones.
struct Kind {
    id: &'static str,
    owner: u128,
    seconds: u64,
    range: f64,
}
const fn orb(id: &'static str, seconds: u64, range: f64) -> Kind {
    Kind { id, owner: 0, seconds, range }
}
const fn flare(owner: u128) -> Kind {
    Kind { id: "", owner, seconds: 180, range: 40.0 }
}
const PLASMA: usize = 0;
const SOS: usize = 1;
const OVER: usize = 2;
const ALERT: usize = 3;
const MANA: usize = 4;
const WARNING: usize = 5;
const RADIANT: usize = 6;
const KINDS: [Kind; 8] = [
    orb("PLASMAFLUX_POWER_ORB", 60, 20.0),
    flare(0x680f7ffe_6925_396e_9d6c_7b3fe6c57e11),
    orb("OVERFLUX_POWER_ORB", 60, 18.0),
    flare(0xee51537a_c348_3492_be77_d835d8d98cdd),
    orb("MANA_FLUX_POWER_ORB", 30, 18.0),
    flare(0x20878304_7e4f_3dd1_b1f9_72d50bbb9fce),
    orb("RADIANT_POWER_ORB", 30, 18.0),
    orb("UMBERELLA", 300, 30.0),
];
#[derive(Debug)]
struct Orb {
    entity: u32,
    kind: usize,
    /// In ticks.
    left: u64,
    at: Option<Point>,
    /// How high it stood when it came: orbs bob.
    y: f64,
    head: Option<ItemStack>,
    /// How many ticks it may still take to appear, and where its particles were.
    tries: u8,
    old: Vec<Option<Point>>,
}
/// A particle of ours.
#[derive(Debug)]
struct Mote {
    at: Point,
    step: Point,
    age: u16,
    most: u16,
    rgb: u32,
}
/// Where orbs and flares are, for the particles the game is about to make.
static SPOTS: Mutex<Vec<(Point, bool)>> = Mutex::new(Vec::new());
/// Dust, happy villager and flame.
pub static PUFFS: OnceLock<[ParticleKey; 3]> = OnceLock::new();
const DUST: [u32; 6] = [0x6C_C7EB, 0xBC_2525, 0x3B_0E37, 0x6A_3294, 0x0D_0606, 0x6C_C7EB];

/// Whether a particle of the game's gives way.
pub fn puffs(options: &ParticleOptions, at: Point) -> bool {
    let Some(Some(n)) = PUFFS.get().map(|p| p.iter().position(|k| *k == options.ty)) else { return false };
    let spots = SPOTS.lock().unwrap_or_else(PoisonError::into_inner);
    if spots.is_empty() {
        return false;
    }
    let near = |most: f64, flares: bool| spots.iter().any(|(spot, flare)| *flare == flares && far(*spot, at) < most);
    match n {
        0 => {
            let [r, g, b, _] = options.color.map(|c| (c * 255.0).round() as u32);
            DUST.contains(&(r << 16 | g << 8 | b)) && (near(24.0, false) || near(24.0, true))
        }
        1 => near(3.0, false) || near(3.0, true),
        _ => near(6.0, true),
    }
}
pub fn read(w: &mut World, _: &dyn ClientHost, name: &str, body: &[u8]) {
    if name != "set_equipment" || body.len() < 24 || !on("deployables") {
        return;
    }
    let Some(id) = Body(body).id() else { return };
    let kind = KINDS.iter().position(|k| if k.id.is_empty() { body.windows(16).any(|part| part == k.owner.to_be_bytes()) } else { wire::holds(body, k.id) });
    if let Some(kind) = kind && w.all.gear.seen.insert(id) {
        let head = wire::skin(body);
        SKIN.lock().unwrap_or_else(PoisonError::into_inner).extend(head.map(|h| (id, h)));
        w.all.gear.orbs.push(Orb { entity: id, kind, left: KINDS[kind].seconds * 20, at: None, y: 0.0, head: None, tries: 20, old: Vec::new() });
    }
}
/// The skins of the heads that were read, until there is a game to make them with.
static SKIN: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

/// A tick of the server for what lasts.
fn pass(gear: &mut Gear) {
    gear.orbs.iter_mut().for_each(|o| o.left = o.left.saturating_sub(1));
    gear.orbs.retain(|o| o.left > 0);
}
fn follow(w: &mut World, host: &dyn ClientHost) {
    if !w.dungeon {
        pass(&mut w.all.gear);
    }
    let mut gear = std::mem::take(&mut w.all.gear);
    if Ground::of(host).is_some() && !gear.orbs.is_empty() {
        gear.orbs.retain_mut(|orb| {
            match host.entity(orb.entity).and_then(|e| e.position(host)) {
                Some(at) => {
                    if orb.at.is_none() {
                        orb.y = at[1] + if KINDS[orb.kind].id.is_empty() { 0.0 } else { 1.0 };
                        let mut skins = SKIN.lock().unwrap_or_else(PoisonError::into_inner);
                        if let Some(n) = skins.iter().position(|s| s.0 == orb.entity) {
                            orb.head = item::head(host, &skins.swap_remove(n).1);
                        }
                    }
                    orb.at = Some(at);
                    true
                }
                None if orb.at.is_none() && orb.tries > 0 => {
                    orb.tries -= 1;
                    true
                }
                None => false,
            }
        });
    }
    gear.orbs.sort_by_key(|o| (o.kind, u64::MAX - o.left));
    gear.active = gear.orbs.iter().position(|o| o.at.is_some_and(|at| far(at, w.feet) < KINDS[o.kind].range));
    let custom = on("deployables") && choice("deployables.puffs") == 1;
    let hidden = on("deployables") && choice("deployables.puffs") > 0;
    let spots = if hidden { gear.orbs.iter().filter_map(|o| Some((o.at?, KINDS[o.kind].id.is_empty()))).map(|(at, flare)| ([at[0], at[1] + 1.0, at[2]], flare)).collect() } else { Vec::new() };
    *SPOTS.lock().unwrap_or_else(PoisonError::into_inner) = spots;
    for mote in &mut gear.motes {
        mote.at = std::array::from_fn(|n| mote.at[n] + mote.step[n]);
        mote.age += 1;
    }
    gear.motes.retain(|m| m.age < m.most);
    if custom {
        let Gear { orbs, motes, .. } = &mut gear;
        for orb in orbs {
            let Some(at) = orb.at.filter(|at| far(*at, w.feet) < 48.0) else { continue };
            let age = (KINDS[orb.kind].seconds * 20).saturating_sub(orb.left);
            let mut new = Vec::new();
            parts(orb.kind, age as f64, [at[0], orb.y + 1.7, at[2]], at[1] + 1.8, &mut new);
            let mut now = Vec::with_capacity(new.len());
            for (n, (to, rgb, most)) in new.into_iter().enumerate() {
                let from = orb.old.get(n).copied().flatten().unwrap_or(to);
                // One that jumped begins anew.
                let step = if far(from, to) < 3.0 { std::array::from_fn(|k| to[k] - from[k]) } else { [0.0; 3] };
                motes.push(Mote { at: from, step, age: 0, most, rgb });
                now.push(Some(to));
            }
            orb.old = now;
        }
    } else {
        gear.motes.clear();
    }
    w.all.gear = gear;
}
type Part = (Point, u32, u16);
/// Rings that turn about each other: how many motes, the tilt, the pace, how wide, the colour.
fn rings(t: f64, [x, _, z]: Point, high: f64, all: &[(usize, f64, f64, f64, u32)], out: &mut Vec<Part>) {
    let t = t / 50.0;
    for &(count, tilt, k, wide, rgb) in all {
        let (a, n) = (tilt.to_radians(), [0.0; 3]);
        let normal = [a.cos() * t.cos() * (k * t).cos() - t.sin() * (k * t).sin(), a.sin() * (k * t).cos(), a.cos() * t.sin() * (k * t).cos() + t.cos() * (k * t).sin()];
        let _ = n;
        let mut u = [0.0, 1.0, if normal[2] == 0.0 { 1.0 } else { -normal[1] / normal[2] }];
        let long = (u[1] * u[1] + u[2] * u[2]).sqrt();
        u = u.map(|n| n / long);
        let v = [normal[1] * u[2] - normal[2] * u[1], normal[2] * u[0] - normal[0] * u[2], normal[0] * u[1] - normal[1] * u[0]];
        for n in 0..count {
            let (sin, cos) = (TAU * n as f64 / count as f64).sin_cos();
            out.push(([x + wide * (u[0] * cos + v[0] * sin), high + wide * (u[1] * cos + v[1] * sin), z + wide * (u[2] * cos + v[2] * sin)], rgb, 5));
        }
    }
}
/// The particles of a kind at tick `t`: around `[x, y, z]`, or as high as it now is.
fn parts(kind: usize, t: f64, at: Point, high: f64, out: &mut Vec<Part>) {
    let [x, y, z] = at;
    match kind {
        RADIANT => out.extend((0..10).map(|n| {
            let (sin, cos) = (TAU * f64::from(n) / 10.0 + t * 0.2).sin_cos();
            ([x + cos, (high - y) * 1.5 + y, z + sin], 0x33_CC28, 20)
        })),
        MANA => {
            let (y, t) = (y - 1.0, t % 100.0);
            if t < 69.0 {
                let (t, k) = (t * 4.0, 0.01);
                out.extend((0..5).map(|n| {
                    let (sin, cos) = (t + TAU * f64::from(n) / 5.0).sin_cos();
                    ([2.0 * cos / (k * t).cosh() + x, 2.0 * (k * t).tanh() + y, 2.0 * sin / (k * t).cosh() + z], 0x00_7FFF, if t > 50.0 { 10 } else { 20 })
                }));
            } else if t < 80.0 {
                let t = t - 69.0;
                out.push(([x, -0.02 * t * t + 2.0 + y, z], 0x00_7FFF, 10));
            } else {
                let wide = 2.0 * (t - 80.0) / 20.0;
                out.extend((0..30).map(|n| {
                    let (sin, cos) = (TAU * f64::from(n) / 30.0 + (t * 7.3 + f64::from(n)).sin() / 40.0).sin_cos();
                    ([wide * cos + x, y, wide * sin + z], 0x00_7FFF, 5)
                }));
            }
        }
        OVER => rings(t, at, high, &[(30, 150.0, 2.4, 1.2, 0x3B_0E37), (25, 90.0, 4.6, 1.0, 0x7C_1A2E), (20, 10.0, 3.2, 0.8, 0xBC_2525)], out),
        PLASMA => rings(t, at, high, &[(30, 150.0, 2.4, 1.2, 0x0D_0606), (25, 90.0, 4.6, 1.0, 0x3B_0E37), (20, 60.0, 3.2, 0.8, 0x6A_3294), (15, 10.0, 6.7, 0.6, 0xD1_91FC)], out),
        WARNING => {
            let q: f64 = 2.5;
            let k = q / (q + 2.0);
            let t = t * 0.342 + TAU / 2.0;
            out.extend((0..3).map(|n| {
                let a = f64::from(n) * 10.0 + t;
                let ((sa, ca), (sk, ck)) = (a.sin_cos(), (k * a).sin_cos());
                ([2.0 * (k * ca * ck + sa * sk) + x, 2.0 * (1.0 - k * k).sqrt() * ck + y, 2.0 * (k * sa * ck - ca * sk) + z], 0x33_CC28, 20)
            }));
        }
        ALERT => out.extend((0..5).map(|n| {
            let a = f64::from(n) * 50.0 + t * 0.2;
            let ((sa, ca), (sk, ck)) = (a.sin_cos(), (0.6 * a).sin_cos());
            ([2.0 * ck * ca + x, 2.0 * sk + y, 2.0 * ck * sa + z], 0x00_7FFF, 20)
        })),
        SOS => {
            let t = t * 0.19 + TAU / 2.0;
            out.extend((0..8).map(|n| {
                let o = TAU * f64::from(n) / 4.0;
                ([2.0 * (2.0 * t + 60f64.to_radians() + o).sin() + x, 2.0 * t.sin() + y, 2.0 * (3.0 * t + 20f64.to_radians() + o).sin() + z], 0x99_19CC, 20)
            }));
        }
        _ => {
            let (sa, ca) = 70f64.to_radians().sin_cos();
            out.extend((0..3).map(|n| {
                let o = TAU * f64::from(n) / 3.0 + t * 0.1;
                let ((so, co), (sk, ck)) = (o.sin_cos(), (8.0 / 3.0 * o).sin_cos());
                ([ca * co * ck - so * sk + x, sa * ck + high, ca * so * ck + co * sk + z], 0xBA_5916, 20)
            }));
        }
    }
}
pub fn mark(w: &World, _: &dyn ClientHost, marks: &mut Marks) {
    let motes = &w.all.gear.motes;
    if motes.is_empty() {
        return;
    }
    let [lx, ly, lz] = marks.look;
    let flat = lx.hypot(lz).max(0.001);
    let right = [-lz / flat, 0.0, lx / flat];
    let up = [-lx * ly / flat, flat, -lz * ly / flat];
    let partial = f64::from(marks.partial);
    for mote in motes {
        let at: Point = std::array::from_fn(|n| mote.at[n] + mote.step[n] * partial);
        let size = 0.09 * (1.0 - f64::from(mote.age) / f64::from(mote.most) * 0.6);
        let corner = |a: f64, b: f64| std::array::from_fn(|n| at[n] + (right[n] * a + up[n] * b) * size);
        marks.quad([corner(-1.0, 1.0), corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0)], 0xFF00_0000 | mote.rgb);
    }
}
fn near(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let gear = &w.all.gear;
    let orb = gear.active.and_then(|n| gear.orbs.get(n));
    if orb.is_none() && !sample {
        return None;
    }
    let (left, whole) = orb.map_or((42, 60), |o| (o.left.div_ceil(20), KINDS[o.kind].seconds));
    if let Some(head) = orb.and_then(|o| o.head.as_ref()) {
        pen.item(head, [0.0, 0.0], 18.0);
    }
    let shade = if is("deployables.shade") { crate::mapdraw::share(left as f64, whole as f64, false) } else { "§e" };
    let text = format!("{shade}{left}s");
    pen.text(&text, [20.0, 6.0], WHITE);
    Some([20.0 + pen.width(&text), 20.0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fake, alone, drawn};

    #[test]
    fn a_mask_saves_and_cools_down() {
        let _alone = alone();
        assert_eq!(saved("Your ⚚ Bonzo's Mask saved your life!"), Some(1));
        assert_eq!(saved("Your Bonzo's Mask saved your life!"), Some(1));
        assert_eq!(saved("Your friend's Bonzo's Mask saved your life!"), None);
        let (mut w, host) = (World::default(), Fake::default());
        w.dungeon = true;
        hear(&mut w, &host, &What::Said(String::new(), "Your Phoenix Pet saved you from certain death!".into()));
        assert_eq!(w.all.gear.left(2, 0), [80, 1200]);
        assert!(w.out.title.is_some());
        w.beat = 100;
        assert_eq!(w.all.gear.left(2, w.beat), [0, 1100]);
        let log = drawn([960.0, 540.0], &host, |pen| assert!(masks(pen, &w, false).is_some()));
        assert!(log.contains("55"), "{log}");
    }
    #[test]
    fn heads_say_what_stands_there() {
        let _alone = alone();
        crate::cfg::change().switch("deployables");
        let mut w = World::default();
        let mut body = vec![7, 5];
        body.extend([0; 12]);
        body.extend(KINDS[SOS].owner.to_be_bytes());
        read(&mut w, &Fake::default(), "set_equipment", &body);
        read(&mut w, &Fake::default(), "set_equipment", &body);
        assert_eq!(w.all.gear.orbs.len(), 1);
        assert_eq!((w.all.gear.orbs[0].entity, w.all.gear.orbs[0].left), (7, 3600));
    }
    #[test]
    fn particles_stay_around() {
        for kind in 0..KINDS.len() {
            for t in 0..400 {
                let mut out = Vec::new();
                parts(kind, f64::from(t), [0.0, 0.0, 0.0], 0.1, &mut out);
                assert!(!out.is_empty() && out.iter().all(|p| p.0.iter().all(|n| n.is_finite() && n.abs() < 4.5)), "{kind} at {t}");
            }
        }
    }
}
