//! The fishing: what is near, what was caught and what it brought, the trophy fish, the Golden Fish,
//! the Totem of Corruption, the bait, and where the Hotspot Radar leads.

use crate::catches::{self, CREATURES, Gold, SHARKS, TIERS, TROPHIES, Trophies};
use crate::data::{long, plain, time};
use crate::digs::{edges, held_id, sees, tracer};
use crate::haul::{Hauls, Kind, RUNS};
use crate::hollows::Fate;
use crate::ui::World;
use crate::{DATA, Game, diana, etherwarp, lockable, on, own_feet, own_name, own_place, paint, settings, stack, ui};
use mod_api::{ClientHost, DrawContext, EntityRef, Hand, Identifier, SoundPlay, SubmitCustomGeometryEvent, WorldDepth};
use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

type Point = [f64; 3];

/// The blocks of text, by their place.
pub const TEXTS: usize = 9;
const BOBBER: usize = 0;
const NEARBY: usize = 1;
const TALLY: usize = 2;
const PROFIT: usize = 3;
const TROPHY: usize = 4;
const GOLDEN: usize = 5;
const TOTEM: usize = 6;
const FESTIVAL: usize = 7;
const BROUGHT: usize = 8;

pub const CRIMSON: &str = "Crimson Isle";
/// How often all is looked at, how far, how long after the last cast one still fishes and what comes
/// still is of it, and how long a creature out of reach is remembered; in milliseconds.
const OFTEN: u64 = 250;
const REACH: f64 = 48.0;
const FISHES: u64 = 300_000;
const BRINGS: u64 = 60_000;
const FORGETS: u64 = 3000;
/// How many creatures there may be in one place, and how long the way to a hotspot shows.
const MOST: usize = 60;
const SHOWS: u64 = 120_000;

/// What the inventory holds, by name, to tell what comes into it.
#[derive(Default)]
pub struct Bag {
    had: Option<BTreeMap<String, i64>>,
    looked: u64,
    settles: u64,
}
impl Bag {
    /// What comes next is no find: the player moves things about.
    pub fn settle(&mut self, until: u64) {
        (self.had, self.settles) = (None, until);
    }
    /// What came since the last time.
    pub fn gains(&mut self, host: &dyn ClientHost, now: u64) -> Vec<(String, i64)> {
        if host.screen_menu().is_some() || now < self.settles {
            self.had = None;
            return Vec::new();
        }
        if now.saturating_sub(self.looked) < 500 {
            return Vec::new();
        }
        self.looked = now;
        let mut has = BTreeMap::new();
        for stack in host.local_inventory().unwrap_or_default().iter().flatten() {
            if stack::tag(stack).and_then(|t| stack::text(t, "id")).is_none_or(|id| id == "SKYBLOCK_MENU") {
                continue;
            }
            if let Some(name) = named(&Game(host).lines(stack)) {
                *has.entry(name).or_default() += i64::from(stack.count());
            }
        }
        // A new world empties the inventory, then fills it.
        if has.is_empty() {
            self.settle(now + 3000);
            return Vec::new();
        }
        let Some(had) = self.had.replace(has) else { return Vec::new() };
        self.had.iter().flatten().filter_map(|(name, n)| Some((name.clone(), n - had.get(name).unwrap_or(&0))).filter(|g| g.1 > 0)).collect()
    }
}
/// What an item is called, a book by its enchantment, a pet without its level.
pub fn named(lines: &[String]) -> Option<String> {
    let name = plain(lines.first()?);
    if name.trim() == "Enchanted Book" {
        let book = lines[1..].iter().map(|l| plain(l)).find(|l| l.trim().rsplit_once(' ').is_some_and(|w| crate::essence::unroman(w.1).is_some()));
        return Some(format!("Enchanted Book ({})", book?.trim()));
    }
    let name = match name.strip_prefix("[Lvl ") {
        // One that grew has another name, and is no find.
        Some(rest) => rest.strip_prefix("1] ")?.to_owned(),
        None => name,
    };
    Some(crate::haul::bare(&name)).filter(|n| !n.is_empty())
}

/// A sea creature near: which, since when and until when it was seen, whether it is the player's.
struct Mob {
    entity: EntityRef,
    which: usize,
    since: u64,
    seen: u64,
    own: bool,
    visible: bool,
    told: bool,
}
#[derive(Default)]
struct Waters {
    area: String,
    looked: u64,
    hauls: Hauls,
    file: String,
    kept: String,
    trophies: Trophies,
    /// Since when the line is out, when it last was, and when a fish last bit.
    cast: Option<u64>,
    fished: Option<u64>,
    bit: u64,
    hook: Option<Point>,
    /// When two were hooked at once.
    double: Option<u64>,
    mobs: BTreeMap<u32, Mob>,
    /// The creatures just caught whose name tag is yet to come: which, how many, until when.
    due: Vec<(usize, usize, u64)>,
    /// When it was last said that there are too many, and that they are old.
    many: u64,
    old: u64,
    gold: Gold,
    /// Whether it was said to throw the line again.
    again: bool,
    totem: Option<(u64, bool)>,
    ends: bool,
    hot: Option<Point>,
    held: String,
    radar: u64,
    trail: Vec<Point>,
    puffed: u64,
    guess: Option<(Point, u64)>,
    sharks: [i64; 4],
    /// Whether the Fishing Festival is on, and when that was last told.
    festival: bool,
    feasted: u64,
    bag: Bag,
    bait: Option<Option<String>>,
}
static WATERS: LazyLock<Mutex<Waters>> = LazyLock::new(Mutex::default);
fn waters() -> MutexGuard<'static, Waters> {
    WATERS.lock().unwrap_or_else(PoisonError::into_inner)
}
/// The name of the bait in use, `Some(None)` when there is none, for the next tick.
static BAIT: Mutex<Option<Option<String>>> = Mutex::new(None);
pub fn uses(bait: Option<Option<String>>) {
    *BAIT.lock().unwrap_or_else(PoisonError::into_inner) = bait;
}
static FLAME: Mutex<Option<i32>> = Mutex::new(None);

pub fn leave() {
    let mut w = waters();
    let w = &mut *w;
    w.area.clear();
    w.mobs.clear();
    w.due.clear();
    w.trail.clear();
    (w.cast, w.hook, w.totem, w.hot, w.guess, w.looked, w.ends) = (None, None, None, None, None, 0, false);
    w.bag = Bag::default();
    *FLAME.lock().unwrap_or_else(PoisonError::into_inner) = None;
}
pub fn restart() {
    waters().hauls.restart();
}
pub fn ring(host: &dyn ClientHost) {
    let _ = host.play_local_sound(&SoundPlay::ui("minecraft:block.note_block.pling"), 0);
}
fn alert(host: &dyn ClientHost, key: &str, title: &str, line: String) {
    if on(host, key) && on(host, "notifs_fishing") {
        ui().hud.announce(key, title.to_owned(), line, host.millis());
        ring(host);
    }
}

/// At each tick.
pub fn follow(host: &dyn ClientHost) {
    if !lockable(host) {
        return;
    }
    let (now, Some(feet)) = (host.millis(), own_feet(host)) else { return };
    let mut w = waters();
    let w = &mut *w;
    line(host, w, now);
    let fishes = w.fished.is_some_and(|at| now.saturating_sub(at) < FISHES);
    if w.fished.is_some_and(|at| now.saturating_sub(at) < BRINGS) {
        for (name, n) in w.bag.gains(host, now) {
            w.brings(&name, n, now);
        }
    } else {
        w.bag.settle(0);
    }
    if now.saturating_sub(w.looked) >= OFTEN {
        w.looked = now;
        let area = crate::souls::island(&Game(host).area()).to_owned();
        if area != w.area {
            w.area = area;
        }
        w.held = held_id(host.local_held_stack(Hand::Main).as_ref());
        if w.held == "HOTSPOT_RADAR" {
            w.radar = now;
        }
        keep(host, w);
        // The player list tells of it; the sharks too, that come only then.
        let tab: Vec<String> = host.client_session().client_tab_list().iter().flat_map(|t| &t.entries).map(|e| crate::board::flat(&e.display)).collect();
        if let Some((name, starts, _)) = crate::feasts::running(&tab) {
            w.feast(name.contains("Fishing Festival") && !starts, now);
        } else if now.saturating_sub(w.feasted) > 600_000 {
            w.festival = false;
        }
        near(host, w, feet, fishes, now);
        warn(host, w, now);
        texts(host, w, fishes, now);
    }
    w.hauls.tick(now);
    w.hauls.save(&Game(host), now);
}
impl Waters {
    /// Something came of the fishing.
    fn brings(&mut self, name: &str, n: i64, now: u64) {
        self.hauls.add(Kind::Fished, name, n, now);
        if self.festival {
            self.hauls.add(Kind::Festival, name, n, now);
        }
    }
    fn spends(&mut self, name: &str, now: u64) {
        self.hauls.spend(Kind::Fished, name, now);
        if self.festival {
            self.hauls.spend(Kind::Festival, name, now);
        }
    }
    /// The Fishing Festival is on or not: a new one starts from nothing.
    fn feast(&mut self, on: bool, now: u64) {
        if on {
            // They last an hour, and are ten apart.
            if now.saturating_sub(self.feasted) > 3_600_000 {
                self.hauls.forget(Kind::Festival);
            }
            self.feasted = now;
        }
        self.festival = on;
    }
}
/// The line: when it goes out, and what it comes back with.
fn line(host: &dyn ClientHost, w: &mut Waters, now: u64) {
    let hook = host.client_session().client_fishing_hook().map(|h| [h.position.x, h.position.y, h.position.z]);
    if ui().bite.is_some() {
        w.bit = now;
    }
    match (w.cast, hook) {
        (None, Some(_)) => {
            w.cast = Some(now);
            if w.area == CRIMSON {
                w.gold.throw(now);
                w.again = false;
            }
        }
        (Some(_), None) => {
            w.cast = None;
            if now.saturating_sub(w.bit) < 1500 && w.bit > 0 {
                w.bit = 0;
                w.hauls.add(Kind::Fished, RUNS, 1, now);
            }
            ui().hud.sea[BOBBER].clear();
        }
        _ => {}
    }
    w.hook = hook;
    if let Some(at) = w.cast {
        w.fished = Some(now);
        let past = format!("{:.1}", now.saturating_sub(at) as f64 / 1000.0).replace('.', ",");
        ui().hud.sea[BOBBER] = vec![format!("§e{}§7: §b{past}s", Game(host).say("hql.sea.bobber"))];
    }
}
fn keep(host: &dyn ClientHost, w: &mut Waters) {
    let game = Game(host);
    let file = {
        let mut ui = ui();
        ui.storage.load(&game);
        w.hauls.at(&game, ui.storage.file("fishing"));
        ui.storage.file("trophy")
    };
    if file != w.file {
        w.trophies = catches::read_trophies(&game.load(&file).unwrap_or_default());
        (w.file, w.kept) = (file, catches::write_trophies(&w.trophies));
        return;
    }
    let text = catches::write_trophies(&w.trophies);
    if text != w.kept {
        game.keep(&w.file, &text);
        w.kept = text;
    }
}
/// The name tags around: the creatures, the totem, the hotspot.
fn near(host: &dyn ClientHost, w: &mut Waters, feet: Point, fishes: bool, now: u64) {
    let level = host.client_session().client_level().filter(|_| fishes);
    let Some(level) = level else {
        w.mobs.clear();
        (w.totem, w.hot) = (None, None);
        return;
    };
    let eye = own_place(host).unwrap_or(feet);
    w.due.retain(|d| d.2 > now && d.1 > 0);
    let (mut totems, mut tags, mut hot) = (Vec::new(), Vec::new(), None::<(f64, Point)>);
    let from = w.hook.unwrap_or(feet);
    let mut others = Vec::new();
    for entity in level.entities_in(host, feet.map(|n| n - REACH), feet.map(|n| n + REACH)).unwrap_or_default() {
        let Some(tag) = entity.custom_name(host).ok().flatten().map(|n| plain(&n.plain())) else { continue };
        let (tag, Some(at)) = (tag.trim(), entity.position(host)) else { continue };
        match tag {
            "Totem of Corruption" => totems.push(at),
            "HOTSPOT" => {
                let away = diana::far(at, from);
                if hot.is_none_or(|h| away < h.0) {
                    hot = Some((away, at));
                }
            }
            _ if tag.starts_with("Remaining: ") || tag.starts_with("Owner: ") => tags.push((tag.to_owned(), at)),
            _ => {
                let Some(which) = catches::tagged(tag) else { continue };
                let due = &mut w.due;
                let mob = w.mobs.entry(entity.id()).or_insert_with(|| {
                    let own = due.iter_mut().find(|d| d.0 == which && d.1 > 0).map(|d| d.1 -= 1).is_some();
                    Mob { entity, which, since: now, seen: now, own, visible: false, told: own }
                });
                mob.seen = now;
                mob.visible = CREATURES[which].3 && sees(host, eye, [at[0], at[1] - 0.5, at[2]]);
                if mob.visible && !std::mem::replace(&mut mob.told, true) {
                    others.push(CREATURES[which].0);
                }
            }
        }
    }
    w.mobs.retain(|_, m| now.saturating_sub(m.seen) < FORGETS);
    for name in others {
        alert(host, "pop_sea_other", name, Game(host).say("hql.sea.other"));
    }
    // The player's own totem, else the nearest.
    let own = own_name(host);
    let of = |at: &Point| {
        let mine = |t: &&(String, Point)| diana::far(t.1, *at) < 2.5;
        let left = tags.iter().filter(mine).find_map(|t| catches::remaining(&t.0))?;
        let ours = tags.iter().filter(mine).any(|t| t.0.strip_prefix("Owner: ") == Some(own.as_str()));
        Some((left, ours, diana::far(*at, feet)))
    };
    let mut all: Vec<_> = totems.iter().filter_map(of).collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.total_cmp(&b.2)));
    w.totem = all.first().map(|t| (t.0, t.1));
    // One that ends while the player is still beside it.
    let there = hot.filter(|h| h.0 < 10.0).map(|h| h.1);
    if there.is_none() && let Some(at) = w.hot && hot.is_none_or(|h| diana::far(h.1, at) > 3.0) {
        if diana::far(at, feet) < 30.0 {
            alert(host, "pop_hotspot", "Hotspot", Game(host).say("hql.sea.hot_ends"));
        }
        w.hot = None;
    }
    w.hot = there.or(w.hot);
}
/// Tells what is to be told once.
fn warn(host: &dyn ClientHost, w: &mut Waters, now: u64) {
    let game = Game(host);
    let own = w.mobs.values().filter(|m| m.own).count();
    let picked = |n: usize| settings::PICKS[n].2[settings::picked(host, n)];
    let most = own as f64 >= picked(settings::SEA_COUNT);
    if !most && w.mobs.len() < MOST {
        w.many = 0;
    } else if now.saturating_sub(w.many) > 30_000 {
        w.many = now;
        alert(host, "pop_sea_cap", &format!("{} Sea Creatures", if most { own } else { w.mobs.len() }), game.say("hql.sea.many"));
    }
    let since = w.mobs.values().filter(|m| m.own).map(|m| m.since).min();
    let past = since.map_or(0, |at| now.saturating_sub(at) / 1000);
    if (past as f64) < picked(settings::SEA_TIME) {
        w.old = 0;
    } else if now.saturating_sub(w.old) > 30_000 {
        w.old = now;
        alert(host, "pop_sea_time", "Sea Creatures", format!("{} {}", game.say("hql.sea.old"), time(past as f64)));
    }
    let ends = w.totem.is_some_and(|t| t.0 <= 10);
    if ends && !w.ends {
        alert(host, "pop_totem", "Totem of Corruption", game.say("hql.sea.totem_ends"));
    }
    w.ends = ends;
    let soon = w.area == CRIMSON && w.gold.again(now).is_some_and(|left| left < 20);
    if soon && !w.again && w.cast.is_none_or(|at| now.saturating_sub(at) > 100_000) {
        w.again = true;
        alert(host, "pop_goldrod", "Golden Fish", game.say("hql.sea.throw_now"));
    }
    // The bait, only while one fishes.
    let bait = BAIT.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if w.cast.is_some() && let Some(new) = bait && w.bait.as_ref() != Some(&new) {
        let old = w.bait.replace(new.clone());
        match (old.flatten(), new) {
            (_, None) => alert(host, "pop_nobait", &game.say("hql.sea.nobait"), String::new()),
            (Some(old), Some(new)) => alert(host, "pop_bait", &game.say("hql.sea.bait"), format!("{old} > {new}")),
            _ => {}
        }
    }
}
fn texts(host: &dyn ClientHost, w: &mut Waters, fishes: bool, now: u64) {
    let game = Game(host);
    let say = |key: &str| game.say(key);
    let is = |key: &str| on(host, key);
    let open = host.screen_menu().is_some();
    let mut ui = ui();
    let ui = &mut *ui;
    let mut out: [Vec<String>; TEXTS] = Default::default();
    out[BOBBER] = std::mem::take(&mut ui.hud.sea[BOBBER]);
    if !w.mobs.is_empty() {
        let own = w.mobs.values().filter(|m| m.own).count();
        let oldest = w.mobs.values().filter(|m| m.own).map(|m| m.since).min().or_else(|| w.mobs.values().map(|m| m.since).min()).unwrap_or(now);
        out[NEARBY] = vec![
            format!("§b§lSea Creatures§7: §f{}§7/{MOST}", w.mobs.len()),
            format!("§e{}§7: §b{own} §7- §e{}§7: §b{}", say("hql.sea.own"), say("hql.sea.oldest"), time((now.saturating_sub(oldest) / 1000) as f64)),
        ];
        let mut rare = BTreeMap::<usize, usize>::new();
        w.mobs.values().filter(|m| CREATURES[m.which].3).for_each(|m| *rare.entry(m.which).or_default() += 1);
        out[NEARBY].extend(rare.iter().take(4).map(|(n, many)| format!("§{}{}{}", CREATURES[*n].2, CREATURES[*n].0, if *many > 1 { format!(" §7x{many}") } else { String::new() })));
    }
    for (at, kind) in [(TALLY, Kind::Creatures), (PROFIT, Kind::Fished)] {
        if fishes || crate::haul::paused(Some(kind)) || w.hauls.since(kind, FISHES, now) {
            out[at] = ui.hud.haul(&w.hauls, kind, is("sea_total"), open, &ui.prices, &DATA, &say);
        }
    }
    if w.area == CRIMSON {
        if fishes {
            out[TROPHY] = catches::trophy_lines(&w.trophies, is("trophy_missing"), "Trophy Fish", &say("hql.sea.all_trophies"));
        }
        out[GOLDEN] = w.gold.lines(now, &say);
    }
    if let Some((left, own)) = w.totem {
        out[TOTEM] = vec![format!("§5§lTotem of Corruption§7: {}{}{}", if left <= 10 { "§c" } else { "§e" }, time(left as f64), if own { String::new() } else { format!(" §8({})", say("hql.sea.not_own")) })];
    }
    let sharks: i64 = w.sharks.iter().sum();
    if sharks > 0 {
        out[FESTIVAL] = vec![format!("§3§lFishing Festival§7: §b{} {}", long(sharks as f64), say("hql.sea.sharks")), parts(&w.sharks)];
    }
    if w.festival || crate::haul::paused(Some(Kind::Festival)) || w.hauls.since(Kind::Festival, 600_000, now) {
        out[BROUGHT] = ui.hud.haul(&w.hauls, Kind::Festival, is("sea_total"), open, &ui.prices, &DATA, &say);
    }
    ui.hud.sea = out;
}
fn parts(sharks: &[i64; 4]) -> String {
    SHARKS.iter().zip(sharks).map(|((name, colour), n)| format!("§{colour}{} {n}", name.trim_end_matches(" Shark"))).collect::<Vec<_>>().join(" §7- ")
}

/// Hears a message of the chat, and what the sacks say moved.
pub fn hear(host: &dyn ClientHost, flat: &str, moved: &[(String, f64)]) -> Fate {
    if !lockable(host) {
        return Fate::Stays;
    }
    let line = plain(flat);
    let (said, now, game) = (line.trim(), host.millis(), Game(host));
    let mut w = waters();
    let w = &mut *w;
    if w.fished.is_some_and(|at| now.saturating_sub(at) < BRINGS) {
        for (id, n) in moved {
            let item = DATA.find(id).map(|i| DATA.item(i));
            let name = item.map_or_else(|| id.clone(), |i| i.plain_name().to_owned());
            if *n > 0.0 {
                w.brings(&name, *n as i64, now);
            } else if crate::bait::is(&DATA, id) {
                (0..(-n) as i64).take(200).for_each(|_| w.spends(&name, now));
            }
        }
    }
    if said.starts_with("Moved ") && said.contains(" from your Sacks") {
        w.bag.settle(now + 1500);
        return Fate::Stays;
    }
    if catches::double(said) {
        w.double = Some(now);
        return if on(host, "sea_short") { Fate::Goes } else { Fate::Stays };
    }
    if let Some(which) = catches::caught(said) {
        let double = w.double.take().is_some_and(|at| now.saturating_sub(at) < 1000);
        let (name, _, colour, rare) = CREATURES[which];
        let n = if double { 2 } else { 1 };
        w.hauls.add(Kind::Creatures, name, n, now);
        w.hauls.add(Kind::Creatures, RUNS, 1, now);
        if double {
            w.hauls.add(Kind::Creatures, crate::haul::DOUBLE, 1, now);
        }
        w.due.push((which, n as usize, now + 4000));
        if let Some(shark) = SHARKS.iter().position(|s| s.0 == name) {
            w.feast(true, now);
            w.sharks[shark] += n;
            w.hauls.add(Kind::Festival, RUNS, n, now);
        }
        if rare {
            alert(host, "pop_sea_rare", name, if double { "Double Hook !".into() } else { game.say("hql.sea.rare") });
        }
        if on(host, "sea_short") {
            let twice = if double { "§e§lDOUBLE HOOK! " } else { "" };
            return Fate::Becomes(format!("{twice}§{colour}{name}{}", if double { " §7x2" } else { "" }));
        }
        return Fate::Stays;
    }
    if let Some(coins) = catches::treasure(said) {
        w.brings("Coins", coins, now);
        return Fate::Stays;
    }
    if said.starts_with(catches::FESTIVAL_ENDS) {
        w.feast(false, now);
        let sharks = std::mem::take(&mut w.sharks);
        let all: i64 = sharks.iter().sum();
        if all > 0 {
            crate::digs::tell(&format!("§3Fishing Festival§7: §b{} {} §7({}§7)", long(all as f64), game.say("hql.sea.sharks"), parts(&sharks)));
        }
        return Fate::Stays;
    }
    if let Some((fish, tier)) = catches::trophy(said) {
        if TROPHIES[fish].0 == "Golden Fish" {
            w.gold.gone(now);
        }
        let counts = w.trophies.entry(fish).or_default();
        counts[tier] += 1;
        let (n, first) = (counts[tier], counts[tier] == 1);
        let ((name, colour), (rank, shade)) = (TROPHIES[fish], TIERS[tier]);
        if tier >= 2 {
            alert(host, "pop_trophy", &format!("{name} {rank}"), if first { game.say("hql.sea.first") } else { format!("x{}", long(f64::from(n))) });
        }
        if !first && tier < 2 && on(host, "trophy_hide") {
            return Fate::Goes;
        }
        if on(host, "trophy_chat") {
            let count = if first { format!("§a§l{}", game.say("hql.sea.first")) } else { format!("§7({})", long(f64::from(n))) };
            return Fate::Becomes(format!("§6§lTROPHY FISH! §{colour}{name} §{shade}§l{rank} {count}"));
        }
        return Fate::Stays;
    }
    match w.gold.hear(said, now) {
        Some(false) => alert(host, "pop_gold", "Golden Fish", game.say("hql.sea.gold")),
        Some(true) => alert(host, "pop_gold", "Golden Fish", game.say("hql.sea.weak")),
        None => {}
    }
    Fate::Stays
}
/// Reads the body of a packet of particles: the way the Hotspot Radar shows.
pub fn puffs(host: &dyn ClientHost, body: &[u8]) {
    let Ok(mut w) = WATERS.try_lock() else { return };
    let w = &mut *w;
    let now = host.millis();
    if w.radar == 0 || now.saturating_sub(w.radar) > 5000 {
        return;
    }
    let id = *FLAME.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(|| {
        let list = Identifier::parse("minecraft:particle_type").ok();
        list.zip(Identifier::parse("minecraft:flame").ok()).and_then(|(list, name)| host.registry_protocol_id(&list, &name)).unwrap_or(-1)
    });
    let Some(puff) = diana::Puff::read(body, &[id, -1, -1, -1, -1]).filter(|p| p.count == 1 && p.speed == 0.0) else { return };
    let Some(feet) = own_feet(host) else { return };
    // A new search begins beside the player, some time after the last.
    if now.saturating_sub(w.puffed) > 1000 && diana::far(feet, puff.at) < 5.0 {
        w.trail.clear();
    }
    let near = match w.trail.last() {
        Some(last) => diana::far(*last, puff.at) <= 3.0 && *last != puff.at,
        None => diana::far(feet, puff.at) < 5.0,
    };
    if !near || w.trail.len() > 200 {
        return;
    }
    w.puffed = now;
    w.trail.push(puff.at);
    if w.trail.len() >= 5 && let Some(end) = diana::rough(&w.trail) {
        w.guess = Some((end.map(|n| f64::from(n) + 0.5), now));
    }
}
/// Where the radar leads, until the player is there.
fn spot(host: &dyn ClientHost, w: &Waters, from: Point) -> Option<Point> {
    let (at, since) = w.guess.filter(|_| on(host, "sea_radar"))?;
    let flat = (at[0] - from[0]).hypot(at[2] - from[2]);
    (host.millis().saturating_sub(since) < SHOWS && flat > 8.0).then_some(at)
}
pub fn mark(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Ok(w) = WATERS.try_lock() else { return };
    let camera = event.view.camera;
    let mut lines = Vec::new();
    if on(host, "sea_marks") {
        for mob in w.mobs.values().filter(|m| m.visible) {
            let Some([x, y, z]) = mob.entity.position(host) else { continue };
            let rgb = if CREATURES[mob.which].2 == 'd' { 0xFF_55FF } else { 0xFF_AA00 };
            lines.extend(edges([x - 0.7, y - 2.0, z - 0.7], [x + 0.7, y, z + 0.7], rgb, WorldDepth::Tested));
        }
    }
    if let Some(at) = spot(host, &w, camera) {
        lines.extend(edges(at.map(|n| n - 0.5), at.map(|n| n + 0.5), 0xFF_55FF, WorldDepth::Tested));
        lines.extend(host.camera().map(|t| tracer(camera, etherwarp::look([t.yaw, t.pitch]), at, 0xFF_55FF)));
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
}
pub fn names(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let (Ok(w), Some(camera)) = (WATERS.try_lock(), host.camera()) else { return };
    let eye: Point = std::array::from_fn(|n| camera.position[n]);
    if let Some(at) = spot(host, &w, eye).filter(|_| lockable(host)) && let Some([x, y]) = host.project([at[0], at[1] + 1.2, at[2]]).map(|p| paint::on_screen(p, draw.size())) {
        let label = format!("Hotspot {:.0}m", diana::far(at, eye));
        draw.text(&label, [(x - draw.text_width(&label) / 2.0).floor(), y.floor() - 4.0], 0xFFFF_55FF, true);
    }
}
/// Reads Odger's menu of the trophy fish.
pub fn reads(host: &dyn ClientHost, title: &str) {
    if !title.starts_with("Trophy Fish") {
        return;
    }
    let (Some(menu), Ok(mut w)) = (host.screen_menu(), WATERS.try_lock()) else { return };
    for stack in (0..54).map_while(|n| menu.slot(host, n)).flatten() {
        let lines = Game(host).lines(&stack);
        if let Some(fish) = lines.first().and_then(|l| catches::trophy_named(&plain(l))) && let Some(counts) = catches::counts(&lines[1..]) {
            w.trophies.insert(fish, counts);
        }
    }
}
